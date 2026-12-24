//! Cycle de vie des données : fichier SQLite clair ou coffre chiffré.
//!
//! Sans phrase secrète, `rmoney.db` est une base SQLite ordinaire. Avec une
//! phrase, la base vit en mémoire et chaque écriture validée remplace
//! atomiquement `rmoney.age` ; `cle.age` contient la clé scellée.
use crate::error::{refuse, Error, Result};
use crate::schema;
use crate::vault::{self, Key};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::fs::{self, File};
use std::path::PathBuf;

pub enum State {
    Demo(Connection),
    Plain(Connection),
    Locked,
    Vault(Connection, Key),
}

pub struct Store {
    dir: PathBuf,
    state: State,
    work_factor: u8,
    /// Verrou d'instance, libéré à la fermeture.
    _guard: Option<File>,
}

impl Store {
    pub fn demo() -> Result<Self> {
        let mut c = Connection::open_in_memory()?;
        schema::prepare(&mut c)?;
        Ok(Self {
            dir: PathBuf::new(),
            state: State::Demo(c),
            work_factor: vault::WORK_FACTOR,
            _guard: None,
        })
    }

    pub fn open(dir: PathBuf, work_factor: u8) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        let guard = File::create(dir.join("rmoney.verrou"))?;
        if guard.try_lock().is_err() {
            return refuse("RMoney est déjà ouvert avec ces données.");
        }
        let mut store = Self {
            dir,
            state: State::Locked,
            work_factor,
            _guard: Some(guard),
        };
        if !store.vault_path().exists() {
            store.state = State::Plain(store.open_plain()?);
        } else if !store.key_path().exists() {
            return refuse("La clé du coffre (cle.age) est absente du dossier de données.");
        }
        Ok(store)
    }

    fn plain_path(&self) -> PathBuf {
        self.dir.join("rmoney.db")
    }
    fn vault_path(&self) -> PathBuf {
        self.dir.join("rmoney.age")
    }
    fn key_path(&self) -> PathBuf {
        self.dir.join("cle.age")
    }
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }
    pub fn work_factor(&self) -> u8 {
        self.work_factor
    }
    pub fn mode(&self) -> &'static str {
        match self.state {
            State::Demo(_) => "demo",
            State::Plain(_) => "plain",
            State::Locked => "locked",
            State::Vault(..) => "vault",
        }
    }

    fn open_plain(&self) -> Result<Connection> {
        let path = self.plain_path();
        let mut c = Connection::open(&path)?;
        let version = schema::version(&c)?;
        if (1..schema::VERSION).contains(&version) {
            // Répétition sur une copie, puis sauvegarde avant de migrer.
            schema::load(&schema::image(&mut c)?)?;
            fs::copy(
                &path,
                self.dir
                    .join(format!("rmoney-avant-v{}.db", schema::VERSION)),
            )?;
        }
        schema::prepare(&mut c)?;
        Ok(c)
    }

    pub fn read(&self) -> Result<&Connection> {
        match &self.state {
            State::Demo(c) | State::Plain(c) | State::Vault(c, _) => Ok(c),
            State::Locked => Err(Error::Locked),
        }
    }

    /// Exécute `f` dans une transaction ; tout ou rien, y compris sur disque.
    pub fn write<T>(&mut self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let c = match &mut self.state {
            State::Demo(c) | State::Plain(c) | State::Vault(c, _) => c,
            State::Locked => return Err(Error::Locked),
        };
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = f(&tx)?;
        tx.commit()?;
        if let Err(e) = self.persist() {
            // La mémoire est en avance sur le disque : revenir au disque.
            self.reload();
            return Err(e);
        }
        Ok(value)
    }

    fn persist(&mut self) -> Result<()> {
        let path = self.vault_path();
        if let State::Vault(c, key) = &mut self.state {
            let data = c.serialize(rusqlite::MAIN_DB)?;
            vault::write_atomic(&path, &key.encrypt(&data)?)?;
        }
        Ok(())
    }

    fn reload(&mut self) {
        let path = self.vault_path();
        if let State::Vault(_, key) = &self.state {
            let fresh = fs::read(path)
                .map_err(Error::from)
                .and_then(|b| key.decrypt(&b))
                .and_then(|b| schema::load(&b));
            match (fresh, std::mem::replace(&mut self.state, State::Locked)) {
                (Ok(c), State::Vault(_, key)) => self.state = State::Vault(c, key),
                _ => self.state = State::Locked,
            }
        }
    }

    pub fn unlock(&mut self, passphrase: &str) -> Result<()> {
        if !matches!(self.state, State::Locked) {
            return Ok(());
        }
        let key = Key::unwrap(&fs::read(self.key_path())?, passphrase)?;
        let sealed = fs::read(self.vault_path())?;
        let image = key.decrypt(&sealed)?;
        let c = schema::load(&image)?;
        // L'image déchiffrée est saine : la migrer sur disque est sans risque.
        let before = i64::from(u32::from_be_bytes(
            image[60..64].try_into().unwrap_or_default(),
        ));
        self.state = State::Vault(c, key);
        if before < schema::VERSION as i64 {
            let copy = format!("rmoney-avant-v{}.age", schema::VERSION);
            let saved = fs::write(self.dir.join(copy), &sealed)
                .map_err(Error::from)
                .and_then(|()| self.persist());
            if let Err(e) = saved {
                self.state = State::Locked;
                return Err(e);
            }
        }
        // Reste d'une activation interrompue : le coffre fait foi.
        self.remove_plain()
    }

    pub fn lock(&mut self) -> Result<()> {
        match self.state {
            State::Vault(..) | State::Locked => {
                self.state = State::Locked;
                Ok(())
            }
            _ => refuse("Définir d’abord une phrase secrète."),
        }
    }

    /// Supprime la base en clair et ses copies de sécurité en clair.
    fn remove_plain(&self) -> Result<()> {
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "rmoney.db" || (name.starts_with("rmoney-avant-") && name.ends_with(".db")) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }

    /// Passe du fichier clair au coffre, vérifie la relecture, puis supprime
    /// le fichier clair.
    pub fn enable_vault(&mut self, passphrase: &str) -> Result<()> {
        vault::check_passphrase(passphrase)?;
        let State::Plain(c) = &mut self.state else {
            return refuse("Le verrouillage est déjà actif ou indisponible.");
        };
        let image = schema::image(c)?;
        let key = Key::generate();
        let wrapped = key.wrap(passphrase, self.work_factor)?;
        vault::write_atomic(&self.key_path(), &wrapped)?;
        vault::write_atomic(&self.vault_path(), &key.encrypt(&image)?)?;
        let check = Key::unwrap(&fs::read(self.key_path())?, passphrase)
            .and_then(|k| k.decrypt(&fs::read(self.vault_path())?))
            .and_then(|b| schema::load(&b));
        match check {
            Ok(c) => self.state = State::Vault(c, key),
            Err(e) => {
                fs::remove_file(self.vault_path())?;
                return Err(e);
            }
        }
        self.remove_plain()
    }

    pub fn change_passphrase(&mut self, current: &str, next: &str) -> Result<()> {
        vault::check_passphrase(next)?;
        let State::Vault(_, key) = &self.state else {
            return refuse("Le verrouillage n’est pas actif.");
        };
        Key::unwrap(&fs::read(self.key_path())?, current)?;
        vault::write_atomic(&self.key_path(), &key.wrap(next, self.work_factor)?)
    }

    pub fn disable_vault(&mut self, passphrase: &str) -> Result<()> {
        let State::Vault(c, _) = &mut self.state else {
            return refuse("Le verrouillage n’est pas actif.");
        };
        let image = schema::image(c)?;
        Key::unwrap(&fs::read(self.key_path())?, passphrase)?;
        vault::write_atomic(&self.plain_path(), &image)?;
        // Tant que rmoney.age existe, il fait foi : le retirer en dernier.
        fs::remove_file(self.vault_path())?;
        self.state = State::Locked;
        self.state = State::Plain(self.open_plain()?);
        let _ = fs::remove_file(self.key_path());
        Ok(())
    }

    /// Image SQLite complète, pour une sauvegarde.
    pub fn snapshot(&mut self) -> Result<Vec<u8>> {
        match &mut self.state {
            State::Demo(c) | State::Plain(c) | State::Vault(c, _) => schema::image(c),
            State::Locked => Err(Error::Locked),
        }
    }

    /// Remplace toutes les données par `image`, déjà déchiffrée. L'état
    /// précédent est conservé à côté.
    pub fn restore(&mut self, image: &[u8]) -> Result<()> {
        let mut c = schema::load(image)?;
        match &mut self.state {
            State::Locked => return Err(Error::Locked),
            State::Demo(old) => *old = c,
            State::Vault(old, _) => {
                fs::copy(
                    self.dir.join("rmoney.age"),
                    self.dir.join("rmoney-avant-restauration.age"),
                )?;
                *old = c;
                if let Err(e) = self.persist() {
                    self.reload();
                    return Err(e);
                }
            }
            State::Plain(old) => {
                let previous = schema::image(old)?;
                vault::write_atomic(&self.dir.join("rmoney-avant-restauration.db"), &previous)?;
                let migrated = schema::image(&mut c)?;
                // Fermer la base avant de la remplacer (exigé par Windows).
                self.state = State::Locked;
                let swapped = vault::write_atomic(&self.plain_path(), &migrated);
                self.state = State::Plain(self.open_plain()?);
                swapped?;
            }
        }
        Ok(())
    }
}
