//! Import en deux temps : aperçu sans écriture, puis enregistrement atomique.
use crate::accounts::{account_name, Rules};
use crate::error::{refuse, Error, Result};
use crate::operations::{detect_transfers, insert};
use crate::support::*;
use rmoney::date::{Date, DateOrder};
use rmoney::import::*;
use rmoney::money::DecimalMark;
use rmoney::text::normalize;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const PAGE: usize = 100;

/// Fichier décodé, gardé en mémoire le temps de l'aperçu.
pub struct Pending {
    name: String,
    text: String,
    encoding: Encoding,
}

/// Configuration échangée avec l'interface. Colonnes numérotées dès zéro.
#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    separator: char,
    first_row: usize,
    date_order: String,
    decimal: String,
    date: usize,
    label: usize,
    amount: Option<usize>,
    debit: Option<usize>,
    credit: Option<usize>,
    value_date: Option<usize>,
    external_id: Option<usize>,
}

impl From<ImportConfig> for Config {
    fn from(c: ImportConfig) -> Self {
        let (amount, debit, credit) = match c.amount {
            AmountColumns::Signed(i) => (Some(i), None, None),
            AmountColumns::Split { debit, credit } => (None, Some(debit), Some(credit)),
        };
        Self {
            separator: c.separator,
            first_row: c.first_row,
            date_order: match c.date_order {
                DateOrder::Dmy => "dmy",
                DateOrder::Mdy => "mdy",
                DateOrder::Ymd => "ymd",
            }
            .into(),
            decimal: match c.decimal {
                DecimalMark::Comma => "comma",
                DecimalMark::Dot => "dot",
            }
            .into(),
            date: c.date,
            label: c.label,
            amount,
            debit,
            credit,
            value_date: c.value_date,
            external_id: c.external_id,
        }
    }
}

impl Config {
    fn typed(&self) -> Result<ImportConfig> {
        if !matches!(self.separator, ';' | ',' | '\t' | '|') {
            return refuse("Séparateur non pris en charge.");
        }
        Ok(ImportConfig {
            separator: self.separator,
            first_row: self.first_row,
            date_order: match self.date_order.as_str() {
                "dmy" => DateOrder::Dmy,
                "mdy" => DateOrder::Mdy,
                "ymd" => DateOrder::Ymd,
                _ => return refuse("Format de date inconnu."),
            },
            decimal: match self.decimal.as_str() {
                "comma" => DecimalMark::Comma,
                "dot" => DecimalMark::Dot,
                _ => return refuse("Signe décimal inconnu."),
            },
            date: self.date,
            label: self.label,
            amount: match (self.amount, self.debit, self.credit) {
                (Some(i), None, None) => AmountColumns::Signed(i),
                (None, Some(debit), Some(credit)) if debit != credit => {
                    AmountColumns::Split { debit, credit }
                }
                _ => {
                    return refuse(
                        "Choisir une colonne montant, ou une colonne débit et une colonne crédit.",
                    )
                }
            },
            value_date: self.value_date,
            external_id: self.external_id,
        })
    }
}

pub fn load(name: &str, bytes: &[u8]) -> Result<(Pending, Value)> {
    if bytes.len() > MAX_BYTES {
        return refuse("Fichier trop volumineux (32 Mio au plus).");
    }
    let decoded = decode(bytes)?;
    let config = Config::from(suggest(&decoded.text)?);
    let name: String = name.chars().filter(|c| !c.is_control()).take(120).collect();
    let info = json!({
        "name": name,
        "encoding": match decoded.encoding {
            Encoding::Utf8 => "UTF-8",
            Encoding::Windows1252 => "Windows-1252",
        },
        "config": config,
    });
    let pending = Pending {
        name,
        text: decoded.text,
        encoding: decoded.encoding,
    };
    Ok((pending, info))
}

#[derive(Deserialize)]
pub struct Preview {
    account_id: i64,
    config: Config,
    /// `all`, `new`, `duplicate` ou `error`.
    #[serde(default)]
    show: String,
    #[serde(default)]
    offset: usize,
}

/// Empreintes déjà présentes sur la période du fichier.
fn known(c: &Connection, account: i64, rows: &[PreviewRow]) -> Result<Known> {
    let mut known = Known::default();
    let has_ids = rows
        .iter()
        .filter_map(|r| r.draft.as_ref().ok())
        .any(|d| d.external_id.is_some());
    let dates = || {
        rows.iter()
            .filter_map(|r| Some(r.draft.as_ref().ok()?.booked_on))
    };
    let (Some(min), Some(max)) = (dates().min(), dates().max()) else {
        return Ok(known);
    };
    // L'empreinte commence par la date d'origine : elle suit donc l'ordre des
    // dates même si l'utilisateur a ensuite déplacé l'opération.
    let mut q = c.prepare_cached(
        "SELECT dedup_key, external_id FROM transactions
         WHERE account_id = ?1 AND ((dedup_key >= ?2 AND dedup_key < ?3)
            OR (?4 AND external_id IS NOT NULL))",
    )?;
    let mut found = q.query(params![
        account,
        min.to_string(),
        max.add_days(1).to_string(),
        has_ids
    ])?;
    while let Some(r) = found.next()? {
        known.insert(r.get(0)?, r.get(1)?);
    }
    Ok(known)
}

fn status_name(s: Status) -> &'static str {
    match s {
        Status::New => "new",
        Status::Duplicate => "duplicate",
        Status::Error => "error",
    }
}

pub fn preview_page(c: &Connection, p: &Pending, q: Preview) -> Result<Value> {
    let cur = account_currency(c, q.account_id)?;
    let config = q.config.typed()?;
    let rows = preview(&p.text, &config, cur)?;
    let statuses = classify(&rows, &known(c, q.account_id, &rows)?);
    let count = |s| statuses.iter().filter(|x| **x == s).count();
    let new = || {
        rows.iter()
            .zip(&statuses)
            .filter(|(_, s)| **s == Status::New)
            .filter_map(|(r, _)| r.draft.as_ref().ok())
    };
    let sum = |sign: i64| -> i64 {
        new()
            .map(|d| d.amount_minor)
            .filter(|n| n.signum() == sign)
            .fold(0, i64::saturating_add)
    };
    let items: Vec<Value> = rows
        .iter()
        .zip(&statuses)
        .filter(|(_, s)| matches!(q.show.as_str(), "" | "all") || status_name(**s) == q.show)
        .skip(q.offset)
        .take(PAGE)
        .map(|(r, s)| match &r.draft {
            Ok(d) => json!({
                "line": r.line, "status": status_name(*s),
                "booked_on": d.booked_on.to_string(),
                "value_on": d.value_on.map(|v| v.to_string()),
                "label": d.label, "amount": decimal(d.amount_minor, cur),
            }),
            Err(e) => json!({
                "line": r.line, "status": "error",
                "errors": e.iter().map(ToString::to_string).collect::<Vec<_>>(),
            }),
        })
        .collect();
    Ok(json!({
        "columns": columns(&p.text, config.separator, config.first_row),
        "currency": cur.code(),
        "encoding_guess": p.encoding == Encoding::Windows1252,
        "new": count(Status::New),
        "duplicate": count(Status::Duplicate),
        "error": count(Status::Error),
        "income": decimal(sum(1), cur),
        "expense": decimal(sum(-1), cur),
        "from": new().map(|d| d.booked_on).min().map(|d| d.to_string()),
        "to": new().map(|d| d.booked_on).max().map(|d| d.to_string()),
        "items": items,
    }))
}

#[derive(Deserialize)]
pub struct Commit {
    account_id: i64,
    config: Config,
    /// Accord explicite pour laisser de côté les lignes en erreur.
    #[serde(default)]
    skip_errors: bool,
    /// Lignes signalées en doublon à importer malgré tout.
    #[serde(default)]
    force: HashSet<usize>,
}

/// Recalcule l'aperçu dans la transaction : ce qui est enregistré correspond
/// à l'état réel de la base, pas à un affichage périmé.
pub fn commit(c: &Connection, p: &Pending, q: Commit, today: Date) -> Result<Value> {
    let cur = account_currency(c, q.account_id)?;
    let rows = preview(&p.text, &q.config.typed()?, cur)?;
    let statuses = classify(&rows, &known(c, q.account_id, &rows)?);
    let errors = statuses.iter().filter(|s| **s == Status::Error).count();
    if errors > 0 && !q.skip_errors {
        return refuse(format!(
            "{errors} ligne(s) en erreur : corriger la configuration ou accepter de les ignorer."
        ));
    }
    let chosen: Vec<_> = rows
        .iter()
        .zip(&statuses)
        .filter(|(r, s)| {
            **s == Status::New || (**s == Status::Duplicate && q.force.contains(&r.line))
        })
        .filter_map(|(r, s)| Some((r.draft.as_ref().ok()?, *s)))
        .collect();
    if chosen.is_empty() {
        return refuse("Aucune nouvelle opération à importer.");
    }
    c.execute(
        "INSERT INTO imports (account_id, file_name, imported_on) VALUES (?1, ?2, ?3)",
        params![q.account_id, p.name, today.to_string()],
    )?;
    let import = c.last_insert_rowid();
    let rules = Rules::load(c)?;
    for (draft, status) in &chosen {
        let category = rules.find(&normalize(&draft.label));
        if *status == Status::Duplicate {
            // L'identifiant de la banque reste porté par la première écriture.
            let mut copy = (*draft).clone();
            copy.external_id = None;
            insert(c, q.account_id, &copy, category, Some(import))?;
        } else {
            insert(c, q.account_id, draft, category, Some(import))?;
        }
    }
    Ok(json!({
        "imported": chosen.len(),
        "linked": detect_transfers(c, Some(import))?,
        "account": account_name(c, q.account_id)?,
    }))
}

pub fn list(c: &Connection) -> Result<Value> {
    let mut q = c.prepare_cached(
        "SELECT i.id, i.file_name, i.imported_on, a.name, count(t.id)
         FROM imports i JOIN accounts a ON a.id = i.account_id
         LEFT JOIN transactions t ON t.import_id = i.id
         GROUP BY i.id ORDER BY i.id DESC LIMIT 50",
    )?;
    let rows = q.query_map([], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "file_name": r.get::<_, String>(1)?,
            "imported_on": r.get::<_, String>(2)?, "account": r.get::<_, String>(3)?,
            "count": r.get::<_, i64>(4)?,
        }))
    })?;
    Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
}

/// Annule un lot entier : ses opérations disparaissent, les liens se défont.
pub fn undo(c: &Connection, id: i64) -> Result<Value> {
    let n = c.execute("DELETE FROM transactions WHERE import_id = ?1", [id])?;
    touched(c.execute("DELETE FROM imports WHERE id = ?1", [id])?)?;
    Ok(json!({ "removed": n }))
}

pub fn missing() -> Error {
    Error::Refused("Choisir d’abord un fichier.".into())
}
