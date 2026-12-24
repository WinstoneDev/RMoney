//! Lecture et écriture CSV (RFC 4180, séparateur configurable).
use std::borrow::Cow;
use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub struct Record<'a> {
    /// Ligne physique de début, à partir de 1.
    pub line: usize,
    pub fields: Vec<Cow<'a, str>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CsvError {
    UnterminatedQuote { line: usize },
    TextAfterQuote { line: usize },
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnterminatedQuote { line } => {
                write!(f, "Guillemet ouvert ligne {line} et jamais refermé.")
            }
            Self::TextAfterQuote { line } => {
                write!(
                    f,
                    "Texte inattendu après un guillemet fermant, ligne {line}."
                )
            }
        }
    }
}
impl std::error::Error for CsvError {}

/// Lecteur paresseux : n'alloue que pour les champs contenant `""`.
pub struct Reader<'a> {
    text: &'a str,
    separator: u8,
    at: usize,
    line: usize,
    failed: bool,
}

impl<'a> Reader<'a> {
    /// `separator` doit être ASCII, sinon la tabulation est utilisée.
    pub fn new(text: &'a str, separator: char) -> Self {
        Self {
            text: text.strip_prefix('\u{feff}').unwrap_or(text),
            separator: u8::try_from(separator)
                .ok()
                .filter(u8::is_ascii)
                .unwrap_or(b'\t'),
            at: 0,
            line: 1,
            failed: false,
        }
    }

    fn quoted(&mut self) -> Result<Cow<'a, str>, CsvError> {
        let (bytes, opened) = (self.text.as_bytes(), self.line);
        self.at += 1;
        let start = self.at;
        let mut escaped = false;
        loop {
            match bytes.get(self.at) {
                None => return Err(CsvError::UnterminatedQuote { line: opened }),
                Some(b'"') if bytes.get(self.at + 1) == Some(&b'"') => {
                    escaped = true;
                    self.at += 2;
                }
                Some(b'"') => break,
                Some(b) => {
                    self.line += usize::from(*b == b'\n');
                    self.at += 1;
                }
            }
        }
        let inner = &self.text[start..self.at];
        self.at += 1;
        match bytes.get(self.at) {
            None | Some(b'\n' | b'\r') => {}
            Some(b) if *b == self.separator => {}
            _ => return Err(CsvError::TextAfterQuote { line: self.line }),
        }
        Ok(if escaped {
            Cow::Owned(inner.replace("\"\"", "\""))
        } else {
            Cow::Borrowed(inner)
        })
    }

    fn record(&mut self) -> Result<Option<Record<'a>>, CsvError> {
        let bytes = self.text.as_bytes();
        while let Some(b @ (b'\n' | b'\r')) = bytes.get(self.at) {
            self.line += usize::from(*b == b'\n');
            self.at += 1;
        }
        if self.at >= bytes.len() {
            return Ok(None);
        }
        let line = self.line;
        let mut fields = Vec::new();
        loop {
            if bytes.get(self.at) == Some(&b'"') {
                fields.push(self.quoted()?);
            } else {
                let start = self.at;
                while let Some(b) = bytes.get(self.at) {
                    if *b == self.separator || matches!(b, b'\n' | b'\r') {
                        break;
                    }
                    self.at += 1;
                }
                fields.push(Cow::Borrowed(&self.text[start..self.at]));
            }
            if bytes.get(self.at) == Some(&self.separator) {
                self.at += 1;
            } else {
                return Ok(Some(Record { line, fields }));
            }
        }
    }
}

impl<'a> Iterator for Reader<'a> {
    type Item = Result<Record<'a>, CsvError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        let r = self.record().transpose();
        self.failed = matches!(r, Some(Err(_)));
        r
    }
}

pub fn parse(text: &str, separator: char) -> Result<Vec<Record<'_>>, CsvError> {
    Reader::new(text, separator).collect()
}

/// Écrit un champ texte. Un contenu qu'un tableur prendrait pour une formule
/// est préfixé d'une apostrophe.
pub fn write_text(out: &mut String, value: &str, separator: char) {
    let first = value.trim_start().chars().next();
    let formula = matches!(
        first,
        Some('=' | '+' | '-' | '@' | '\u{ff1d}' | '\u{ff0b}' | '\u{ff0d}' | '\u{ff20}')
    ) || value.starts_with(['\t', '\r', '\n']);
    let quote = value.contains([separator, '"', '\n', '\r', '\t']);
    if quote {
        out.push('"');
    }
    if formula {
        out.push('\'');
    }
    if quote {
        out.push_str(&value.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(value);
    }
}
