//! Comptes, catégories, règles, rapprochement et réglages.
use crate::error::{refuse, Result};
use crate::support::*;
use rmoney::date::Date;
use rmoney::ledger::Kind;
use rmoney::money::Currency;
use rmoney::text::normalize;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct SaveAccount {
    id: Option<i64>,
    name: String,
    currency: String,
    opening: String,
    opening_on: String,
}

pub fn save(c: &Connection, a: SaveAccount) -> Result<Value> {
    let name = text(&a.name, "Nom", 60)?;
    let cur = currency(&a.currency)?;
    let opening = if a.opening.trim().is_empty() {
        0
    } else {
        signed(&a.opening, cur)?
    };
    let on = date(&a.opening_on)?;
    let taken = "Un compte porte déjà ce nom.";
    let id = match a.id {
        None => {
            unique(
                c.execute(
                    "INSERT INTO accounts (name, currency, opening_minor, opening_on) VALUES (?1, ?2, ?3, ?4)",
                    params![name, cur.code(), opening, on.to_string()],
                ),
                taken,
            )?;
            c.last_insert_rowid()
        }
        Some(id) => {
            let used: bool = c.query_row(
                "SELECT EXISTS (SELECT 1 FROM transactions WHERE account_id = ?1)
                     OR EXISTS (SELECT 1 FROM statements WHERE account_id = ?1)
                     OR EXISTS (SELECT 1 FROM recurrences WHERE account_id = ?1)",
                [id],
                |r| r.get(0),
            )?;
            if used && account_currency(c, id)? != cur {
                return refuse("La devise d’un compte déjà utilisé ne peut pas changer.");
            }
            touched(unique(
                c.execute(
                    "UPDATE accounts SET name = ?2, currency = ?3, opening_minor = ?4, opening_on = ?5 WHERE id = ?1",
                    params![id, name, cur.code(), opening, on.to_string()],
                ),
                taken,
            )?)?;
            id
        }
    };
    Ok(json!({ "id": id }))
}

pub fn delete(c: &Connection, id: i64) -> Result<Value> {
    let count: i64 = c.query_row(
        "SELECT count(*) FROM transactions WHERE account_id = ?1",
        [id],
        |r| r.get(0),
    )?;
    if count > 0 {
        return refuse(format!(
            "Ce compte contient {count} opération(s). Les supprimer ou annuler leurs imports d’abord."
        ));
    }
    c.execute("DELETE FROM imports WHERE account_id = ?1", [id])?;
    touched(c.execute("DELETE FROM accounts WHERE id = ?1", [id])?)?;
    Ok(Value::Null)
}

/// Solde comptable en fin de journée. Les écritures antérieures à l'ouverture
/// sont déjà contenues dans le solde initial.
pub fn balance(c: &Connection, account: i64, on: Date) -> Result<i64> {
    Ok(c.prepare_cached(
        "SELECT CASE WHEN a.opening_on <= ?2 THEN a.opening_minor ELSE 0 END +
            COALESCE((SELECT sum(t.amount_minor) FROM transactions t
             WHERE t.account_id = a.id AND t.booked_on BETWEEN a.opening_on AND ?2), 0)
         FROM accounts a WHERE a.id = ?1",
    )?
    .query_row(params![account, on.to_string()], |r| r.get(0))?)
}

pub fn list(c: &Connection, today: Date) -> Result<Value> {
    let mut q = c.prepare_cached(
        "SELECT a.id, a.name, a.currency, a.opening_minor, a.opening_on,
            count(t.id), max(t.booked_on)
         FROM accounts a LEFT JOIN transactions t ON t.account_id = a.id
         GROUP BY a.id ORDER BY a.name COLLATE NOCASE",
    )?;
    let rows = q
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                row_currency(r, 2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(id, name, cur, opening, opening_on, count, last_on)| {
            Ok(json!({
                "id": id, "name": name, "currency": cur.code(),
                "opening": decimal(opening, cur), "opening_on": opening_on,
                "count": count, "last_on": last_on,
                "balance": decimal(balance(c, id, today)?, cur),
                "statements": statements(c, id, cur)?,
            }))
        })
        .collect::<Result<Vec<_>>>()
        .map(Value::Array)
}

#[derive(Deserialize)]
pub struct SaveStatement {
    account_id: i64,
    on: String,
    balance: String,
}

/// Enregistre un solde bancaire. L'écart reste recalculé à chaque lecture :
/// modifier une opération ancienne le fait réapparaître.
pub fn save_statement(c: &Connection, s: SaveStatement) -> Result<Value> {
    let cur = account_currency(c, s.account_id)?;
    let on = date(&s.on)?;
    let opening: String = c.query_row(
        "SELECT opening_on FROM accounts WHERE id = ?1",
        [s.account_id],
        |r| r.get(0),
    )?;
    if on.to_string() < opening {
        return refuse("Ce solde est antérieur à l’ouverture du compte.");
    }
    c.execute(
        "INSERT INTO statements (account_id, on_date, balance_minor) VALUES (?1, ?2, ?3)
         ON CONFLICT DO UPDATE SET balance_minor = excluded.balance_minor",
        params![s.account_id, on.to_string(), signed(&s.balance, cur)?],
    )?;
    Ok(Value::Null)
}

fn statements(c: &Connection, account: i64, cur: Currency) -> Result<Vec<Value>> {
    let mut q = c.prepare_cached(
        "SELECT id, on_date, balance_minor FROM statements
         WHERE account_id = ?1 ORDER BY on_date DESC LIMIT 12",
    )?;
    let rows = q
        .query_map([account], |r| {
            Ok((r.get::<_, i64>(0)?, row_date(r, 1)?, r.get::<_, i64>(2)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(id, on, bank)| {
            let computed = balance(c, account, on)?;
            Ok(json!({
                "id": id, "on": on.to_string(),
                "balance": decimal(bank, cur),
                "computed": decimal(computed, cur),
                "gap": decimal(bank - computed, cur),
                "balanced": bank == computed,
            }))
        })
        .collect()
}

pub fn categories(c: &Connection) -> Result<Value> {
    let mut q = c.prepare_cached(&format!(
        "SELECT k.id, k.name, {KIND} FROM categories k
         ORDER BY k.internal, k.kind, k.name COLLATE NOCASE"
    ))?;
    let rows = q.query_map([], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?
        }))
    })?;
    Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
}

#[derive(Deserialize)]
pub struct SaveCategory {
    id: Option<i64>,
    name: String,
    kind: String,
}

pub fn save_category(c: &Connection, s: SaveCategory) -> Result<Value> {
    let name = text(&s.name, "Nom", 40)?;
    let kind = kind(&s.kind)?;
    let internal = kind == Kind::Transfer;
    // `kind` n'est pas lu quand `internal` est vrai.
    let kind = kind_name(if internal { Kind::Expense } else { kind });
    let taken = "Cette catégorie existe déjà.";
    match s.id {
        None => unique(
            c.execute(
                "INSERT INTO categories (name, kind, internal) VALUES (?1, ?2, ?3)",
                params![name, kind, internal],
            ),
            taken,
        )?,
        Some(id) => {
            let n = unique(
                c.execute(
                    "UPDATE categories SET name = ?2, kind = ?3, internal = ?4 WHERE id = ?1",
                    params![id, name, kind, internal],
                ),
                taken,
            )?;
            touched(n)?;
            n
        }
    };
    Ok(Value::Null)
}

pub fn rules(c: &Connection) -> Result<Value> {
    let mut q = c.prepare_cached(
        "SELECT r.id, r.pattern, k.name FROM rules r JOIN categories k ON k.id = r.category_id
         ORDER BY r.pattern",
    )?;
    let rows = q.query_map([], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "pattern": r.get::<_, String>(1)?, "category": r.get::<_, String>(2)?
        }))
    })?;
    Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
}

/// Crée la règle et l'applique aux opérations encore sans catégorie.
pub fn save_rule(c: &Connection, pattern: &str, category: i64) -> Result<Value> {
    let pattern = normalize(pattern);
    if pattern.chars().count() < 3 {
        return refuse("Une règle demande au moins trois caractères.");
    }
    c.execute(
        "INSERT INTO rules (pattern, category_id) VALUES (?1, ?2)
         ON CONFLICT DO UPDATE SET category_id = excluded.category_id",
        params![pattern, category],
    )?;
    let n = c.execute(
        "UPDATE transactions SET category_id = ?2
         WHERE category_id IS NULL AND transfer_id IS NULL AND instr(label_norm, ?1) > 0",
        params![pattern, category],
    )?;
    Ok(json!({ "applied": n }))
}

const SETTINGS: &[(&str, &str)] = &[
    ("currency", "EUR"),
    ("basis", "booked"),
    ("theme", "auto"),
    ("autolock", "10"),
    ("updates", "on"),
];

pub fn settings(c: &Connection) -> Result<Value> {
    let mut out = serde_json::Map::new();
    for (key, default) in SETTINGS {
        out.insert((*key).into(), setting(c, key, default)?.into());
    }
    Ok(Value::Object(out))
}

pub fn set_setting(c: &Connection, key: &str, value: &str) -> Result<Value> {
    let valid = match key {
        "currency" => Currency::parse(value).is_some(),
        "basis" => matches!(value, "booked" | "value"),
        "updates" => matches!(value, "on" | "off"),
        "theme" => matches!(value, "auto" | "light" | "dark"),
        "autolock" => value.parse::<u32>().is_ok_and(|n| n <= 240),
        _ => false,
    };
    if !valid {
        return refuse("Réglage invalide.");
    }
    c.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(Value::Null)
}

/// Suppression générique des petits référentiels.
pub fn delete_row(c: &Connection, table: Deletable, id: i64) -> Result<Value> {
    let table = match table {
        Deletable::Category => "categories",
        Deletable::Rule => "rules",
        Deletable::Statement => "statements",
        Deletable::Recurrence => "recurrences",
        Deletable::Reserve => "reserves",
        Deletable::Scenario => "scenarios",
    };
    touched(c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?)?;
    Ok(Value::Null)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deletable {
    Category,
    Rule,
    Statement,
    Recurrence,
    Reserve,
    Scenario,
}

/// Catégorie d'une règle, la plus précise d'abord.
pub struct Rules(Vec<(String, i64)>);

impl Rules {
    pub fn load(c: &Connection) -> Result<Self> {
        let mut q = c.prepare_cached(
            "SELECT pattern, category_id FROM rules ORDER BY length(pattern) DESC, pattern",
        )?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(Self(rows.collect::<rusqlite::Result<_>>()?))
    }
    pub fn find(&self, label_norm: &str) -> Option<i64> {
        self.0
            .iter()
            .find(|(p, _)| label_norm.contains(p.as_str()))
            .map(|r| r.1)
    }
}

pub fn account_name(c: &Connection, id: i64) -> Result<Option<String>> {
    Ok(
        c.query_row("SELECT name FROM accounts WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?,
    )
}
