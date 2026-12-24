//! Opérations, virements internes et remboursements.
use crate::accounts::{save_rule, Rules};
use crate::error::{refuse, Result};
use crate::support::*;
use rmoney::import::{dedup_key, Draft, MAX_LABEL};
use rmoney::ledger::{check_refund, check_transfer, Transaction};
use rmoney::text::{merchant, normalize};
use rmoney::transfer::{pairs, Leg};
use rusqlite::{params, params_from_iter, types::Value as Sql, Connection, Row};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

const PAGE: usize = 100;

/// SELECT commun aux listes : écriture, noms liés et contrepartie.
const LISTED: &str = "a.name, k.name, iif(k.internal, 'transfer', k.kind),
    (SELECT b.name FROM transactions o JOIN accounts b ON b.id = o.account_id
     WHERE o.transfer_id = t.transfer_id AND o.id <> t.id),
    EXISTS (SELECT 1 FROM transactions x WHERE x.refund_of = t.id),
    t.label_norm";

fn listed(r: &Row) -> rusqlite::Result<Value> {
    let t = transaction(r)?;
    let n = TX_COLUMNS;
    Ok(json!({
        "id": t.id,
        "account_id": t.account_id,
        "account": r.get::<_, String>(n)?,
        "booked_on": t.booked_on.to_string(),
        "value_on": t.value_on.map(|d| d.to_string()),
        "amount": decimal(t.amount_minor, t.currency),
        "currency": t.currency.code(),
        "label": t.label,
        "external_id": t.external_id,
        "category_id": t.category_id,
        "category": r.get::<_, Option<String>>(n + 1)?,
        "kind": r.get::<_, Option<String>>(n + 2)?,
        "transfer_id": t.transfer_id,
        "counterpart": r.get::<_, Option<String>>(n + 3)?,
        "refund_of": t.refund_of,
        "refunded": r.get::<_, bool>(n + 4)?,
        "merchant": merchant(&r.get::<_, String>(n + 5)?),
    }))
}

fn select(tail: &str) -> String {
    format!(
        "SELECT {TX}, {LISTED} FROM {TX_FROM} LEFT JOIN categories k ON k.id = t.category_id {tail}"
    )
}

fn rows(c: &Connection, tail: &str, args: Vec<Sql>) -> Result<Vec<Value>> {
    let mut q = c.prepare_cached(&select(tail))?;
    let rows = q.query_map(params_from_iter(args), listed)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[derive(Deserialize)]
pub struct Filter {
    account_id: Option<i64>,
    month: Option<String>,
    search: Option<String>,
    /// `all`, `none` (sans catégorie), `transfer` ou un identifiant.
    category: Option<String>,
    #[serde(default)]
    offset: usize,
}

pub fn list(c: &Connection, f: Filter) -> Result<Value> {
    let mut clauses: Vec<String> = vec!["1".into()];
    let mut args: Vec<Sql> = Vec::new();
    let mut bind = |v: Sql| {
        args.push(v);
        format!("?{}", args.len())
    };
    if let Some(id) = f.account_id {
        clauses.push(format!("t.account_id = {}", bind(id.into())));
    }
    if let Some(m) = f.month.as_deref().filter(|m| !m.is_empty()) {
        let m = month(m)?;
        let on = budget_date(c)?;
        clauses.push(format!(
            "{on} BETWEEN {} AND {}",
            bind(m.first().to_string().into()),
            bind(m.last().to_string().into())
        ));
    }
    if let Some(s) = f.search.as_deref().map(normalize).filter(|s| !s.is_empty()) {
        clauses.push(format!("instr(t.label_norm, {}) > 0", bind(s.into())));
    }
    match f.category.as_deref().unwrap_or("all") {
        "all" | "" => {}
        "none" => clauses.push("t.category_id IS NULL AND t.transfer_id IS NULL".into()),
        "transfer" => clauses.push("t.transfer_id IS NOT NULL".into()),
        id => match id.parse::<i64>() {
            Ok(id) => clauses.push(format!("t.category_id = {}", bind(id.into()))),
            Err(_) => return refuse("Filtre de catégorie invalide."),
        },
    }
    let filter = clauses.join(" AND ");

    // Un total par devise, jamais de somme croisée.
    let mut count = 0;
    let totals = {
        let mut q = c.prepare_cached(&format!(
            "SELECT a.currency, count(*), sum(t.amount_minor) FROM {TX_FROM}
             WHERE {filter} GROUP BY a.currency ORDER BY a.currency"
        ))?;
        let rows = q.query_map(params_from_iter(args.iter()), |r| {
            Ok((
                row_currency(r, 0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (cur, n, sum) = row?;
            count += n;
            out.push(json!({ "currency": cur.code(), "sum": decimal(sum, cur) }));
        }
        out
    };
    let items = rows(
        c,
        &format!(
            "WHERE {filter} ORDER BY t.booked_on DESC, t.id DESC LIMIT {PAGE} OFFSET {}",
            f.offset
        ),
        args,
    )?;
    Ok(json!({ "count": count, "totals": totals, "items": items }))
}

/// Insère une écriture validée. Renvoie son identifiant.
pub fn insert(
    c: &Connection,
    account: i64,
    d: &Draft,
    category: Option<i64>,
    import: Option<i64>,
) -> Result<i64> {
    c.prepare_cached(
        "INSERT INTO transactions (account_id, booked_on, value_on, amount_minor, label,
            label_norm, external_id, dedup_key, category_id, import_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?
    .execute(params![
        account,
        d.booked_on.to_string(),
        d.value_on.map(|v| v.to_string()),
        d.amount_minor,
        d.label,
        normalize(&d.label),
        d.external_id,
        dedup_key(d),
        category,
        import
    ])?;
    Ok(c.last_insert_rowid())
}

#[derive(Deserialize)]
pub struct Save {
    id: Option<i64>,
    account_id: i64,
    booked_on: String,
    value_on: Option<String>,
    amount: String,
    label: String,
    category_id: Option<i64>,
}

pub fn save(c: &Connection, s: Save) -> Result<Value> {
    let cur = account_currency(c, s.account_id)?;
    let draft = Draft {
        booked_on: date(&s.booked_on)?,
        value_on: date_opt(s.value_on.as_deref())?,
        amount_minor: signed(&s.amount, cur)?,
        label: text(&s.label, "Libellé", MAX_LABEL)?,
        external_id: None,
    };
    if draft.amount_minor == 0 {
        return refuse("Saisir un montant différent de zéro.");
    }
    let Some(id) = s.id else {
        let category = match s.category_id {
            None => Rules::load(c)?.find(&normalize(&draft.label)),
            some => some,
        };
        return Ok(json!({ "id": insert(c, s.account_id, &draft, category, None)? }));
    };
    let old = find_transaction(c, id)?;
    let moved = old.amount_minor != draft.amount_minor || old.account_id != s.account_id;
    if moved && is_linked(c, &old)? {
        return refuse(
            "Délier le virement ou le remboursement avant de changer montant ou compte.",
        );
    }
    if old.account_id != s.account_id && old.external_id.is_some() {
        return refuse("Une opération importée reste dans son compte d’origine.");
    }
    // Une opération importée garde son empreinte ; une saisie suit sa valeur.
    c.execute(
        "UPDATE transactions SET account_id = ?2, booked_on = ?3, value_on = ?4,
            amount_minor = ?5, label = ?6, label_norm = ?7, category_id = ?8,
            dedup_key = CASE WHEN import_id IS NULL THEN ?9 ELSE dedup_key END
         WHERE id = ?1",
        params![
            id,
            s.account_id,
            draft.booked_on.to_string(),
            draft.value_on.map(|v| v.to_string()),
            draft.amount_minor,
            draft.label,
            normalize(&draft.label),
            s.category_id,
            dedup_key(&draft)
        ],
    )?;
    Ok(json!({ "id": id }))
}

fn is_linked(c: &Connection, t: &Transaction) -> Result<bool> {
    Ok(t.transfer_id.is_some() || t.refund_of.is_some() || refunded(c, t.id, None)? > 0)
}

/// Somme des remboursements liés à un achat, sauf `except`.
fn refunded(c: &Connection, purchase: i64, except: Option<i64>) -> Result<i64> {
    Ok(c.query_row(
        "SELECT COALESCE(sum(amount_minor), 0) FROM transactions
         WHERE refund_of = ?1 AND id IS NOT ?2",
        params![purchase, except],
        |r| r.get(0),
    )?)
}

pub fn delete(c: &Connection, id: i64) -> Result<Value> {
    touched(c.execute("DELETE FROM transactions WHERE id = ?1", [id])?)?;
    Ok(Value::Null)
}

/// Classe une opération et, sur demande, crée une règle pour les suivantes.
pub fn categorize(c: &Connection, id: i64, category: Option<i64>, always: bool) -> Result<Value> {
    touched(c.execute(
        "UPDATE transactions SET category_id = ?2 WHERE id = ?1",
        params![id, category],
    )?)?;
    match category {
        Some(category) if always => {
            let t = find_transaction(c, id)?;
            save_rule(c, &merchant(&normalize(&t.label)), category)
        }
        _ => Ok(json!({ "applied": 0 })),
    }
}

/// Contreparties possibles : l'autre compte, le signe opposé, dates proches.
pub fn transfer_candidates(c: &Connection, id: i64) -> Result<Value> {
    let t = find_transaction(c, id)?;
    let items = rows(
        c,
        "WHERE t.account_id <> ?1 AND t.transfer_id IS NULL AND t.refund_of IS NULL
            AND t.booked_on BETWEEN ?2 AND ?3
            AND CASE WHEN a.currency = ?4 THEN t.amount_minor = -?5
                ELSE sign(t.amount_minor) = -sign(?5) END
         ORDER BY a.currency <> ?4, abs(julianday(t.booked_on) - julianday(?6)), t.id LIMIT 20",
        vec![
            t.account_id.into(),
            t.booked_on.add_days(-10).to_string().into(),
            t.booked_on.add_days(10).to_string().into(),
            t.currency.code().to_string().into(),
            t.amount_minor.into(),
            t.booked_on.to_string().into(),
        ],
    )?;
    Ok(Value::Array(items))
}

pub fn link_transfer(c: &Connection, a: i64, b: i64) -> Result<Value> {
    let (x, y) = (find_transaction(c, a)?, find_transaction(c, b)?);
    check_transfer(&x, &y)?;
    if refunded(c, a, None)? > 0 || refunded(c, b, None)? > 0 {
        return refuse("Une opération remboursée ne peut pas être un virement interne.");
    }
    c.execute("INSERT INTO transfers DEFAULT VALUES", [])?;
    c.execute(
        "UPDATE transactions SET transfer_id = ?1 WHERE id IN (?2, ?3)",
        params![c.last_insert_rowid(), a, b],
    )?;
    Ok(Value::Null)
}

/// Relie les virements reconnus sans ambiguïté. Avec `import`, se limite aux
/// paires touchant ce lot : un lien défait à la main n'est pas refait ailleurs.
/// Une opération déjà classée autrement par l'utilisateur est laissée telle quelle.
pub fn detect_transfers(c: &Connection, import: Option<i64>) -> Result<usize> {
    let mut q = c.prepare_cached(
        "SELECT t.id, t.account_id, t.booked_on, t.amount_minor, a.currency, t.label_norm, t.import_id
         FROM transactions t JOIN accounts a ON a.id = t.account_id
         WHERE t.transfer_id IS NULL AND t.refund_of IS NULL
            AND (t.category_id IS NULL OR t.category_id IN (SELECT id FROM categories WHERE internal))
            AND NOT EXISTS (SELECT 1 FROM transactions r WHERE r.refund_of = t.id)",
    )?;
    let mut rows = q.query([])?;
    let (mut legs, mut batch) = (Vec::new(), HashSet::new());
    while let Some(r) = rows.next()? {
        let id = r.get(0)?;
        if import.is_some() && r.get::<_, Option<i64>>(6)? == import {
            batch.insert(id);
        }
        legs.push(Leg {
            id,
            account_id: r.get(1)?,
            booked_on: row_date(r, 2)?,
            amount_minor: r.get(3)?,
            currency: currency(&r.get::<_, String>(4)?)?,
            label: r.get(5)?,
        });
    }
    let mut linked = 0;
    for (a, b) in pairs(&legs) {
        if import.is_none() || batch.contains(&a) || batch.contains(&b) {
            link_transfer(c, a, b)?;
            linked += 1;
        }
    }
    Ok(linked)
}

#[derive(Deserialize)]
pub struct NewTransfer {
    from: i64,
    to: i64,
    on: String,
    amount: String,
    /// Montant reçu, exigé si les devises diffèrent.
    received: Option<String>,
    label: String,
}

pub fn create_transfer(c: &Connection, n: NewTransfer) -> Result<Value> {
    let (from, to) = (account_currency(c, n.from)?, account_currency(c, n.to)?);
    let sent = positive(&n.amount, from, "Montant")?;
    let received = match n.received.as_deref().filter(|r| !r.trim().is_empty()) {
        Some(r) if from != to => positive(r, to, "Montant reçu")?,
        None if from != to => {
            return refuse("Devises différentes : saisir aussi le montant reçu.");
        }
        _ => sent,
    };
    let draft = |amount_minor| -> Result<Draft> {
        Ok(Draft {
            booked_on: date(&n.on)?,
            value_on: None,
            amount_minor,
            label: text(&n.label, "Libellé", MAX_LABEL)?,
            external_id: None,
        })
    };
    let a = insert(c, n.from, &draft(-sent)?, None, None)?;
    let b = insert(c, n.to, &draft(received)?, None, None)?;
    link_transfer(c, a, b)
}

pub fn refund_candidates(c: &Connection, id: i64) -> Result<Value> {
    let t = find_transaction(c, id)?;
    let items = rows(
        c,
        "WHERE a.currency = ?1 AND t.amount_minor <= -?2 AND t.booked_on <= ?3
            AND t.booked_on >= ?4 AND t.transfer_id IS NULL
         ORDER BY t.amount_minor <> -?2, t.booked_on DESC, t.id DESC LIMIT 30",
        vec![
            t.currency.code().to_string().into(),
            t.amount_minor.into(),
            t.booked_on.to_string().into(),
            t.booked_on.add_months(-12).to_string().into(),
        ],
    )?;
    Ok(Value::Array(items))
}

/// Lie un remboursement à son achat et reprend sa catégorie.
pub fn link_refund(c: &Connection, id: i64, purchase: i64) -> Result<Value> {
    let (refund, bought) = (find_transaction(c, id)?, find_transaction(c, purchase)?);
    check_refund(&refund, &bought, refunded(c, purchase, Some(id))?)?;
    c.execute(
        "UPDATE transactions SET refund_of = ?2, category_id = ?3 WHERE id = ?1",
        params![id, purchase, bought.category_id],
    )?;
    Ok(Value::Null)
}

/// Retire le lien de virement ou de remboursement porté par l'opération.
pub fn unlink(c: &Connection, id: i64) -> Result<Value> {
    let t = find_transaction(c, id)?;
    if let Some(transfer) = t.transfer_id {
        c.execute("DELETE FROM transfers WHERE id = ?1", [transfer])?;
    }
    c.execute(
        "UPDATE transactions SET refund_of = NULL WHERE id = ?1",
        [id],
    )?;
    Ok(Value::Null)
}
