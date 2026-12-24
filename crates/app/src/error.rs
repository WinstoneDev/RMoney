use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// Refus métier, message destiné à l'utilisateur.
    Refused(String),
    Locked,
    BadPassphrase,
    Database(rusqlite::Error),
    Io(std::io::Error),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Refused(_) => "refused",
            Self::Locked => "locked",
            Self::BadPassphrase => "passphrase",
            Self::Database(_) => "database",
            Self::Io(_) => "io",
        }
    }
}

pub fn refuse<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Refused(message.into()))
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(m) => f.write_str(m),
            Self::Locked => f.write_str("RMoney est verrouillé."),
            Self::BadPassphrase => f.write_str("Phrase secrète incorrecte ou fichier altéré."),
            Self::Database(e) => write!(f, "Base de données : {e}"),
            Self::Io(e) => write!(f, "Fichier : {e}"),
        }
    }
}
impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e)
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

macro_rules! refused_from {
    ($($t:ty),*) => {$(
        impl From<$t> for Error {
            fn from(e: $t) -> Self {
                Self::Refused(e.to_string())
            }
        }
    )*};
}
refused_from!(
    rmoney::csv::CsvError,
    rmoney::import::DecodeError,
    rmoney::ledger::LinkError,
    rmoney::budget::BudgetError,
    rmoney::money::AmountError
);
