//! P1 · contrat d'import : décodage, CSV, montants, dates et réimport.
use rmoney::csv::{self, CsvError};
use rmoney::date::{Date, DateOrder};
use rmoney::import::*;
use rmoney::money::{parse_amount, AmountError, Currency, DecimalMark};

fn eur() -> Currency {
    Currency::parse("EUR").unwrap()
}
fn comma(s: &str) -> Result<i64, AmountError> {
    parse_amount(s, DecimalMark::Comma, eur())
}

const SAMPLE: &str = "\u{feff}Date;Libellé;Montant\r\n\
05/03/2026;\"CAFÉ; \"\"DU PORT\"\"\";-2,50\r\n\
05/03/2026;\"CAFÉ; \"\"DU PORT\"\"\";-2,50\r\n\
06/03/2026;SALAIRE FICTIF;2\u{202f}300,00\r\n";

fn preview_of(text: &str) -> (Vec<PreviewRow>, ImportConfig) {
    let config = suggest(text).unwrap();
    (preview(text, &config, eur()).unwrap(), config)
}

#[test]
fn virgule_decimale_et_espaces_insecables() {
    assert_eq!(comma("-24,50"), Ok(-2450));
    assert_eq!(comma("1\u{a0}234,5"), Ok(123_450));
    assert_eq!(comma("1\u{202f}234\u{202f}567,89 €"), Ok(123_456_789));
    assert_eq!(comma("\u{2212}12,00"), Ok(-1200));
    assert_eq!(comma("12,00-"), Ok(-1200));
    assert_eq!(comma("1.234,56"), Ok(123_456));
    assert_eq!(comma("12,500"), Ok(1250));
}

#[test]
fn montants_ambigus_refuses_plutot_que_devines() {
    // Un point décimal lu comme séparateur de milliers donnerait 1 250 €.
    assert_eq!(comma("12.50"), Err(AmountError::Grouping));
    assert_eq!(comma("12,345"), Err(AmountError::TooPrecise));
    assert_eq!(comma("1 23,00"), Err(AmountError::Grouping));
    assert_eq!(comma(""), Err(AmountError::Empty));
    assert_eq!(comma("-"), Err(AmountError::Malformed));
    assert_eq!(comma("--5"), Err(AmountError::Malformed));
    assert_eq!(comma("-5-"), Err(AmountError::Malformed));
    assert_eq!(comma("5 $"), Err(AmountError::Malformed));
    assert_eq!(comma("1,2,3"), Err(AmountError::Malformed));
    assert_eq!(comma("99999999999999999999"), Err(AmountError::TooLarge));
}

#[test]
fn exposant_de_devise() {
    let jpy = Currency::parse("jpy").unwrap();
    assert_eq!(parse_amount("1500", DecimalMark::Dot, jpy), Ok(1500));
    assert_eq!(
        parse_amount("15.5", DecimalMark::Dot, jpy),
        Err(AmountError::TooPrecise)
    );
    assert!(Currency::parse("XXX").is_none());
}

#[test]
fn dates_impossibles() {
    let d = |s| Date::parse(s, DateOrder::Dmy);
    assert_eq!(d("29/02/2024").unwrap().to_string(), "2024-02-29");
    assert!(d("29/02/2026").is_none());
    assert!(d("31/04/2026").is_none());
    assert!(d("00/01/2026").is_none());
    assert!(d("2026-03-01").is_none());
    assert_eq!(d("1.3.26").unwrap().to_string(), "2026-03-01");
}

#[test]
fn csv_cite_multiligne_et_bom() {
    let text = "a;\"b\r\nc\";d\r\n\r\ne;f;\"\"\n";
    let rows = csv::parse(text, ';').unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].fields[1], "b\r\nc");
    assert_eq!((rows[0].line, rows[1].line), (1, 4));
    assert_eq!(rows[1].fields.len(), 3);
    assert_eq!(
        csv::parse("a\nb;\"c", ';'),
        Err(CsvError::UnterminatedQuote { line: 2 })
    );
}

#[test]
fn decodage_bom_et_windows_1252() {
    assert_eq!(decode(b"\xef\xbb\xbfDate").unwrap().text, "Date");
    let d = decode(b"Libell\xe9 \x80").unwrap();
    assert_eq!(
        (d.text.as_str(), d.encoding),
        ("Libellé €", Encoding::Windows1252)
    );
    assert_eq!(decode(b"\xff\xfea\0"), Err(DecodeError::Utf16));
    assert_eq!(decode(b""), Err(DecodeError::Empty));
}

#[test]
fn apercu_du_parcours_nominal() {
    let (rows, config) = preview_of(SAMPLE);
    assert_eq!(config.separator, ';');
    assert_eq!(config.first_row, 1);
    assert_eq!(rows.len(), 3);
    let a = rows[0].draft.as_ref().unwrap();
    assert_eq!(a.label, "CAFÉ; \"DU PORT\"");
    assert_eq!(a.amount_minor, -250);
    assert_eq!(rows[2].draft.as_ref().unwrap().amount_minor, 230_000);
}

#[test]
fn erreurs_localisees_sans_masquer_les_autres_lignes() {
    let (rows, _) = preview_of(
        "Date;Libellé;Montant\n31/02/2026;;abc\n01/03/2026;OK;-1,00\n02/03/2026;COURT\n",
    );
    let errors = rows[0].draft.as_ref().unwrap_err();
    assert_eq!(
        errors.len(),
        3,
        "toutes les erreurs de la ligne sont données"
    );
    assert_eq!(rows[0].line, 2);
    assert!(rows[1].draft.is_ok());
    assert_eq!(rows[2].draft, Err(vec![RowError::MissingColumn(2)]));
}

#[test]
fn colonnes_debit_credit_et_preambule() {
    let text = "Compte fictif;;;\nPériode : mars;;;\nDate;Date de valeur;Libellé;Débit;Crédit\n\
        01/03/2026;02/03/2026;LOYER;760,00;\n03/03/2026;03/03/2026;PAIE;;2300,00\n\
        04/03/2026;04/03/2026;MIXTE;1,00;1,00\n";
    let (rows, config) = preview_of(text);
    assert_eq!(config.first_row, 3);
    let loyer = rows[0].draft.as_ref().unwrap();
    assert_eq!(loyer.amount_minor, -76_000);
    assert_eq!(loyer.value_on.unwrap().to_string(), "2026-03-02");
    assert_eq!(rows[1].draft.as_ref().unwrap().amount_minor, 230_000);
    assert_eq!(rows[2].draft, Err(vec![RowError::DebitAndCredit]));
}

#[test]
fn reimport_ignore_mais_achats_identiques_distincts() {
    let (rows, _) = preview_of(SAMPLE);
    let mut known = Known::default();
    assert_eq!(classify(&rows, &known), vec![Status::New; 3]);
    for row in &rows {
        known.add(row.draft.as_ref().unwrap());
    }
    assert_eq!(classify(&rows, &known), vec![Status::Duplicate; 3]);
}

#[test]
fn releve_partiel_puis_complet() {
    let (rows, _) = preview_of(SAMPLE);
    let mut known = Known::default();
    known.add(rows[0].draft.as_ref().unwrap());
    assert_eq!(
        classify(&rows, &known),
        [Status::Duplicate, Status::New, Status::New]
    );
}

#[test]
fn identifiant_externe_prioritaire() {
    let text = "id,date,libellé,montant\nA1,2026-03-01,Café,-2.50\nA2,2026-03-01,Café,-2.50\nA2,2026-03-01,Café,-2.50\n";
    let (rows, config) = preview_of(text);
    assert_eq!(config.decimal, DecimalMark::Dot);
    assert_eq!(config.date_order, DateOrder::Ymd);
    let mut known = Known::default();
    assert_eq!(
        classify(&rows, &known),
        [Status::New, Status::New, Status::Duplicate]
    );
    known.add(rows[0].draft.as_ref().unwrap());
    assert_eq!(
        classify(&rows, &known),
        [Status::Duplicate, Status::New, Status::Duplicate]
    );
}

#[test]
fn export_neutralise_les_formules() {
    for danger in ["=1+1", "+33", "-2", "@SUM", "\tx", "  =1+1", "\u{ff1d}1"] {
        let mut out = String::new();
        csv::write_text(&mut out, danger, ';');
        assert!(
            out.trim_start_matches('"').starts_with('\''),
            "{danger:?} -> {out:?}"
        );
    }
    let mut out = String::new();
    csv::write_text(&mut out, "Café \"du\"; port", ';');
    assert_eq!(out, "\"Café \"\"du\"\"; port\"");
}
