//! Point d'entrée unique de l'interface : commandes typées, réponses JSON.
use crate::error::{refuse, Error, Result};
use crate::store::Store;
use crate::support::date;
use crate::{accounts, demo, importing, operations, planning, portability, scenarios, vault};
use rmoney::date::Date;
use rmoney::money::Currency;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Boîtes de dialogue de l'hôte. `None` : l'utilisateur a annulé.
pub trait Files: Send {
    fn save(&mut self, suggested: &str) -> Option<PathBuf>;
    fn open(&mut self) -> Option<PathBuf>;
}

pub struct App {
    store: Store,
    files: Box<dyn Files>,
    pending: Option<importing::Pending>,
}

#[derive(Deserialize)]
pub struct Request {
    /// Date locale fournie par l'interface : le noyau ne lit pas l'horloge.
    today: String,
    #[serde(flatten)]
    command: Command,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    State,
    Unlock {
        passphrase: String,
    },
    Lock,

    AccountSave(accounts::SaveAccount),
    AccountDelete {
        id: i64,
    },
    StatementSave(accounts::SaveStatement),
    CategorySave(accounts::SaveCategory),
    Rules,
    RuleSave {
        pattern: String,
        category_id: i64,
    },
    Delete {
        what: accounts::Deletable,
        id: i64,
    },
    Setting {
        key: String,
        value: String,
    },

    Operations(operations::Filter),
    OperationSave(operations::Save),
    OperationDelete {
        id: i64,
    },
    Categorize {
        id: i64,
        category_id: Option<i64>,
        #[serde(default)]
        always: bool,
    },
    TransferCandidates {
        id: i64,
    },
    TransferLink {
        a: i64,
        b: i64,
    },
    TransferDetect,
    TransferCreate(operations::NewTransfer),
    RefundCandidates {
        id: i64,
    },
    RefundLink {
        id: i64,
        purchase: i64,
    },
    Unlink {
        id: i64,
    },

    ImportPreview(importing::Preview),
    ImportCommit(importing::Commit),
    ImportCancel,
    Imports,
    ImportUndo {
        id: i64,
    },

    Budget {
        month: String,
        currency: String,
    },
    EnvelopeSet {
        category_id: i64,
        currency: String,
        month: String,
        amount: String,
    },
    Recurrences,
    RecurrenceSave(planning::SaveRecurrence),
    RecurrenceEnd {
        id: i64,
        on: Option<String>,
    },
    RecurrenceIgnore {
        account_id: i64,
        merchant: String,
    },
    RecurrenceRestoreIgnored,
    Reserves {
        currency: String,
    },
    ReserveSave(planning::SaveReserve),
    Treasury {
        currency: String,
        months: u8,
        #[serde(default)]
        envelopes: bool,
    },

    ScenarioSave(scenarios::Save),
    Scenarios {
        base: String,
        months: u32,
        shock: u8,
    },

    VaultEnable {
        passphrase: String,
    },
    VaultChange {
        current: String,
        passphrase: String,
    },
    VaultDisable {
        passphrase: String,
    },
    Backup {
        passphrase: String,
    },
    Restore {
        passphrase: String,
    },
    ExportCsv,
}

impl App {
    pub fn new(store: Store, files: Box<dyn Files>) -> Self {
        Self {
            store,
            files,
            pending: None,
        }
    }

    /// Application en mémoire remplie de données fictives.
    pub fn demo(files: Box<dyn Files>, today: &str) -> Result<Self> {
        let mut app = Self::new(Store::demo()?, files);
        demo::fill(&mut app, date(today)?)?;
        Ok(app)
    }

    /// Traite une requête JSON. Renvoie toujours un JSON, erreur comprise.
    pub fn handle(&mut self, body: &[u8]) -> (bool, Vec<u8>) {
        let result = serde_json::from_slice::<Request>(body)
            .map_err(|e| Error::Refused(format!("Commande invalide : {e}")))
            .and_then(|r| self.execute(r));
        reply(result)
    }

    pub fn handle_file(&mut self, name: &str, bytes: &[u8]) -> (bool, Vec<u8>) {
        let result = self.load_import(name, bytes);
        reply(result)
    }

    pub(crate) fn load_import(&mut self, name: &str, bytes: &[u8]) -> Result<Value> {
        self.store.read()?;
        self.pending = None;
        let (pending, info) = importing::load(name, bytes)?;
        self.pending = Some(pending);
        Ok(info)
    }

    pub(crate) fn execute(&mut self, r: Request) -> Result<Value> {
        let today = date(&r.today)?;
        use Command as C;
        let store = &mut self.store;
        match r.command {
            C::State => self.state(today),
            C::Unlock { passphrase } => {
                store.unlock(&passphrase)?;
                self.state(today)
            }
            C::Lock => {
                self.pending = None;
                store.lock()?;
                Ok(Value::Null)
            }

            C::AccountSave(a) => store.write(|c| accounts::save(c, a)),
            C::AccountDelete { id } => store.write(|c| accounts::delete(c, id)),
            C::StatementSave(s) => store.write(|c| accounts::save_statement(c, s)),
            C::CategorySave(s) => store.write(|c| accounts::save_category(c, s)),
            C::Rules => accounts::rules(store.read()?),
            C::RuleSave {
                pattern,
                category_id,
            } => store.write(|c| accounts::save_rule(c, &pattern, category_id)),
            C::Delete { what, id } => store.write(|c| accounts::delete_row(c, what, id)),
            C::Setting { key, value } => store.write(|c| accounts::set_setting(c, &key, &value)),

            C::Operations(f) => operations::list(store.read()?, f),
            C::OperationSave(s) => store.write(|c| operations::save(c, s)),
            C::OperationDelete { id } => store.write(|c| operations::delete(c, id)),
            C::Categorize {
                id,
                category_id,
                always,
            } => store.write(|c| operations::categorize(c, id, category_id, always)),
            C::TransferCandidates { id } => operations::transfer_candidates(store.read()?, id),
            C::TransferLink { a, b } => store.write(|c| operations::link_transfer(c, a, b)),
            C::TransferDetect => store.write(|c| {
                Ok(serde_json::json!({ "linked": operations::detect_transfers(c, None)? }))
            }),
            C::TransferCreate(n) => store.write(|c| operations::create_transfer(c, n)),
            C::RefundCandidates { id } => operations::refund_candidates(store.read()?, id),
            C::RefundLink { id, purchase } => {
                store.write(|c| operations::link_refund(c, id, purchase))
            }
            C::Unlink { id } => store.write(|c| operations::unlink(c, id)),

            C::ImportPreview(q) => {
                let p = self.pending.as_ref().ok_or_else(importing::missing)?;
                importing::preview_page(store.read()?, p, q)
            }
            C::ImportCommit(q) => {
                let p = self.pending.as_ref().ok_or_else(importing::missing)?;
                let done = store.write(|c| importing::commit(c, p, q, today))?;
                self.pending = None;
                Ok(done)
            }
            C::ImportCancel => {
                self.pending = None;
                Ok(Value::Null)
            }
            C::Imports => importing::list(store.read()?),
            C::ImportUndo { id } => store.write(|c| importing::undo(c, id)),

            C::Budget { month, currency } => {
                planning::budget(store.read()?, &month, &currency, today)
            }
            C::EnvelopeSet {
                category_id,
                currency,
                month,
                amount,
            } => {
                store.write(|c| planning::set_envelope(c, category_id, &currency, &month, &amount))
            }
            C::Recurrences => planning::recurrences(store.read()?, today),
            C::RecurrenceSave(s) => store.write(|c| planning::save_recurrence(c, s)),
            C::RecurrenceEnd { id, on } => {
                store.write(|c| planning::end_recurrence(c, id, on.as_deref()))
            }
            C::RecurrenceIgnore {
                account_id,
                merchant,
            } => store.write(|c| planning::ignore_recurrence(c, account_id, &merchant)),
            C::RecurrenceRestoreIgnored => store.write(|c| planning::restore_ignored(c)),
            C::Reserves { currency } => planning::reserves(store.read()?, &currency, today),
            C::ReserveSave(s) => store.write(|c| planning::save_reserve(c, s)),
            C::Treasury {
                currency,
                months,
                envelopes,
            } => planning::treasury(store.read()?, &currency, months, envelopes, today),

            C::ScenarioSave(s) => store.write(|c| scenarios::save(c, s, today)),
            C::Scenarios {
                base,
                months,
                shock,
            } => scenarios::compare(store.read()?, &base, months, shock, today),

            C::VaultEnable { passphrase } => {
                store.enable_vault(&passphrase)?;
                Ok(Value::Null)
            }
            C::VaultChange {
                current,
                passphrase,
            } => {
                store.change_passphrase(&current, &passphrase)?;
                Ok(Value::Null)
            }
            C::VaultDisable { passphrase } => {
                store.disable_vault(&passphrase)?;
                Ok(Value::Null)
            }
            C::Backup { passphrase } => {
                store.read()?;
                vault::check_passphrase(&passphrase)?;
                self.write_file(&format!("rmoney-{today}.age"), |store, path| {
                    portability::backup(store, path, &passphrase)
                })
            }
            C::ExportCsv => {
                store.read()?;
                self.write_file(&format!("rmoney-{today}.csv"), |store, path| {
                    let csv = portability::export_csv(store.read()?)?;
                    vault::write_atomic(path, csv.as_bytes())
                })
            }
            C::Restore { passphrase } => {
                store.read()?;
                let Some(path) = self.files.open() else {
                    return Ok(json!({ "cancelled": true }));
                };
                self.pending = None;
                portability::restore(&mut self.store, &path, &passphrase)?;
                Ok(json!({ "cancelled": false }))
            }
        }
    }

    fn write_file(
        &mut self,
        suggested: &str,
        write: impl FnOnce(&mut Store, &std::path::Path) -> Result<()>,
    ) -> Result<Value> {
        let Some(path) = self.files.save(suggested) else {
            return Ok(json!({ "cancelled": true }));
        };
        if !self.store.dir().as_os_str().is_empty() && path.parent() == Some(self.store.dir()) {
            return refuse("Choisir un autre dossier que celui des données de RMoney.");
        }
        write(&mut self.store, &path)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        Ok(json!({ "cancelled": false, "file": name }))
    }

    fn state(&self, today: Date) -> Result<Value> {
        let mode = self.store.mode();
        let version = env!("CARGO_PKG_VERSION");
        if mode == "locked" {
            return Ok(json!({ "mode": mode, "version": version }));
        }
        let c = self.store.read()?;
        Ok(json!({
            "mode": mode, "version": version,
            "min_passphrase": vault::MIN_PASSPHRASE,
            "dir": self.store.dir().to_string_lossy(),
            "settings": accounts::settings(c)?,
            "currencies": Currency::all().map(Currency::code).collect::<Vec<_>>(),
            "accounts": accounts::list(c, today)?,
            "categories": accounts::categories(c)?,
        }))
    }
}

fn reply(result: Result<Value>) -> (bool, Vec<u8>) {
    match result {
        Ok(v) => (true, v.to_string().into_bytes()),
        Err(e) => {
            let body = json!({ "code": e.code(), "message": e.to_string() });
            (false, body.to_string().into_bytes())
        }
    }
}
