//! Réserves et dépenses annuelles provisionnées.
use crate::date::Date;

#[derive(Clone, Copy, Debug)]
pub struct Reserve {
    pub target_minor: i64,
    pub saved_minor: i64,
    pub due_on: Option<Date>,
    pub yearly: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub due_on: Option<Date>,
    /// Effort mensuel pour atteindre la cible à l'échéance, arrondi au-dessus.
    pub monthly_minor: i64,
    pub overdue: bool,
}

impl Reserve {
    pub fn plan(&self, today: Date) -> Plan {
        let due_on = self.due_on.map(|due| {
            let mut next = due;
            let mut years = 0;
            while self.yearly && next < today {
                years += 1;
                next = due.add_months(12 * years);
            }
            next
        });
        let missing = (self.target_minor - self.saved_minor).max(0);
        let monthly_minor = due_on.map_or(0, |due| {
            let months = i64::from(today.month().until(due.month()).max(1));
            (missing + months - 1) / months
        });
        Plan {
            due_on,
            monthly_minor,
            overdue: due_on.is_some_and(|d| d < today),
        }
    }
}
