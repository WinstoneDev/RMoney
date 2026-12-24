//! Calendrier de trésorerie : solde projeté après chaque journée mouvementée.
use crate::date::Date;

#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub on: Date,
    pub amount_minor: i64,
}

#[derive(Clone, Debug)]
pub struct Projection {
    /// Solde de fin de journée ; le premier point est la situation de départ.
    pub points: Vec<(Date, i64)>,
    pub lowest: (Date, i64),
}

/// `None` si un solde dépasse la capacité.
pub fn project(start: Date, balance: i64, events: &[Event]) -> Option<Projection> {
    let mut sorted = events.to_vec();
    sorted.sort_by_key(|e| e.on);
    let mut points = vec![(start, balance)];
    for e in sorted {
        let (day, balance) = *points.last()?;
        let next = balance.checked_add(e.amount_minor)?;
        // Un retard est attendu aujourd'hui.
        let on = e.on.max(start);
        if on == day {
            points.last_mut()?.1 = next;
        } else {
            points.push((on, next));
        }
    }
    let lowest = *points.iter().min_by_key(|p| p.1)?;
    Some(Projection { points, lowest })
}
