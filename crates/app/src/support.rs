//! Conversions partagées entre SQLite, le domaine et l'interface.
use crate::error::{refuse, Error, Result};
use rmoney::date::{Date, Month};
use rmoney::ledger::{Kind, Transaction};
use rmoney::money::{parse_input, to_decimal, Currency, DecimalMark};
use rmoney::recurrence::Period;
use rusqlite::{Connection, OptionalExtension, Row};

pub fn currency(code: &str) -> Result<Currency> {
    Currency::parse(code).ok_or_else(|| Error::Refused(format!("Devise inconnue : {code}")))
}

pub fn date(s: &str) -> Result<Date> {
    Date::iso(s).ok_or_else(|| Error::Refused("Date invalide.".into()))
}

pub fn date_opt(s: Option<&str>) -> Result<Option<Date>> {
    s.filter(|s| !s.is_empty()).map(date).transpose()
}

pub fn month(s: &str) -> Result<Month> {
    Month::iso(s).ok_or_else(|| Error::Refused("Mois invalide.".into()))
}

/// Montant exact transmis à l'interface sous forme décimale (`-12.50`).
pub fn decimal(minor: i64, currency: Currency) -> String {
    to_decimal(minor, currency, DecimalMark::Dot)
}

/// Montant saisi, positif ou nul ; vide = 0.
pub fn positive(raw: &str, currency: Currency, field: &str) -> Result<i64> {
    if raw.trim().is_empty() {
        return Ok(0);
    }
    match parse_input(raw, currency) {
        Ok(n) if n >= 0 => Ok(n),
        Ok(_) => refuse(format!("{field} : saisir un montant positif.")),
        Err(e) => refuse(format!("{field} : {e}.")),
    }
}

pub fn signed(raw: &str, currency: Currency) -> Result<i64> {
    parse_input(raw, currency).map_err(|e| Error::Refused(format!("Montant : {e}.")))
}

pub fn text(raw: &str, field: &str, max: usize) -> Result<String> {
    let s = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        return refuse(format!("{field} : champ obligatoire."));
    }
    if s.chars().count() > max {
        return refuse(format!("{field} : {max} caractères au plus."));
    }
    Ok(s)
}

/// Nature d'une catégorie `k`, y compris le cas hors budget.
pub const KIND: &str = "iif(k.internal, 'transfer', k.kind)";

pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Income => "income",
        Kind::Expense => "expense",
        Kind::Transfer => "transfer",
    }
}
pub fn kind(s: &str) -> Result<Kind> {
    match s {
        "income" => Ok(Kind::Income),
        "expense" => Ok(Kind::Expense),
        "transfer" => Ok(Kind::Transfer),
        _ => refuse("Nature de catégorie inconnue."),
    }
}

pub fn period_name(p: Period) -> &'static str {
    match p {
        Period::Weekly => "weekly",
        Period::Monthly => "monthly",
        Period::Quarterly => "quarterly",
        Period::Yearly => "yearly",
    }
}
pub fn period(s: &str) -> Result<Period> {
    Period::ALL
        .into_iter()
        .find(|p| period_name(*p) == s)
        .ok_or_else(|| Error::Refused("Périodicité inconnue.".into()))
}

/// Une valeur persistée illisible signale une base altérée.
fn stored<T>(row: &Row, i: usize, parse: impl Fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    let s = row.get_ref(i)?.as_str()?;
    parse(s).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            i,
            rusqlite::types::Type::Text,
            format!("valeur « {s} » illisible").into(),
        )
    })
}
pub fn row_date(row: &Row, i: usize) -> rusqlite::Result<Date> {
    stored(row, i, Date::iso)
}
pub fn row_date_opt(row: &Row, i: usize) -> rusqlite::Result<Option<Date>> {
    match row.get_ref(i)? {
        rusqlite::types::ValueRef::Null => Ok(None),
        _ => row_date(row, i).map(Some),
    }
}
pub fn row_currency(row: &Row, i: usize) -> rusqlite::Result<Currency> {
    stored(row, i, Currency::parse)
}

/// Colonnes attendues par [`transaction`], à placer en tête du SELECT.
pub const TX: &str = "t.id, t.account_id, t.booked_on, t.value_on, t.amount_minor, a.currency, \
    t.label, t.external_id, t.transfer_id, t.refund_of, t.category_id";
pub const TX_COLUMNS: usize = 11;
pub const TX_FROM: &str = "transactions t JOIN accounts a ON a.id = t.account_id";

pub fn transaction(r: &Row) -> rusqlite::Result<Transaction> {
    Ok(Transaction {
        id: r.get(0)?,
        account_id: r.get(1)?,
        booked_on: row_date(r, 2)?,
        value_on: row_date_opt(r, 3)?,
        amount_minor: r.get(4)?,
        currency: row_currency(r, 5)?,
        label: r.get(6)?,
        external_id: r.get(7)?,
        transfer_id: r.get(8)?,
        refund_of: r.get(9)?,
        category_id: r.get(10)?,
    })
}

pub fn find_transaction(c: &Connection, id: i64) -> Result<Transaction> {
    c.prepare_cached(&format!("SELECT {TX} FROM {TX_FROM} WHERE t.id = ?1"))?
        .query_row([id], transaction)
        .optional()?
        .ok_or_else(|| Error::Refused("Opération introuvable.".into()))
}

pub fn account_currency(c: &Connection, id: i64) -> Result<Currency> {
    c.prepare_cached("SELECT currency FROM accounts WHERE id = ?1")?
        .query_row([id], |r| row_currency(r, 0))
        .optional()?
        .ok_or_else(|| Error::Refused("Choisir un compte.".into()))
}

pub fn setting(c: &Connection, key: &str, default: &str) -> Result<String> {
    Ok(
        c.prepare_cached("SELECT value FROM settings WHERE key = ?1")?
            .query_row([key], |r| r.get(0))
            .optional()?
            .unwrap_or_else(|| default.into()),
    )
}

/// Date retenue pour le budget : comptable ou de valeur, selon le réglage.
pub fn budget_date(c: &Connection) -> Result<&'static str> {
    Ok(match setting(c, "basis", "booked")?.as_str() {
        "value" => "COALESCE(t.value_on, t.booked_on)",
        _ => "t.booked_on",
    })
}

/// Refuse avec un message clair une mise à jour qui n'a touché aucune ligne.
pub fn touched(n: usize) -> Result<()> {
    if n == 0 {
        return refuse("Élément introuvable, il a peut-être été supprimé.");
    }
    Ok(())
}

pub fn unique<T>(r: rusqlite::Result<T>, message: &str) -> Result<T> {
    r.map_err(|e| match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::ConstraintViolation) => Error::Refused(message.into()),
        _ => e.into(),
    })
}
