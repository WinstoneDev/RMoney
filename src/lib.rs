//! Noyau métier de RMoney : déterministe, sans dépendance, sans accès au
//! disque, au réseau ni à l'horloge. La date du jour est toujours un argument.
#![forbid(unsafe_code)]

pub mod budget;
pub mod csv;
pub mod date;
pub mod import;
pub mod ledger;
pub mod money;
pub mod recurrence;
pub mod reserve;
pub mod scenario;
pub mod text;
pub mod transfer;
pub mod treasury;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn totals(items: &[i64]) -> Result<(i64, i64, i64), String> {
    let (mut income, mut cost) = (0i64, 0i64);
    for &n in items {
        if n >= 0 {
            income = income.checked_add(n).ok_or("Dépassement")?
        } else {
            cost = cost.checked_sub(n).ok_or("Dépassement")?
        }
    }
    Ok((income, cost, income - cost))
}
pub fn run(a: &[String]) -> Result<String, String> {
    if a.is_empty() {
        return Err("Arguments manquants".into());
    }
    let values = a
        .iter()
        .map(|n| n.parse::<i64>().map_err(err))
        .collect::<Result<Vec<_>, _>>()?;
    let (i, d, s) = totals(&values)?;
    Ok(format!(
        "Centimes EUR | Entrées {i} | Sorties {d} | Solde {s}"
    ))
}
