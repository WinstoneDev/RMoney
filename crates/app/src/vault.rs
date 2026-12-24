//! Chiffrement au format age (<https://age-encryption.org/v1>) et écritures
//! atomiques. Aucune cryptographie maison ; les fichiers restent lisibles avec
//! l'outil `age`.
use crate::error::{refuse, Error, Result};
use age::secrecy::{ExposeSecret, SecretString};
use age::{pq, scrypt, DecryptError};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

/// N = 2^17 : environ 128 Mio et une fraction de seconde par essai.
pub const WORK_FACTOR: u8 = 17;
/// Borne le coût d'un fichier malveillant.
const MAX_WORK_FACTOR: u8 = 20;
pub const MIN_PASSPHRASE: usize = 10;

pub fn check_passphrase(p: &str) -> Result<()> {
    if p.chars().count() < MIN_PASSPHRASE {
        return refuse(format!(
            "Choisir une phrase secrète d’au moins {MIN_PASSPHRASE} caractères."
        ));
    }
    Ok(())
}

fn encrypt(recipient: &impl age::Recipient, plain: &[u8]) -> Result<Vec<u8>> {
    age::encrypt(recipient, plain).map_err(|e| Error::Io(std::io::Error::other(e.to_string())))
}

fn decrypt(identity: &impl age::Identity, sealed: &[u8]) -> Result<Vec<u8>> {
    age::decrypt(identity, sealed).map_err(|e| match e {
        DecryptError::ExcessiveWork { .. } => {
            Error::Refused("Fichier refusé : coût de déchiffrement anormal.".into())
        }
        DecryptError::UnknownFormat | DecryptError::InvalidHeader => {
            Error::Refused("Ce fichier n’est pas une sauvegarde RMoney lisible.".into())
        }
        _ => Error::BadPassphrase,
    })
}

pub fn seal(plain: &[u8], passphrase: &str, work_factor: u8) -> Result<Vec<u8>> {
    let mut recipient = scrypt::Recipient::new(SecretString::from(passphrase));
    recipient.set_work_factor(work_factor);
    encrypt(&recipient, plain)
}

pub fn unseal(sealed: &[u8], passphrase: &str) -> Result<Vec<u8>> {
    let mut identity = scrypt::Identity::new(SecretString::from(passphrase));
    identity.set_max_work_factor(MAX_WORK_FACTOR);
    decrypt(&identity, sealed)
}

/// Clé aléatoire du coffre, elle-même scellée par la phrase secrète. Changer
/// la phrase ne réécrit donc pas les données, et chaque enregistrement évite
/// le coût de scrypt.
pub struct Key(pq::Identity);

impl Key {
    pub fn generate() -> Self {
        Self(pq::Identity::generate())
    }
    pub fn wrap(&self, passphrase: &str, work_factor: u8) -> Result<Vec<u8>> {
        seal(
            self.0.to_string().expose_secret().as_bytes(),
            passphrase,
            work_factor,
        )
    }
    pub fn unwrap(sealed: &[u8], passphrase: &str) -> Result<Self> {
        let text = String::from_utf8(unseal(sealed, passphrase)?)
            .map_err(|_| Error::Refused("Clé du coffre illisible.".into()))?;
        text.parse()
            .map(Self)
            .map_err(|_| Error::Refused("Clé du coffre illisible.".into()))
    }
    pub fn encrypt(&self, plain: &[u8]) -> Result<Vec<u8>> {
        encrypt(&self.0.to_public(), plain)
    }
    pub fn decrypt(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        decrypt(&self.0, sealed)
    }
}

/// Remplace `path` d'un seul geste : une interruption laisse l'ancien fichier
/// entier, jamais un fichier tronqué.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".partiel");
    let temp = path.with_file_name(name);
    let written = (|| {
        let mut file = File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        #[cfg(unix)]
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            File::open(parent)?.sync_all()?;
        }
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}
