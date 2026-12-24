//! Budget mensuel, enveloppes, récurrences, réserves et trésorerie.
use crate::accounts::balance;
use crate::error::{refuse, Error, Result};
use crate::support::*;
use rmoney::budget::{gaps, Budget, Coverage};
use rmoney::date::{Date, Month};
use rmoney::ledger::Transaction;
use rmoney::money::Currency;
use rmoney::recurrence::{detect, Expected, Period, Recurrence, Seen};
use rmoney::reserve::Reserve;
use rmoney::text::{merchant, normalize};
use rmoney::treasury::{project, Event};
use rusqlite::{params, Connection, Row};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn coverage(c: &Connection, cur: Currency) -> Result<Vec<Coverage>> {
    let mut q = c.prepare_cached(
        "SELECT a.name,
            min(a.opening_on, COALESCE((SELECT min(booked_on) FROM transactions WHERE account_id = a.id), a.opening_on)),
            NULLIF(max(COALESCE((SELECT max(booked_on) FROM transactions WHERE account_id = a.id), ''),
                COALESCE((SELECT max(on_date) FROM statements WHERE account_id = a.id), '')), '')
         FROM accounts a WHERE a.currency = ?1 ORDER BY a.name",
    )?;
    let rows = q.query_map([cur.code()], |r| {
        Ok(Coverage {
            account: r.get(0)?,
            since: row_date(r, 1)?,
            until: row_date_opt(r, 2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Budgets de `from` à `to` inclus, indexés par mois.
fn budgets(c: &Connection, cur: Currency, from: Month, to: Month) -> Result<Vec<(Month, Budget)>> {
    let mut out: Vec<_> = (0..=from.until(to).max(0))
        .map(|n| (from.plus(n), Budget::new(cur)))
        .collect();
    let on = budget_date(c)?;
    let mut q = c.prepare_cached(&format!(
        "SELECT {TX}, {KIND} FROM {TX_FROM} LEFT JOIN categories k ON k.id = t.category_id
         WHERE a.currency = ?1 AND {on} BETWEEN ?2 AND ?3"
    ))?;
    let by_value = on != "t.booked_on";
    let mut rows = q.query(params![
        cur.code(),
        from.first().to_string(),
        to.last().to_string()
    ])?;
    while let Some(r) = rows.next()? {
        let t = transaction(r)?;
        let category = r
            .get::<_, Option<String>>(TX_COLUMNS)?
            .as_deref()
            .map(kind)
            .transpose()?;
        let day = t.value_on.filter(|_| by_value).unwrap_or(t.booked_on);
        if let Some((_, b)) = usize::try_from(from.until(day.month()))
            .ok()
            .and_then(|i| out.get_mut(i))
        {
            b.add(&t, category)?;
        }
    }
    Ok(out)
}

fn envelopes(c: &Connection, cur: Currency, month: Month) -> Result<BTreeMap<i64, i64>> {
    let mut q = c.prepare_cached(
        "SELECT category_id, amount_minor FROM envelopes e
         WHERE currency = ?1 AND amount_minor > 0
            AND category_id IN (SELECT id FROM categories WHERE NOT internal) AND month_from =
            (SELECT max(month_from) FROM envelopes
             WHERE category_id = e.category_id AND currency = ?1 AND month_from <= ?2)",
    )?;
    let rows = q.query_map([cur.code(), &month.to_string()], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn budget(c: &Connection, month_s: &str, cur: &str, today: Date) -> Result<Value> {
    let (month, cur) = (month(month_s)?, currency(cur)?);
    let cover = coverage(c, cur)?;
    let all = budgets(c, cur, month.plus(-11), month)?;
    let history: Vec<Value> = all
        .iter()
        .map(|(m, b)| {
            json!({
                "month": m.to_string(),
                "income": decimal(b.income, cur),
                "expense": decimal(b.expense, cur),
                "complete": gaps(*m, today, &cover).is_empty(),
            })
        })
        .collect();
    let Some((_, current)) = all.last() else {
        return refuse("Mois invalide.");
    };
    let env = envelopes(c, cur, month)?;
    let mut q = c.prepare_cached(&format!("SELECT k.id, k.name, {KIND} FROM categories k"))?;
    let mut lines = q
        .query_map([], |r| {
            Ok((r.get(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?
        .collect::<rusqlite::Result<Vec<(i64, String, String)>>>()?
        .into_iter()
        .map(|(id, name, kind)| {
            let total = current.by_category.get(&Some(id)).copied().unwrap_or(0);
            (total, Some(id), name, kind, env.get(&id).copied())
        })
        .collect::<Vec<_>>();
    if let Some(total) = current.by_category.get(&None) {
        lines.push((
            *total,
            None,
            "Sans catégorie".into(),
            "expense".into(),
            None,
        ));
    }
    lines.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
    let categories: Vec<Value> = lines
        .into_iter()
        .map(|(total, id, name, kind, envelope)| {
            json!({
                "id": id, "name": name, "kind": kind, "total": decimal(total, cur),
                "envelope": envelope.map(|e| decimal(e, cur)),
                "left": envelope.map(|e| decimal(e.saturating_add(total), cur)),
            })
        })
        .collect();
    Ok(json!({
        "month": month.to_string(), "currency": cur.code(),
        "income": decimal(current.income, cur),
        "expense": decimal(current.expense, cur),
        "net": decimal(current.net(), cur),
        "allocated": decimal(env.values().sum(), cur),
        "gaps": gaps(month, today, &cover).iter().map(ToString::to_string).collect::<Vec<_>>(),
        "categories": categories, "history": history,
    }))
}

pub fn set_envelope(
    c: &Connection,
    category: i64,
    cur: &str,
    month_s: &str,
    amount: &str,
) -> Result<Value> {
    let (month, cur) = (month(month_s)?, currency(cur)?);
    let expense: bool = c.query_row(
        "SELECT EXISTS (SELECT 1 FROM categories WHERE id = ?1 AND kind = 'expense' AND NOT internal)",
        [category],
        |r| r.get(0),
    )?;
    if !expense {
        return refuse("Une enveloppe porte sur une catégorie de dépense.");
    }
    c.execute(
        "INSERT INTO envelopes VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET amount_minor = excluded.amount_minor",
        params![
            category,
            cur.code(),
            month.to_string(),
            positive(amount, cur, "Enveloppe")?
        ],
    )?;
    Ok(Value::Null)
}

// ---------------------------------------------------------------- récurrences

struct Stored {
    id: i64,
    account_id: i64,
    account: String,
    currency: Currency,
    merchant: String,
    label: String,
    category_id: Option<i64>,
    rule: Recurrence,
}

fn stored(c: &Connection) -> Result<Vec<Stored>> {
    let mut q = c.prepare_cached(
        "SELECT r.id, r.account_id, a.name, a.currency, r.merchant, r.label, r.category_id,
            r.amount_minor, r.period, r.anchor, r.ended_on
         FROM recurrences r JOIN accounts a ON a.id = r.account_id
         ORDER BY r.ended_on IS NOT NULL, r.label COLLATE NOCASE",
    )?;
    let rows = q.query_map([], |r: &Row| {
        Ok((
            Stored {
                id: r.get(0)?,
                account_id: r.get(1)?,
                account: r.get(2)?,
                currency: row_currency(r, 3)?,
                merchant: r.get(4)?,
                label: r.get(5)?,
                category_id: r.get(6)?,
                rule: Recurrence {
                    amount_minor: r.get(7)?,
                    period: Period::Monthly,
                    anchor: row_date(r, 9)?,
                    ended_on: row_date_opt(r, 10)?,
                },
            },
            r.get::<_, String>(8)?,
        ))
    })?;
    rows.map(|row| {
        let (mut s, p) = row?;
        s.rule.period = period(&p)?;
        Ok(s)
    })
    .collect()
}

/// Même marchand, même sens, montant à 30 % près.
fn matches(s: &Stored, account: i64, merchant: &str, amount: i64) -> bool {
    let (a, b) = (s.rule.amount_minor.abs(), amount.abs());
    s.account_id == account
        && s.merchant == merchant
        && s.rule.amount_minor.signum() == amount.signum()
        && (a - b).abs() * 10 <= a.max(b) * 3
}

fn seen_since(c: &Connection, from: Date) -> Result<Vec<Seen>> {
    let mut q = c.prepare_cached(
        "SELECT account_id, label_norm, booked_on, amount_minor FROM transactions
         WHERE booked_on >= ?1 AND transfer_id IS NULL AND refund_of IS NULL
            AND (category_id IS NULL OR category_id IN (SELECT id FROM categories WHERE NOT internal))
         ORDER BY booked_on",
    )?;
    let rows = q.query_map([from.to_string()], |r| {
        Ok(Seen {
            account_id: r.get(0)?,
            merchant: merchant(r.get_ref(1)?.as_str()?),
            on: row_date(r, 2)?,
            amount_minor: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn upcoming(s: &Stored, seen: &[Seen], today: Date, until: Date) -> Vec<Expected> {
    let realized: Vec<Date> = seen
        .iter()
        .filter(|o| matches(s, o.account_id, &o.merchant, o.amount_minor))
        .map(|o| o.on)
        .collect();
    s.rule.upcoming(&realized, today, until)
}

pub fn recurrences(c: &Connection, today: Date) -> Result<Value> {
    let known = stored(c)?;
    let seen = seen_since(c, today.add_months(-26))?;
    let recent = today.add_days(-45);
    let start = seen.partition_point(|s| s.on < recent);
    let confirmed: Vec<Value> = known
        .iter()
        .map(|s| {
            let next = upcoming(s, &seen[start..], today, today.add_months(13));
            json!({
                "id": s.id, "account_id": s.account_id, "account": s.account, "label": s.label,
                "merchant": s.merchant, "currency": s.currency.code(),
                "amount": decimal(s.rule.amount_minor, s.currency),
                "period": period_name(s.rule.period), "anchor": s.rule.anchor.to_string(),
                "ended_on": s.rule.ended_on.map(|d| d.to_string()),
                "category_id": s.category_id,
                "next_on": next.first().map(|e| e.on.to_string()),
                "late": next.first().is_some_and(|e| e.late),
            })
        })
        .collect();

    let mut q = c.prepare_cached("SELECT account_id, merchant FROM ignored_recurrences")?;
    let ignored: BTreeSet<(i64, String)> = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut candidates = Vec::new();
    for d in detect(&seen, today) {
        if known
            .iter()
            .any(|s| matches(s, d.account_id, &d.merchant, d.amount_minor))
            || ignored.contains(&(d.account_id, d.merchant.clone()))
        {
            continue;
        }
        let cur = account_currency(c, d.account_id)?;
        candidates.push(json!({
            "account_id": d.account_id,
            "account": crate::accounts::account_name(c, d.account_id)?,
            "merchant": d.merchant, "period": period_name(d.period),
            "amount": decimal(d.amount_minor, cur), "currency": cur.code(),
            "count": d.count, "last_on": d.last_on.to_string(),
        }));
    }
    Ok(json!({ "confirmed": confirmed, "candidates": candidates }))
}

#[derive(Deserialize)]
pub struct SaveRecurrence {
    id: Option<i64>,
    account_id: i64,
    /// Marchand détecté ; déduit du libellé pour une saisie manuelle.
    merchant: Option<String>,
    label: String,
    amount: String,
    period: String,
    anchor: String,
    ended_on: Option<String>,
    category_id: Option<i64>,
}

pub fn save_recurrence(c: &Connection, s: SaveRecurrence) -> Result<Value> {
    let cur = account_currency(c, s.account_id)?;
    let label = text(&s.label, "Libellé", 80)?;
    let amount = signed(&s.amount, cur)?;
    if amount == 0 {
        return refuse("Saisir un montant différent de zéro.");
    }
    let key = match s.merchant.filter(|m| !m.trim().is_empty()) {
        Some(m) => m,
        None => merchant(&normalize(&label)),
    };
    // À défaut de choix, reprendre la catégorie la plus récente du marchand.
    let category = match s.category_id {
        None if s.id.is_none() => c
            .prepare(
                "SELECT category_id, label_norm FROM transactions
                 WHERE account_id = ?1 AND category_id IS NOT NULL
                 ORDER BY booked_on DESC LIMIT 2000",
            )?
            .query_map([s.account_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?
            .filter_map(rusqlite::Result::ok)
            .find(|(_, l)| merchant(l) == key)
            .map(|r| r.0),
        other => other,
    };
    let args = params![
        s.id,
        s.account_id,
        key,
        label,
        amount,
        period_name(period(&s.period)?),
        date(&s.anchor)?.to_string(),
        date_opt(s.ended_on.as_deref())?.map(|d| d.to_string()),
        category
    ];
    touched(c.execute(
        if s.id.is_some() {
            "UPDATE recurrences SET account_id = ?2, merchant = ?3, label = ?4, amount_minor = ?5,
                period = ?6, anchor = ?7, ended_on = ?8, category_id = ?9 WHERE id = ?1"
        } else {
            "INSERT INTO recurrences (id, account_id, merchant, label, amount_minor, period,
                anchor, ended_on, category_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
        },
        args,
    )?)?;
    Ok(Value::Null)
}

/// Résilie à partir d'une date, ou réactive avec `None`.
pub fn end_recurrence(c: &Connection, id: i64, on: Option<&str>) -> Result<Value> {
    touched(c.execute(
        "UPDATE recurrences SET ended_on = ?2 WHERE id = ?1",
        params![id, date_opt(on)?.map(|d| d.to_string())],
    )?)?;
    Ok(Value::Null)
}

pub fn ignore_recurrence(c: &Connection, account: i64, merchant: &str) -> Result<Value> {
    c.execute(
        "INSERT OR IGNORE INTO ignored_recurrences VALUES (?1, ?2)",
        params![account, merchant],
    )?;
    Ok(Value::Null)
}

pub fn restore_ignored(c: &Connection) -> Result<Value> {
    Ok(json!({ "restored": c.execute("DELETE FROM ignored_recurrences", [])? }))
}

// -------------------------------------------------------------------- réserves

#[derive(Deserialize)]
pub struct SaveReserve {
    id: Option<i64>,
    name: String,
    currency: String,
    target: String,
    saved: String,
    due_on: Option<String>,
    yearly: bool,
}

pub fn save_reserve(c: &Connection, s: SaveReserve) -> Result<Value> {
    let cur = currency(&s.currency)?;
    let target = positive(&s.target, cur, "Montant visé")?;
    if target == 0 {
        return refuse("Montant visé : saisir un montant.");
    }
    let due = date_opt(s.due_on.as_deref())?;
    if s.yearly && due.is_none() {
        return refuse("Une dépense annuelle demande une échéance.");
    }
    let args = params![
        s.id,
        text(&s.name, "Nom", 60)?,
        cur.code(),
        target,
        positive(&s.saved, cur, "Déjà réservé")?,
        due.map(|d| d.to_string()),
        s.yearly
    ];
    touched(c.execute(
        if s.id.is_some() {
            "UPDATE reserves SET name = ?2, currency = ?3, target_minor = ?4, saved_minor = ?5,
                due_on = ?6, yearly = ?7 WHERE id = ?1"
        } else {
            "INSERT INTO reserves (id, name, currency, target_minor, saved_minor, due_on, yearly)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"
        },
        args,
    )?)?;
    Ok(Value::Null)
}

fn load_reserves(c: &Connection, cur: Currency) -> Result<Vec<(i64, String, Reserve)>> {
    let mut q = c.prepare_cached(
        "SELECT id, name, target_minor, saved_minor, due_on, yearly FROM reserves
         WHERE currency = ?1 ORDER BY due_on IS NULL, due_on, name",
    )?;
    let rows = q.query_map([cur.code()], |r| {
        Ok((
            r.get(0)?,
            r.get(1)?,
            Reserve {
                target_minor: r.get(2)?,
                saved_minor: r.get(3)?,
                due_on: row_date_opt(r, 4)?,
                yearly: r.get(5)?,
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn reserves(c: &Connection, cur: &str, today: Date) -> Result<Value> {
    let cur = currency(cur)?;
    let mut effort = 0i64;
    let items: Vec<Value> = load_reserves(c, cur)?
        .into_iter()
        .map(|(id, name, r)| {
            let p = r.plan(today);
            if !p.overdue {
                effort = effort.saturating_add(p.monthly_minor);
            }
            json!({
                "id": id, "name": name, "currency": cur.code(),
                "target": decimal(r.target_minor, cur), "saved": decimal(r.saved_minor, cur),
                "due_on": r.due_on.map(|d| d.to_string()), "yearly": r.yearly,
                "next_due": p.due_on.map(|d| d.to_string()),
                "monthly": decimal(p.monthly_minor, cur), "overdue": p.overdue,
            })
        })
        .collect();
    Ok(json!({ "items": items, "monthly": decimal(effort, cur) }))
}

// ------------------------------------------------------------------ trésorerie

struct Planned {
    event: Event,
    label: String,
    source: &'static str,
    late: bool,
}

/// Échéancier d'une devise : confirmé, daté ou explicitement demandé
/// (`with_envelopes`). Les récurrences seulement détectées en sont absentes.
pub fn treasury(
    c: &Connection,
    cur: &str,
    months: u8,
    with_envelopes: bool,
    today: Date,
) -> Result<Value> {
    let cur = currency(cur)?;
    let until = today.add_months(i32::from(months.clamp(1, 24)));
    let mut plan: Vec<Planned> = Vec::new();

    let mut q = c.prepare_cached("SELECT id FROM accounts WHERE currency = ?1")?;
    let ids: Vec<i64> = q
        .query_map([cur.code()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let total_on = |on: Date| -> Result<i64> {
        ids.iter().try_fold(0i64, |sum, id| {
            sum.checked_add(balance(c, *id, on)?)
                .ok_or_else(|| Error::Refused("Solde hors limites.".into()))
        })
    };

    // Opérations déjà enregistrées avec une date future.
    let mut q = c.prepare_cached(&format!(
        "SELECT {TX} FROM {TX_FROM}
         WHERE a.currency = ?1 AND t.booked_on > ?2 AND t.booked_on <= ?3"
    ))?;
    let dated = q
        .query_map(
            [cur.code(), &today.to_string(), &until.to_string()],
            transaction,
        )?
        .collect::<rusqlite::Result<Vec<Transaction>>>()?;
    plan.extend(dated.into_iter().map(|t| Planned {
        event: Event {
            on: t.booked_on,
            amount_minor: t.amount_minor,
        },
        label: t.label,
        source: "dated",
        late: false,
    }));

    let seen = seen_since(c, today.add_days(-45))?;
    // Part des enveloppes déjà couverte par des récurrences, par mois.
    let mut covered: BTreeMap<(Month, i64), i64> = BTreeMap::new();
    for s in stored(c)?.into_iter().filter(|s| s.currency == cur) {
        for e in upcoming(&s, &seen, today, until) {
            if let Some(k) = s.category_id {
                let month = e.on.max(today).month();
                *covered.entry((month, k)).or_default() -= s.rule.amount_minor;
            }
            plan.push(Planned {
                event: Event {
                    on: e.on,
                    amount_minor: s.rule.amount_minor,
                },
                label: s.label.clone(),
                source: "recurrence",
                late: e.late,
            });
        }
    }

    for (_, name, r) in load_reserves(c, cur)? {
        let Some(mut due) = r.plan(today).due_on.filter(|d| *d >= today) else {
            continue;
        };
        while due <= until {
            plan.push(Planned {
                event: Event {
                    on: due,
                    amount_minor: -r.target_minor,
                },
                label: name.clone(),
                source: "reserve",
                late: false,
            });
            if !r.yearly {
                break;
            }
            due = due.add_months(12);
        }
    }

    if with_envelopes {
        let current = budgets(c, cur, today.month(), today.month())?;
        let names = category_names(c)?;
        // Seuls les mois entiers dans l'horizon portent une enveloppe.
        for n in 0..=today.month().until(until.month()) {
            let month = today.month().plus(n);
            if month.last() > until {
                break;
            }
            for (category, amount) in envelopes(c, cur, month)? {
                let spent = match n {
                    0 => current
                        .iter()
                        .filter_map(|(_, b)| b.by_category.get(&Some(category)))
                        .sum::<i64>(),
                    _ => 0,
                };
                let planned = covered.get(&(month, category)).copied().unwrap_or(0);
                let left = amount + spent - planned.max(0);
                if left > 0 {
                    plan.push(Planned {
                        event: Event {
                            on: month.last(),
                            amount_minor: -left,
                        },
                        label: names.get(&category).cloned().unwrap_or_default(),
                        source: "envelope",
                        late: false,
                    });
                }
            }
        }
    }

    plan.sort_by(|a, b| {
        a.event
            .on
            .cmp(&b.event.on)
            .then_with(|| a.label.cmp(&b.label))
    });
    let events: Vec<Event> = plan.iter().map(|p| p.event).collect();
    let start = total_on(today)?;
    let Some(p) = project(today, start, &events) else {
        return refuse("Projection hors limites.");
    };
    let past = (0..=12)
        .rev()
        .map(|w| {
            let on = today.add_days(-7 * w);
            Ok(json!([on.to_string(), decimal(total_on(on)?, cur)]))
        })
        .collect::<Result<Vec<_>>>()?;
    let point = |(on, n): &(Date, i64)| json!([on.to_string(), decimal(*n, cur)]);
    Ok(json!({
        "currency": cur.code(), "until": until.to_string(),
        "balance": decimal(start, cur),
        "lowest": point(&p.lowest),
        "past": past,
        "points": p.points.iter().map(point).collect::<Vec<_>>(),
        "events": plan.iter().map(|p| json!({
            "on": p.event.on.to_string(), "amount": decimal(p.event.amount_minor, cur),
            "label": p.label, "source": p.source, "late": p.late,
        })).collect::<Vec<_>>(),
    }))
}

fn category_names(c: &Connection) -> Result<BTreeMap<i64, String>> {
    let mut q = c.prepare_cached("SELECT id, name FROM categories")?;
    let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Moyennes réalisées sur les derniers mois complets, pour situer une projection.
pub fn realized(c: &Connection, cur: Currency, today: Date) -> Result<Value> {
    let cover = coverage(c, cur)?;
    let last = today.month().plus(-1);
    let months: Vec<Budget> = budgets(c, cur, last.plus(-11), last)?
        .into_iter()
        .rev()
        .filter(|(m, _)| gaps(*m, today, &cover).is_empty())
        .take(3)
        .map(|(_, b)| b)
        .collect();
    let n = months.len() as i64;
    if n == 0 {
        return Ok(json!({ "months": 0 }));
    }
    // Arrondi au plus proche ; le net se déduit pour rester la différence exacte.
    let mean = |f: fn(&Budget) -> i64| {
        let sum: i64 = months.iter().map(f).sum();
        (2 * sum + n * sum.signum()) / (2 * n)
    };
    let (income, expense) = (mean(|b| b.income), mean(|b| b.expense));
    Ok(json!({
        "months": n,
        "income": decimal(income, cur),
        "expense": decimal(expense, cur),
        "net": decimal(income - expense, cur),
    }))
}
