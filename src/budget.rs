//! Budget mensuel d'une devise et signalement des mois incomplets.
use crate::date::{Date, Month};
use crate::ledger::{Kind, Transaction};
use crate::money::Currency;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetError {
    Currency,
    Overflow,
}

impl fmt::Display for BudgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Currency => "Deux devises différentes ne s’additionnent pas.",
            Self::Overflow => "Total hors limites.",
        })
    }
}
impl std::error::Error for BudgetError {}

#[derive(Clone, Debug)]
pub struct Budget {
    pub currency: Currency,
    pub income: i64,
    /// Dépenses nettes des remboursements, positives.
    pub expense: i64,
    /// Total signé par catégorie.
    pub by_category: BTreeMap<Option<i64>, i64>,
}

impl Budget {
    pub fn new(currency: Currency) -> Self {
        Self {
            currency,
            income: 0,
            expense: 0,
            by_category: BTreeMap::new(),
        }
    }

    pub fn add(&mut self, t: &Transaction, category: Option<Kind>) -> Result<(), BudgetError> {
        if t.currency != self.currency {
            return Err(BudgetError::Currency);
        }
        let n = t.amount_minor;
        match t.kind(category) {
            None | Some(Kind::Transfer) => return Ok(()),
            Some(Kind::Income) => {
                self.income = self.income.checked_add(n).ok_or(BudgetError::Overflow)?;
            }
            Some(Kind::Expense) => {
                self.expense = self.expense.checked_sub(n).ok_or(BudgetError::Overflow)?;
            }
        }
        let slot = self.by_category.entry(t.category_id).or_default();
        *slot = slot.checked_add(n).ok_or(BudgetError::Overflow)?;
        Ok(())
    }

    pub fn net(&self) -> i64 {
        self.income.saturating_sub(self.expense)
    }
}

/// Période connue d'un compte : ouverture et dernière donnée (opération ou
/// solde bancaire relevé).
#[derive(Clone, Debug)]
pub struct Coverage {
    pub account: String,
    pub since: Date,
    pub until: Option<Date>,
}

/// Raison pour laquelle un mois ne peut pas être considéré complet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gap {
    NoData,
    Future,
    Ongoing(Date),
    StartsLate(String, Date),
    EndsEarly(String, Option<Date>),
}

fn french(d: Date) -> String {
    let iso = d.to_string();
    format!("{}/{}/{}", &iso[8..], &iso[5..7], &iso[..4])
}

impl fmt::Display for Gap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoData => f.write_str("aucun compte suivi sur ce mois"),
            Self::Future => f.write_str("mois à venir"),
            Self::Ongoing(d) => write!(f, "mois en cours, arrêté au {}", french(*d)),
            Self::StartsLate(a, d) => write!(f, "{a} : suivi à partir du {}", french(*d)),
            Self::EndsEarly(a, Some(d)) => {
                write!(f, "{a} : aucune donnée après le {}", french(*d))
            }
            Self::EndsEarly(a, None) => write!(f, "{a} : aucune donnée"),
        }
    }
}

/// Marge pour un week-end ou un jour férié en fin de mois.
const SLACK_DAYS: i32 = 3;

pub fn gaps(month: Month, today: Date, accounts: &[Coverage]) -> Vec<Gap> {
    if month > today.month() {
        return vec![Gap::Future];
    }
    let mut out = Vec::new();
    let tracked = || accounts.iter().filter(|a| a.since <= month.last());
    if tracked().next().is_none() {
        out.push(Gap::NoData);
    }
    let ongoing = month == today.month();
    if ongoing {
        out.push(Gap::Ongoing(today));
    }
    for a in tracked() {
        if a.since > month.first() {
            out.push(Gap::StartsLate(a.account.clone(), a.since));
        }
        if !ongoing
            && a.until
                .is_none_or(|u| u.add_days(SLACK_DAYS) < month.last())
        {
            out.push(Gap::EndsEarly(a.account.clone(), a.until));
        }
    }
    out
}
