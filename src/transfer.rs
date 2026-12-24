//! Reconnaissance des deux écritures d'un virement entre comptes suivis.
use crate::date::Date;
use crate::money::Currency;
use std::collections::{BTreeMap, HashSet};

/// Écart accepté entre les deux dates d'opération.
const MAX_DAYS: i32 = 3;
const TRANSFER: &[&str] = &["VIR", "VIRT", "VIREMENT", "TRANSFERT", "TRANSFER"];
/// Mots trop courants pour rapprocher deux libellés.
const COMMON: &[&str] = &[
    "INST", "SEPA", "DEPUIS", "VERS", "POUR", "COMPTE", "RECU", "EMIS", "FAVEUR", "INTERNE", "REF",
    "MME", "MLLE",
];

/// Rangs des sorties et des entrées d'un même montant.
type Sides = (Vec<usize>, Vec<usize>);

/// Écriture encore libre, avec son libellé normalisé.
#[derive(Clone, Debug)]
pub struct Leg {
    pub id: i64,
    pub account_id: i64,
    pub booked_on: Date,
    pub amount_minor: i64,
    pub currency: Currency,
    pub label: String,
}

fn words(label: &str) -> HashSet<&str> {
    label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

fn telling(w: &str) -> bool {
    w.len() >= 3
        && !TRANSFER.contains(&w)
        && !COMMON.contains(&w)
        && !w.bytes().any(|b| b.is_ascii_digit())
}

/// Paires (sortie, entrée) : même devise, montants opposés, comptes
/// différents, dates proches, deux libellés de virement partageant un mot
/// parlant. La date puis la ressemblance des libellés départagent. Si deux
/// comptes conviennent aussi bien, rien n'est relié.
pub fn pairs(legs: &[Leg]) -> Vec<(i64, i64)> {
    let mut groups: BTreeMap<(&str, i64), Sides> = BTreeMap::new();
    let bags: Vec<_> = legs.iter().map(|l| words(&l.label)).collect();
    for (i, leg) in legs.iter().enumerate() {
        if leg.amount_minor == 0 || !TRANSFER.iter().any(|w| bags[i].contains(w)) {
            continue;
        }
        let group = groups
            .entry((leg.currency.code(), leg.amount_minor.saturating_abs()))
            .or_default();
        if leg.amount_minor < 0 {
            group.0.push(i);
        } else {
            group.1.push(i);
        }
    }
    let mut out = Vec::new();
    for (sent, received) in groups.values() {
        let mut found = Vec::new();
        for &s in sent {
            for &r in received {
                let days = (legs[s].booked_on.days() - legs[r].booked_on.days()).abs();
                if days > MAX_DAYS
                    || legs[s].account_id == legs[r].account_id
                    || !bags[s].intersection(&bags[r]).any(|w| telling(w))
                {
                    continue;
                }
                let distance = bags[s].symmetric_difference(&bags[r]).count();
                found.push(((days, distance), legs[s].id, legs[r].id, s, r));
            }
        }
        found.sort_unstable();
        let mut used = HashSet::new();
        for &(rank, a, b, s, r) in &found {
            if used.contains(&s) || used.contains(&r) {
                continue;
            }
            let ambiguous = found.iter().any(|&(other, _, _, x, y)| {
                other == rank
                    && ((x == s && !used.contains(&y) && legs[y].account_id != legs[r].account_id)
                        || (y == r
                            && !used.contains(&x)
                            && legs[x].account_id != legs[s].account_id))
            });
            if ambiguous {
                continue;
            }
            used.extend([s, r]);
            out.push((a, b));
        }
    }
    out
}
