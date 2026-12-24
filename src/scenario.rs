//! Comparaison d'hypothèses de vie. Tout est saisi ; aucun taux n'est supposé.
use crate::date::Date;
use crate::money::Currency;
use std::fmt;

const NANO: i128 = 1_000_000_000;

/// Une unité de la devise du scénario vaut `nano` / 10⁹ unités de référence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    pub nano: i64,
    pub on: Date,
}

/// Montants positifs, dans la devise du scénario ; mensuels sauf mention.
#[derive(Clone, Copy, Debug)]
pub struct Scenario {
    pub currency: Currency,
    pub salary: i64,
    pub bonus_yearly: i64,
    pub other_income: i64,
    pub housing: i64,
    pub living: i64,
    /// Coût unique d'installation.
    pub setup_cost: i64,
    pub car_monthly: i64,
    /// Épargne automobile visée ; 0 = sans plafond.
    pub car_target: i64,
    pub rate: Option<Rate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Mensuel avant épargne automobile.
    pub monthly_net: i64,
    pub monthly_net_base: i64,
    pub car_saved: i64,
    pub car_saved_base: i64,
    /// Mois où la cible automobile est atteinte.
    pub car_month: Option<u32>,
    /// Cumul disponible à l'horizon, épargne automobile déduite.
    pub available: i64,
    pub available_base: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScenarioError {
    MissingRate,
    Overflow,
}

impl fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MissingRate => "Saisir un taux de change daté pour comparer ce scénario.",
            Self::Overflow => "Résultat hors limites.",
        })
    }
}
impl std::error::Error for ScenarioError {}

/// Taux décimal strictement positif, neuf décimales au plus.
pub fn parse_rate(raw: &str) -> Option<i64> {
    let s = raw.trim().replace(',', ".");
    let (whole, fraction) = s.split_once('.').unwrap_or((&s, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty()
        || whole.len() > 6
        || fraction.len() > 9
        || !digits(whole)
        || !digits(fraction)
    {
        return None;
    }
    let nano: i64 = format!("{whole}{fraction:0<9}").parse().ok()?;
    (nano > 0).then_some(nano)
}

/// Convertit en arrondissant une seule fois, au plus proche.
pub fn convert(minor: i64, from: Currency, to: Currency, nano: i64) -> Option<i64> {
    let up = 10i128.pow(u32::from(to.exponent()));
    let down = NANO * 10i128.pow(u32::from(from.exponent()));
    let n = i128::from(minor) * i128::from(nano) * up;
    let half = if n < 0 { -down / 2 } else { down / 2 };
    i64::try_from((n + half) / down).ok()
}

impl Scenario {
    /// `shock_bp` : variation du taux en points de base (-1000 = -10 %).
    pub fn outcome(
        &self,
        base: Currency,
        months: u32,
        shock_bp: i32,
    ) -> Result<Outcome, ScenarioError> {
        let nano = if self.currency == base {
            None
        } else {
            let rate = self.rate.ok_or(ScenarioError::MissingRate)?;
            let shocked = i128::from(rate.nano) * i128::from(10_000 + shock_bp) / 10_000;
            Some(i64::try_from(shocked).map_err(|_| ScenarioError::Overflow)?)
        };
        self.compute(months, |n| match nano {
            None => Some(n),
            Some(nano) => convert(n, self.currency, base, nano),
        })
        .ok_or(ScenarioError::Overflow)
    }

    fn compute(&self, months: u32, to_base: impl Fn(i64) -> Option<i64>) -> Option<Outcome> {
        let m = i64::from(months);
        let monthly_net = self
            .salary
            .checked_add(self.other_income)?
            .checked_sub(self.housing)?
            .checked_sub(self.living)?;
        let uncapped = self.car_monthly.checked_mul(m)?;
        let car_saved = match self.car_target {
            0 => uncapped,
            target => uncapped.min(target),
        };
        let car_month = (self.car_target > 0 && self.car_monthly > 0)
            .then(|| (self.car_target + self.car_monthly - 1) / self.car_monthly)
            .filter(|n| *n <= m)
            .map(|n| n as u32);
        let available = monthly_net
            .checked_mul(m)?
            .checked_add(self.bonus_yearly.checked_mul(m / 12)?)?
            .checked_sub(self.setup_cost)?
            .checked_sub(car_saved)?;
        Some(Outcome {
            monthly_net,
            monthly_net_base: to_base(monthly_net)?,
            car_saved,
            car_saved_base: to_base(car_saved)?,
            car_month,
            available,
            available_base: to_base(available)?,
        })
    }
}
