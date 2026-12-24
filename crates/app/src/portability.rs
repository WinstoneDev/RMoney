//! Sauvegarde chiffrée, restauration et export CSV ouvert.
use crate::error::Result;
use crate::store::Store;
use crate::support::*;
use crate::vault;
use rmoney::csv::write_text;
use rmoney::money::{to_decimal, DecimalMark};
use rusqlite::Connection;
use std::fs;
use std::path::Path;

pub fn backup(store: &mut Store, path: &Path, passphrase: &str) -> Result<()> {
    vault::check_passphrase(passphrase)?;
    let sealed = vault::seal(&store.snapshot()?, passphrase, store.work_factor())?;
    vault::write_atomic(path, &sealed)
}

pub fn restore(store: &mut Store, path: &Path, passphrase: &str) -> Result<()> {
    // Tout est déchiffré et contrôlé avant de toucher aux données en place.
    let image = vault::unseal(&fs::read(path)?, passphrase)?;
    store.restore(&image)
}

/// CSV UTF-8 avec BOM, séparateur `;`, virgule décimale. Chaque ligne porte sa
/// devise ; aucun total.
pub fn export_csv(c: &Connection) -> Result<String> {
    let mut out = String::from(
        "\u{feff}Date;Date de valeur;Compte;Devise;Libellé;Montant;Catégorie;Type;N° RMoney;Réf. banque\r\n",
    );
    let mut q = c.prepare(&format!(
        "SELECT {TX}, a.name, k.name FROM {TX_FROM} LEFT JOIN categories k ON k.id = t.category_id
         ORDER BY t.booked_on, t.id"
    ))?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        let t = transaction(r)?;
        let kind = match (t.transfer_id, t.refund_of) {
            (Some(_), _) => "virement interne",
            (_, Some(_)) => "remboursement",
            _ => "",
        };
        out.push_str(&t.booked_on.to_string());
        out.push(';');
        if let Some(v) = t.value_on {
            out.push_str(&v.to_string());
        }
        out.push(';');
        let category: Option<String> = r.get(TX_COLUMNS + 1)?;
        write_text(&mut out, &r.get::<_, String>(TX_COLUMNS)?, ';');
        out.push(';');
        out.push_str(t.currency.code());
        out.push(';');
        write_text(&mut out, &t.label, ';');
        out.push(';');
        // Nombre produit par RMoney : le signe moins n'est pas une formule.
        out.push_str(&to_decimal(t.amount_minor, t.currency, DecimalMark::Comma));
        out.push(';');
        write_text(&mut out, category.as_deref().unwrap_or(""), ';');
        out.push(';');
        out.push_str(kind);
        out.push(';');
        out.push_str(&t.id.to_string());
        out.push(';');
        write_text(&mut out, t.external_id.as_deref().unwrap_or(""), ';');
        out.push_str("\r\n");
    }
    Ok(out)
}
