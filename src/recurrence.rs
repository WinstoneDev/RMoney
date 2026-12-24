//! Détection de récurrences, toujours proposées à confirmation, et échéancier.
use crate::date::Date;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Weekly,
    Monthly,
    Quarterly,
    Yearly,
}

impl Period {
    pub const ALL: [Self; 4] = [Self::Weekly, Self::Monthly, Self::Quarterly, Self::Yearly];

    /// Écart admis en jours entre deux échéances, et occurrences requises.
    fn window(self) -> (i32, i32, usize) {
        match self {
            Self::Weekly => (6, 8, 4),
            Self::Monthly => (26, 35, 3),
            Self::Quarterly => (84, 98, 3),
            Self::Yearly => (355, 375, 2),
        }
    }
    /// Écart maximal entre date prévue et date constatée.
    fn tolerance(self) -> i32 {
        match self {
            Self::Weekly => 3,
            _ => 10,
        }
    }
    /// Calcul depuis l'ancre : le 31 ne dérive pas vers le 28.
    fn nth(self, anchor: Date, n: i32) -> Date {
        match self {
            Self::Weekly => anchor.add_days(7 * n),
            Self::Monthly => anchor.add_months(n),
            Self::Quarterly => anchor.add_months(3 * n),
            Self::Yearly => anchor.add_months(12 * n),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Seen {
    pub account_id: i64,
    pub merchant: String,
    pub on: Date,
    pub amount_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub account_id: i64,
    pub merchant: String,
    pub period: Period,
    /// Dernier montant constaté.
    pub amount_minor: i64,
    pub count: usize,
    pub last_on: Date,
}

/// Plus longue fin de série régulière, aux montants proches (30 %).
fn series(ops: &[&Seen], today: Date) -> Option<(Period, usize)> {
    let last = ops.last()?;
    Period::ALL.into_iter().find_map(|period| {
        let (low, high, needed) = period.window();
        let (mut min, mut max) = (last.amount_minor.abs(), last.amount_minor.abs());
        let mut count = 1;
        for pair in ops.windows(2).rev() {
            let gap = pair[1].on.days() - pair[0].on.days();
            let amount = pair[0].amount_minor.abs();
            (min, max) = (min.min(amount), max.max(amount));
            if !(low..=high).contains(&gap) || (max - min) * 10 > max * 3 {
                break;
            }
            count += 1;
        }
        let alive = today.days() - last.on.days() <= high + period.tolerance();
        (count >= needed && alive).then_some((period, count))
    })
}

pub fn detect(ops: &[Seen], today: Date) -> Vec<Candidate> {
    let mut groups: BTreeMap<(i64, &str, bool), Vec<&Seen>> = BTreeMap::new();
    for op in ops.iter().filter(|o| o.amount_minor != 0 && o.on <= today) {
        groups
            .entry((op.account_id, &op.merchant, op.amount_minor > 0))
            .or_default()
            .push(op);
    }
    let mut out = Vec::new();
    for mut group in groups.into_values() {
        group.sort_by_key(|o| o.on);
        let mut push = |ops: &[&Seen]| {
            let found = series(ops, today);
            if let (Some((period, count)), Some(last)) = (found, ops.last()) {
                out.push(Candidate {
                    account_id: last.account_id,
                    merchant: last.merchant.clone(),
                    period,
                    amount_minor: last.amount_minor,
                    count,
                    last_on: last.on,
                });
            }
            found.is_some()
        };
        if push(&group) {
            continue;
        }
        // Plusieurs abonnements chez le même marchand : séparer par montant.
        let mut by_amount: BTreeMap<i64, Vec<&Seen>> = BTreeMap::new();
        for op in group {
            by_amount.entry(op.amount_minor).or_default().push(op);
        }
        if by_amount.len() > 1 {
            by_amount.values().for_each(|ops| {
                push(ops);
            });
        }
    }
    out
}

/// Récurrence confirmée par l'utilisateur.
#[derive(Clone, Copy, Debug)]
pub struct Recurrence {
    pub period: Period,
    pub amount_minor: i64,
    pub anchor: Date,
    /// Résiliation : aucune échéance à partir de cette date.
    pub ended_on: Option<Date>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expected {
    pub on: Date,
    /// Attendue avant aujourd'hui et pas encore constatée.
    pub late: bool,
}

impl Recurrence {
    /// Échéances restantes jusqu'à `until`, sans recompter celles déjà
    /// constatées (`realized`).
    pub fn upcoming(&self, realized: &[Date], today: Date, until: Date) -> Vec<Expected> {
        let tolerance = self.period.tolerance();
        let oldest = today.add_days(-tolerance);
        (0..)
            .map(|n| self.period.nth(self.anchor, n))
            .take_while(|on| *on <= until && self.ended_on.is_none_or(|end| *on < end))
            .filter(|on| *on >= oldest)
            .filter(|on| {
                !realized
                    .iter()
                    .any(|r| (r.days() - on.days()).abs() <= tolerance)
            })
            .map(|on| Expected {
                on,
                late: on < today,
            })
            .collect()
    }
}
