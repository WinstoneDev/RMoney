//! Import de relevés : décodage, correspondance des colonnes, aperçu, doublons.
//! Rien n'est écrit ici ; l'appelant valide l'aperçu puis enregistre.
use crate::csv::{CsvError, Reader, Record};
use crate::date::{Date, DateOrder};
use crate::money::{parse_amount, AmountError, Currency, DecimalMark};
use crate::text::normalize;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;

pub const MAX_LABEL: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    /// Repli signalé à l'utilisateur, jamais silencieux.
    Windows1252,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    pub encoding: Encoding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    Empty,
    Utf16,
    Binary,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "Le fichier est vide.",
            Self::Utf16 => "Fichier UTF-16 : l’enregistrer en CSV UTF-8 avant l’import.",
            Self::Binary => {
                "Ce fichier n’est pas un texte CSV (un classeur doit être exporté en CSV)."
            }
        })
    }
}
impl std::error::Error for DecodeError {}

/// Octets 0x80 à 0x9F de Windows-1252 ; le reste coïncide avec Latin-1.
const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

pub fn decode(bytes: &[u8]) -> Result<Decoded, DecodeError> {
    if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        return Err(DecodeError::Utf16);
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(DecodeError::Empty);
    }
    if bytes.contains(&0) {
        return Err(DecodeError::Binary);
    }
    Ok(match std::str::from_utf8(bytes) {
        Ok(s) => Decoded {
            text: s.to_string(),
            encoding: Encoding::Utf8,
        },
        Err(_) => Decoded {
            text: bytes
                .iter()
                .map(|b| match b {
                    0x80..=0x9f => CP1252[usize::from(b - 0x80)],
                    _ => char::from(*b),
                })
                .collect(),
            encoding: Encoding::Windows1252,
        },
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmountColumns {
    Signed(usize),
    Split { debit: usize, credit: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportConfig {
    pub separator: char,
    /// Nombre d'enregistrements ignorés en tête (préambule et en-tête).
    pub first_row: usize,
    pub date_order: DateOrder,
    pub decimal: DecimalMark,
    pub date: usize,
    pub label: usize,
    pub amount: AmountColumns,
    pub value_date: Option<usize>,
    pub external_id: Option<usize>,
}

/// Écriture lue, pas encore enregistrée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub booked_on: Date,
    pub value_on: Option<Date>,
    pub amount_minor: i64,
    pub label: String,
    pub external_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowError {
    MissingColumn(usize),
    Date(String),
    ValueDate(String),
    Label,
    Amount(AmountError, String),
    NoAmount,
    DebitAndCredit,
}

impl fmt::Display for RowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingColumn(i) => write!(f, "colonne {} absente", i + 1),
            Self::Date(s) => write!(f, "date impossible « {s} »"),
            Self::ValueDate(s) => write!(f, "date de valeur impossible « {s} »"),
            Self::Label => f.write_str("libellé vide"),
            Self::Amount(e, s) => write!(f, "{e} « {s} »"),
            Self::NoAmount => f.write_str("ni débit ni crédit"),
            Self::DebitAndCredit => f.write_str("débit et crédit sur la même ligne"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewRow {
    pub line: usize,
    pub draft: Result<Draft, Vec<RowError>>,
}

/// Coupe un extrait affiché dans un message d'erreur.
fn excerpt(s: &str) -> String {
    s.trim().chars().take(40).collect()
}

fn read_row(r: &Record, c: &ImportConfig, currency: Currency) -> Result<Draft, Vec<RowError>> {
    let mut errors = Vec::new();
    let needed = match c.amount {
        AmountColumns::Signed(i) => i,
        // Certaines banques omettent les colonnes finales vides.
        AmountColumns::Split { debit, credit } => debit.min(credit),
    };
    let missing: Vec<_> = [c.date, c.label, needed]
        .into_iter()
        .filter(|i| *i >= r.fields.len())
        .map(RowError::MissingColumn)
        .collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    let get = |i: usize| r.fields.get(i).map_or("", |f| f.trim());

    let booked_on = Date::parse(get(c.date), c.date_order);
    if booked_on.is_none() {
        errors.push(RowError::Date(excerpt(get(c.date))));
    }
    let raw_value = c.value_date.map_or("", get);
    let value_on = Date::parse(raw_value, c.date_order);
    if value_on.is_none() && !raw_value.is_empty() {
        errors.push(RowError::ValueDate(excerpt(raw_value)));
    }
    let mut label = String::new();
    for word in get(c.label).split_whitespace() {
        if !label.is_empty() {
            label.push(' ');
        }
        label.push_str(word);
    }
    if let Some((cut, _)) = label.char_indices().nth(MAX_LABEL) {
        label.truncate(cut);
    }
    if label.is_empty() {
        errors.push(RowError::Label);
    }
    let read = |i: usize| {
        parse_amount(get(i), c.decimal, currency).map_err(|e| RowError::Amount(e, excerpt(get(i))))
    };
    let amount = match c.amount {
        AmountColumns::Signed(i) => read(i),
        AmountColumns::Split { debit, credit } => {
            // Une cellule à zéro équivaut à une cellule vide.
            let side = |i: usize| match get(i) {
                "" => Ok(0),
                _ => read(i),
            };
            match (side(debit), side(credit)) {
                (Err(e), _) | (_, Err(e)) => Err(e),
                (Ok(0), Ok(0)) => Err(RowError::NoAmount),
                // Le débit est signé ou non selon la banque ; toujours une sortie.
                (Ok(d), Ok(0)) => Ok(-d.abs()),
                (Ok(0), Ok(k)) if k > 0 => Ok(k),
                (Ok(0), Ok(_)) => Err(RowError::Amount(
                    AmountError::Malformed,
                    excerpt(get(credit)),
                )),
                _ => Err(RowError::DebitAndCredit),
            }
        }
    };
    match (booked_on, amount) {
        (Some(booked_on), Ok(amount_minor)) if errors.is_empty() => Ok(Draft {
            booked_on,
            value_on,
            amount_minor,
            label,
            external_id: c
                .external_id
                .map(get)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        }),
        (_, amount) => {
            errors.extend(amount.err());
            Err(errors)
        }
    }
}

fn is_blank(r: &Record) -> bool {
    r.fields.iter().all(|f| f.trim().is_empty())
}

/// Lit tout le fichier avec cette configuration, erreurs comprises.
pub fn preview(
    text: &str,
    config: &ImportConfig,
    currency: Currency,
) -> Result<Vec<PreviewRow>, CsvError> {
    let mut rows = Vec::new();
    for record in Reader::new(text, config.separator).skip(config.first_row) {
        let record = record?;
        if !is_blank(&record) {
            rows.push(PreviewRow {
                line: record.line,
                draft: read_row(&record, config, currency),
            });
        }
    }
    Ok(rows)
}

/// Empreinte de doublon : date, montant et libellé d'origine normalisé.
pub fn dedup_key(d: &Draft) -> String {
    format!("{}|{}|{}", d.booked_on, d.amount_minor, normalize(&d.label))
}

/// Écritures déjà présentes dans le compte cible.
#[derive(Default)]
pub struct Known {
    ids: HashSet<String>,
    /// Occurrences par empreinte : (total, dont sans identifiant externe).
    keys: HashMap<String, (u32, u32)>,
}

impl Known {
    pub fn insert(&mut self, key: String, external_id: Option<String>) {
        let slot = self.keys.entry(key).or_default();
        slot.0 += 1;
        slot.1 += u32::from(external_id.is_none());
        self.ids.extend(external_id);
    }
    pub fn add(&mut self, d: &Draft) {
        self.insert(dedup_key(d), d.external_id.clone());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    New,
    Duplicate,
    Error,
}

/// Compare les occurrences : si le compte contient déjà `n` écritures
/// identiques, seules les `n` premières du fichier sont des doublons. Deux
/// achats identiques du même relevé restent donc deux écritures.
pub fn classify(rows: &[PreviewRow], known: &Known) -> Vec<Status> {
    let mut used: HashMap<String, u32> = HashMap::new();
    let mut seen: HashSet<&str> = HashSet::new();
    rows.iter()
        .map(|row| {
            let Ok(draft) = &row.draft else {
                return Status::Error;
            };
            if let Some(id) = &draft.external_id {
                if known.ids.contains(id) || !seen.insert(id) {
                    return Status::Duplicate;
                }
            }
            let key = dedup_key(draft);
            let (total, anonymous) = known.keys.get(&key).copied().unwrap_or_default();
            let available = if draft.external_id.is_some() {
                anonymous
            } else {
                total
            };
            let count = used.entry(key).or_default();
            if *count < available {
                *count += 1;
                Status::Duplicate
            } else {
                Status::New
            }
        })
        .collect()
}

/// En-têtes ou premières cellules, pour présenter les colonnes.
pub fn columns(text: &str, separator: char, first_row: usize) -> Vec<String> {
    let mut reader = Reader::new(text, separator).filter_map(Result::ok);
    let header = reader.nth(first_row.saturating_sub(1));
    header.map_or_else(Vec::new, |r| r.fields.iter().map(|f| excerpt(f)).collect())
}

const SCAN: usize = 40;

/// Propose une configuration à confirmer. Échoue seulement si le CSV est cassé
/// pour tous les séparateurs.
pub fn suggest(text: &str) -> Result<ImportConfig, CsvError> {
    let mut best: Option<(usize, char, Vec<Record>)> = None;
    let mut failure = None;
    for separator in [';', ',', '\t', '|'] {
        match Reader::new(text, separator)
            .take(SCAN)
            .collect::<Result<Vec<_>, _>>()
        {
            Err(e) => failure = failure.or(Some(e)),
            Ok(rows) => {
                // Largeur la plus fréquente, pondérée par sa régularité.
                let mut widths: HashMap<usize, usize> = HashMap::new();
                for r in &rows {
                    *widths.entry(r.fields.len()).or_default() += 1;
                }
                let score = widths
                    .iter()
                    .filter(|(w, _)| **w > 1)
                    .map(|(w, n)| n * n * w.min(&8))
                    .max()
                    .unwrap_or(0);
                if best.as_ref().is_none_or(|b| score > b.0) {
                    best = Some((score, separator, rows));
                }
            }
        }
    }
    let Some((_, separator, rows)) = best else {
        return Err(failure.unwrap_or(CsvError::UnterminatedQuote { line: 1 }));
    };
    Ok(infer(separator, &rows))
}

fn infer(separator: char, rows: &[Record]) -> ImportConfig {
    let mut c = ImportConfig {
        separator,
        first_row: 0,
        date_order: DateOrder::Dmy,
        decimal: DecimalMark::Comma,
        date: 0,
        label: 1,
        amount: AmountColumns::Signed(2),
        value_date: None,
        external_id: None,
    };
    for (index, row) in rows.iter().enumerate() {
        let names: Vec<String> = row.fields.iter().map(|f| normalize(f)).collect();
        let find = |test: &dyn Fn(&str) -> bool| names.iter().position(|n| test(n));
        let value = find(&|n| n.contains("VALEUR") || n.contains("VALUE"));
        let date = names
            .iter()
            .enumerate()
            .position(|(i, n)| n.starts_with("DATE") && Some(i) != value);
        let debit = find(&|n| n.starts_with("DEBIT"));
        let credit = find(&|n| n.starts_with("CREDIT"));
        let signed = find(&|n| n.starts_with("MONTANT") || n.starts_with("AMOUNT"));
        let amount = match (debit, credit, signed) {
            (Some(debit), Some(credit), _) => AmountColumns::Split { debit, credit },
            (_, _, Some(i)) => AmountColumns::Signed(i),
            _ => continue,
        };
        let Some(date) = date.or(value) else { continue };
        c.first_row = index + 1;
        c.date = date;
        c.amount = amount;
        c.value_date = value.filter(|v| *v != date);
        c.label = [
            "LIBELLE",
            "LABEL",
            "DESCRIPTION",
            "INTITULE",
            "OPERATION",
            "NATURE",
        ]
        .iter()
        .find_map(|k| find(&|n| n.starts_with(k)))
        .unwrap_or_else(|| (0..names.len()).find(|i| *i != date).unwrap_or(0));
        // « Référence » est souvent répétée : elle n'est jamais choisie d'office.
        c.external_id = find(&|n| matches!(n, "ID" | "IDENTIFIANT" | "EXTERNAL_ID" | "FITID"));
        break;
    }

    let data = &rows[c.first_row.min(rows.len())..];
    let cells = |i: usize| {
        data.iter()
            .filter_map(move |r| r.fields.get(i))
            .map(Cow::as_ref)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let score = |order| {
        cells(c.date)
            .filter(|s| Date::parse(s, order).is_some())
            .count()
    };
    // À égalité, le format français (premier de la liste) l'emporte.
    let mut top = 0;
    for order in [DateOrder::Dmy, DateOrder::Ymd, DateOrder::Mdy] {
        let n = score(order);
        if n > top {
            (top, c.date_order) = (n, order);
        }
    }
    let (a, b) = match c.amount {
        AmountColumns::Signed(i) => (i, i),
        AmountColumns::Split { debit, credit } => (debit, credit),
    };
    let last_mark = |s: &str| s.rfind([',', '.']).map(|i| s.as_bytes()[i]);
    let (mut commas, mut dots) = (0, 0);
    for s in cells(a).chain(cells(b)) {
        match last_mark(s) {
            Some(b',') => commas += 1,
            Some(_) => dots += 1,
            None => {}
        }
    }
    if dots > commas {
        c.decimal = DecimalMark::Dot;
    }
    c
}
