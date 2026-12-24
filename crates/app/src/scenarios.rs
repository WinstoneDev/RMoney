//! Scénarios de vie saisis et comparés dans une devise de référence.
use crate::error::{refuse, Error, Result};
use crate::planning::realized;
use crate::support::*;
use rmoney::date::Date;
use rmoney::money::Currency;
use rmoney::scenario::{parse_rate, Rate, Scenario};
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct Save {
    id: Option<i64>,
    name: String,
    currency: String,
    /// Devise de référence du taux saisi.
    base: String,
    salary: String,
    bonus_yearly: String,
    other_income: String,
    housing: String,
    living: String,
    setup_cost: String,
    car_monthly: String,
    car_target: String,
    rate: Option<String>,
    rate_on: Option<String>,
    notes: String,
}

pub fn save(c: &Connection, s: Save, today: Date) -> Result<Value> {
    let (cur, base) = (currency(&s.currency)?, currency(&s.base)?);
    let filled = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    let rate = match (filled(&s.rate), filled(&s.rate_on)) {
        _ if cur == base => None,
        (None, None) => None,
        (Some(r), Some(on)) => {
            let nano = parse_rate(&r).ok_or_else(|| {
                Error::Refused("Taux : saisir un nombre positif, par exemple 1,0425.".into())
            })?;
            let on = date(&on)?;
            if on > today {
                return refuse("La date du taux est dans le futur.");
            }
            Some((nano, on.to_string()))
        }
        _ => return refuse("Un taux de change va toujours avec sa date."),
    };
    let amount = |raw: &str, field: &str| positive(raw, cur, field);
    let salary = amount(&s.salary, "Salaire")?;
    if salary == 0 {
        return refuse("Salaire : saisir un montant.");
    }
    let args = params![
        s.id,
        text(&s.name, "Nom", 60)?,
        cur.code(),
        salary,
        amount(&s.bonus_yearly, "Primes")?,
        amount(&s.other_income, "Autres revenus")?,
        amount(&s.housing, "Logement")?,
        amount(&s.living, "Vie courante")?,
        amount(&s.setup_cost, "Installation")?,
        amount(&s.car_monthly, "Épargne automobile")?,
        amount(&s.car_target, "Cible automobile")?,
        rate.as_ref().map(|r| r.0),
        rate.as_ref().map(|r| &r.1),
        rate.as_ref().map(|_| base.code()),
        s.notes.trim().chars().take(500).collect::<String>()
    ];
    touched(c.execute(
        if s.id.is_some() {
            "UPDATE scenarios SET name = ?2, currency = ?3, salary = ?4, bonus_yearly = ?5,
                other_income = ?6, housing = ?7, living = ?8, setup_cost = ?9, car_monthly = ?10,
                car_target = ?11, rate_nano = ?12, rate_on = ?13, rate_base = ?14, notes = ?15
             WHERE id = ?1"
        } else {
            "INSERT INTO scenarios (id, name, currency, salary, bonus_yearly, other_income, housing,
                living, setup_cost, car_monthly, car_target, rate_nano, rate_on, rate_base, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"
        },
        args,
    )?)?;
    Ok(Value::Null)
}

fn rate_text(nano: i64) -> String {
    let s = format!("{}.{:09}", nano / 1_000_000_000, nano % 1_000_000_000);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

struct Row {
    id: i64,
    name: String,
    notes: String,
    rate_base: Option<Currency>,
    scenario: Scenario,
}

fn load(c: &Connection) -> Result<Vec<Row>> {
    let mut q = c.prepare_cached(
        "SELECT id, name, currency, salary, bonus_yearly, other_income, housing, living,
            setup_cost, car_monthly, car_target, rate_nano, rate_on, rate_base, notes
         FROM scenarios ORDER BY id",
    )?;
    let rows = q.query_map([], |r| {
        let nano: Option<i64> = r.get(11)?;
        Ok(Row {
            id: r.get(0)?,
            name: r.get(1)?,
            notes: r.get(14)?,
            rate_base: match nano {
                Some(_) => Some(row_currency(r, 13)?),
                None => None,
            },
            scenario: Scenario {
                currency: row_currency(r, 2)?,
                salary: r.get(3)?,
                bonus_yearly: r.get(4)?,
                other_income: r.get(5)?,
                housing: r.get(6)?,
                living: r.get(7)?,
                setup_cost: r.get(8)?,
                car_monthly: r.get(9)?,
                car_target: r.get(10)?,
                rate: match (nano, row_date_opt(r, 12)?) {
                    (Some(nano), Some(on)) => Some(Rate { nano, on }),
                    _ => None,
                },
            },
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn compare(
    c: &Connection,
    base: &str,
    months: u32,
    shock_percent: u8,
    today: Date,
) -> Result<Value> {
    let base = currency(base)?;
    let months = months.clamp(1, 120);
    let shock = i32::from(shock_percent.clamp(1, 50)) * 100;
    let items = load(c)?
        .into_iter()
        .map(|mut row| {
            // Un taux saisi vers une autre devise de référence ne vaut rien ici.
            let shown = row.scenario.rate;
            if row.rate_base != Some(base) {
                row.scenario.rate = None;
            }
            let (s, cur) = (&row.scenario, row.scenario.currency);
            let d = |n| decimal(n, cur);
            let foreign = cur != base;
            let outcome = |bp| s.outcome(base, months, bp);
            let result = match outcome(0) {
                Err(e) => json!({ "error": e.to_string() }),
                Ok(o) => json!({
                    "monthly_net": d(o.monthly_net),
                    "monthly_net_base": decimal(o.monthly_net_base, base),
                    "car_saved": d(o.car_saved),
                    "car_saved_base": decimal(o.car_saved_base, base),
                    "car_month": o.car_month,
                    "available": d(o.available),
                    "available_base": decimal(o.available_base, base),
                    "low": outcome(-shock).ok().filter(|_| foreign).map(|o| decimal(o.available_base, base)),
                    "high": outcome(shock).ok().filter(|_| foreign).map(|o| decimal(o.available_base, base)),
                }),
            };
            json!({
                "id": row.id, "name": row.name, "notes": row.notes, "currency": cur.code(),
                "salary": d(s.salary), "bonus_yearly": d(s.bonus_yearly),
                "other_income": d(s.other_income), "housing": d(s.housing), "living": d(s.living),
                "setup_cost": d(s.setup_cost), "car_monthly": d(s.car_monthly),
                "car_target": d(s.car_target),
                "rate": shown.map(|r| rate_text(r.nano)),
                "rate_on": shown.map(|r| r.on.to_string()),
                "rate_base": row.rate_base.map(Currency::code),
                "result": result,
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "base": base.code(), "months": months, "shock": shock / 100,
        "items": items, "realized": realized(c, base, today)?,
    }))
}
