//! Normalisation des libellés pour la recherche, les doublons et les règles.

fn fold(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => "A",
        'ç' | 'Ç' => "C",
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => "E",
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "I",
        'ñ' | 'Ñ' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => "O",
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => "U",
        'ý' | 'ÿ' | 'Ý' | 'Ÿ' => "Y",
        'œ' | 'Œ' => "OE",
        'æ' | 'Æ' => "AE",
        _ => "",
    }
}

/// Majuscules sans accents, espaces compactés.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        for c in word.chars() {
            match fold(c) {
                "" => out.extend(c.to_uppercase()),
                f => out.push_str(f),
            }
        }
    }
    out
}

const NOISE: &[&str] = &[
    "CB",
    "CARTE",
    "PRLV",
    "PRELEVEMENT",
    "SEPA",
    "VIR",
    "VIREMENT",
    "ACHAT",
    "PAIEMENT",
    "FACTURE",
    "DU",
    "LE",
    "DE",
    "REF",
    "NO",
    "INST",
    "JANVIER",
    "FEVRIER",
    "MARS",
    "AVRIL",
    "MAI",
    "JUIN",
    "JUILLET",
    "AOUT",
    "SEPTEMBRE",
    "OCTOBRE",
    "NOVEMBRE",
    "DECEMBRE",
];

/// Partie stable d'un libellé bancaire normalisé : sans dates, références ni
/// mots de service. `CB 05/03 STREAMING 8841` devient `STREAMING`.
pub fn merchant(normalized: &str) -> String {
    let mut out = String::new();
    for word in normalized.split([' ', '*', ':', ';', ',']) {
        if word.is_empty() || NOISE.contains(&word) || word.bytes().any(|b| b.is_ascii_digit()) {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        normalized.to_string()
    } else {
        out
    }
}
