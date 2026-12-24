//! Montants entiers en unité mineure et devises. Aucun flottant.
use std::fmt;

/// Borne par écriture : garde les sommes loin du dépassement de `i64` et dans
/// l'intervalle entier exact de JavaScript.
pub const MAX_MINOR: i64 = 1_000_000_000_000;

const KNOWN: &[(&str, u8, &str)] = &[
    ("EUR", 2, "€"),
    ("USD", 2, "$"),
    ("GBP", 2, "£"),
    ("CHF", 2, ""),
    ("CAD", 2, "$"),
    ("AUD", 2, "$"),
    ("NZD", 2, "$"),
    ("JPY", 0, "¥"),
    ("SEK", 2, ""),
    ("NOK", 2, ""),
    ("DKK", 2, ""),
    ("PLN", 2, ""),
    ("CZK", 2, ""),
    ("HUF", 2, ""),
    ("SGD", 2, "$"),
    ("HKD", 2, "$"),
    ("AED", 2, ""),
    ("MAD", 2, ""),
    ("TND", 3, ""),
    ("XOF", 0, ""),
    ("XPF", 0, ""),
];

/// Devise connue. L'exposant n'est jamais supposé : il vient de la table.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Currency(u8);

impl Currency {
    pub fn parse(code: &str) -> Option<Self> {
        KNOWN
            .iter()
            .position(|k| k.0.eq_ignore_ascii_case(code.trim()))
            .map(|i| Self(i as u8))
    }
    pub fn all() -> impl Iterator<Item = Self> {
        (0..KNOWN.len() as u8).map(Self)
    }
    pub fn code(self) -> &'static str {
        KNOWN[self.0 as usize].0
    }
    pub fn exponent(self) -> u8 {
        KNOWN[self.0 as usize].1
    }
    fn symbol(self) -> &'static str {
        KNOWN[self.0 as usize].2
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
impl fmt::Debug for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecimalMark {
    Comma,
    Dot,
}

impl DecimalMark {
    pub fn as_char(self) -> char {
        match self {
            Self::Comma => ',',
            Self::Dot => '.',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmountError {
    Empty,
    Malformed,
    Grouping,
    TooPrecise,
    TooLarge,
}

impl fmt::Display for AmountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "montant vide",
            Self::Malformed => "montant illisible",
            Self::Grouping => "séparateur de milliers incohérent (vérifier le signe décimal)",
            Self::TooPrecise => "trop de décimales pour la devise",
            Self::TooLarge => "montant hors limites",
        })
    }
}
impl std::error::Error for AmountError {}

fn is_minus(c: char) -> bool {
    matches!(c, '-' | '\u{2212}' | '\u{2010}' | '\u{2011}' | '\u{2013}')
}

/// Lit un montant sans arrondir ni deviner : une écriture ambiguë est refusée.
pub fn parse_amount(raw: &str, mark: DecimalMark, currency: Currency) -> Result<i64, AmountError> {
    let mut s = raw.trim();
    if s.is_empty() {
        return Err(AmountError::Empty);
    }
    let symbol = currency.symbol();
    if let Some(rest) = s.strip_suffix(currency.code()) {
        s = rest.trim_end();
    } else if !symbol.is_empty() {
        s = s.strip_suffix(symbol).unwrap_or(s).trim_end();
    }
    let mut signs = 0;
    let mut negative = false;
    if let Some(c) = s.chars().next().filter(|c| *c == '+' || is_minus(*c)) {
        (signs, negative) = (1, is_minus(c));
        s = s[c.len_utf8()..].trim_start();
    }
    if let Some(c) = s.chars().next_back().filter(|c| *c == '+' || is_minus(*c)) {
        signs += 1;
        negative |= is_minus(c);
        s = s[..s.len() - c.len_utf8()].trim_end();
    }
    if signs > 1 || s.is_empty() {
        return Err(AmountError::Malformed);
    }

    let (whole, fraction) = match s.split_once(mark.as_char()) {
        Some((w, f)) => (w, Some(f)),
        None => (s, None),
    };
    if fraction.is_some_and(|f| f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit())) {
        return Err(AmountError::Malformed);
    }
    if whole.is_empty() && fraction.is_none() {
        return Err(AmountError::Malformed);
    }

    let mut value: i64 = 0;
    let mut push = |digit: u8| -> Result<(), AmountError> {
        value = value * 10 + i64::from(digit - b'0');
        if value > MAX_MINOR {
            return Err(AmountError::TooLarge);
        }
        Ok(())
    };
    // `separator` et `since` valident des groupes homogènes de trois chiffres.
    let (mut separator, mut since) = (None, 0usize);
    for c in whole.chars() {
        if c.is_ascii_digit() {
            since += 1;
            push(c as u8)?;
        } else if c.is_whitespace() || matches!(c, '\'' | '’' | '.' | ',') {
            let bad = match separator {
                None => since == 0 || since > 3,
                Some(p) => p != c || since != 3,
            };
            if bad {
                return Err(AmountError::Grouping);
            }
            (separator, since) = (Some(c), 0);
        } else {
            return Err(AmountError::Malformed);
        }
    }
    if separator.is_some() && since != 3 {
        return Err(AmountError::Grouping);
    }

    let digits = fraction.unwrap_or("").as_bytes();
    let exponent = currency.exponent() as usize;
    if digits.iter().skip(exponent).any(|b| *b != b'0') {
        return Err(AmountError::TooPrecise);
    }
    for i in 0..exponent {
        push(digits.get(i).copied().unwrap_or(b'0'))?;
    }
    Ok(if negative { -value } else { value })
}

/// Saisie manuelle : la virgule ou le point est décimal, sans ambiguïté tolérée.
pub fn parse_input(raw: &str, currency: Currency) -> Result<i64, AmountError> {
    let mark = if raw.contains(',') {
        DecimalMark::Comma
    } else {
        DecimalMark::Dot
    };
    parse_amount(raw, mark, currency)
}

/// Écriture décimale simple (`-1234,50`), sans milliers, relisible à l'import.
pub fn to_decimal(minor: i64, currency: Currency, mark: DecimalMark) -> String {
    let exponent = currency.exponent() as usize;
    let digits = format!("{:0width$}", minor.unsigned_abs(), width = exponent + 1);
    let (whole, fraction) = digits.split_at(digits.len() - exponent);
    let sign = if minor < 0 { "-" } else { "" };
    if exponent == 0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}{}{fraction}", mark.as_char())
    }
}
