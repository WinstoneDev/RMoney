//! Migrations numérotées et contrôle d'une base avant usage.
use crate::error::{refuse, Error, Result};
use rusqlite::{Connection, MAIN_DB};

/// « RMny » : distingue un fichier RMoney d'une autre base SQLite.
const APPLICATION_ID: i32 = 0x524d_6e79;
const MIGRATIONS: &[&str] = &[
    include_str!("sql/001_import.sql"),
    include_str!("sql/002_planning.sql"),
    include_str!("sql/003_transfers.sql"),
];
pub const VERSION: usize = MIGRATIONS.len();

pub fn version(c: &Connection) -> Result<usize> {
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(usize::try_from(v).unwrap_or(usize::MAX))
}

/// Prépare la connexion puis applique les migrations dans une transaction.
pub fn prepare(c: &mut Connection) -> Result<()> {
    migrate(c, VERSION)
}

fn migrate(c: &mut Connection, target: usize) -> Result<()> {
    c.execute_batch("PRAGMA foreign_keys = ON; PRAGMA trusted_schema = OFF;")?;
    let current = check_identity(c)?;
    if current < target {
        let tx = c.transaction()?;
        for sql in &MIGRATIONS[current..target] {
            tx.execute_batch(sql)?;
        }
        tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        tx.pragma_update(None, "user_version", target as i64)?;
        tx.commit()?;
    }
    Ok(())
}

fn check_identity(c: &Connection) -> Result<usize> {
    let current = version(c)?;
    if current > VERSION {
        return refuse("Ces données viennent d’une version plus récente de RMoney.");
    }
    let id: i32 = c.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    let tables: i64 = c.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
    if (tables > 0 || current > 0) && id != APPLICATION_ID {
        return refuse("Ce fichier n’est pas une base RMoney.");
    }
    Ok(current)
}

/// Charge une image en mémoire, la migre et vérifie son intégrité. L'original
/// n'est jamais modifié : c'est aussi la répétition générale d'une migration.
pub fn load(image: &[u8]) -> Result<Connection> {
    let mut c = Connection::open_in_memory()?;
    c.deserialize_read_exact(MAIN_DB, image, image.len(), false)?;
    let broken = |_| Error::Refused("Base illisible ou endommagée.".into());
    let check: String = c
        .query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))
        .map_err(broken)?;
    if check != "ok" || version(&c)? == 0 {
        return refuse("Base illisible ou endommagée.");
    }
    prepare(&mut c)?;
    let orphans: i64 = c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
        r.get(0)
    })?;
    if orphans > 0 {
        return refuse("Base incohérente : liens manquants.");
    }
    Ok(c)
}

pub fn image(c: &mut Connection) -> Result<Vec<u8>> {
    Ok(c.serialize(MAIN_DB)?.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_conserve_les_operations_de_la_version_1() {
        let mut old = Connection::open_in_memory().unwrap();
        migrate(&mut old, 1).unwrap();
        old.execute_batch(
            "INSERT INTO accounts VALUES (1, 'Courant', 'EUR', 100, '2026-01-01');
             INSERT INTO transactions VALUES
               (7, 1, '2026-01-02', NULL, -250, 'Café', 'CAFE', NULL, 'k', NULL);",
        )
        .unwrap();
        let before = image(&mut old).unwrap();
        let new = load(&before).unwrap();
        assert_eq!(version(&new).unwrap(), VERSION);
        let row: (i64, Option<i64>) = new
            .query_row(
                "SELECT amount_minor, category_id FROM transactions WHERE id = 7",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(row, (-250, None));
        assert_eq!(version(&old).unwrap(), 1, "l'original reste intact");
    }

    #[test]
    fn bases_etrangeres_futures_ou_abimees_refusees() {
        let mut other = Connection::open_in_memory().unwrap();
        other
            .execute_batch("CREATE TABLE t (x); PRAGMA user_version = 1;")
            .unwrap();
        assert!(load(&image(&mut other).unwrap()).is_err());

        let mut future = Connection::open_in_memory().unwrap();
        prepare(&mut future).unwrap();
        future.pragma_update(None, "user_version", 99).unwrap();
        assert!(load(&image(&mut future).unwrap()).is_err());

        assert!(load(b"pas une base").is_err());
        assert!(load(b"").is_err());
    }
}
