//! Cas d'usage de RMoney derrière une interface de commandes typées.
//!
//! L'hôte (fenêtre, test) fournit la date du jour et les boîtes de dialogue ;
//! cette bibliothèque ne lit ni l'horloge ni le réseau.
#![forbid(unsafe_code)]

mod accounts;
mod api;
mod demo;
mod error;
mod importing;
mod operations;
mod planning;
mod portability;
mod scenarios;
mod schema;
mod store;
mod support;
mod vault;

pub use api::{App, Files};
pub use error::Error;
pub use store::Store;
pub use vault::WORK_FACTOR;
