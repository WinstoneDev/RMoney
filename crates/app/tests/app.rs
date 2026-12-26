//! Parcours complets par l'interface de commandes, comme le fait la fenêtre.
use rmoney_app::{App, Files, Store};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const TODAY: &str = "2026-04-10";
const PASS: &str = "phrase fictive de test";

/// Adaptateur de test : remplace les boîtes de dialogue natives.
#[derive(Clone, Default)]
struct FakeFiles(Arc<Mutex<Option<PathBuf>>>);
impl Files for FakeFiles {
    fn save(&mut self, _: &str) -> Option<PathBuf> {
        self.0.lock().unwrap().clone()
    }
    fn open(&mut self) -> Option<PathBuf> {
        self.0.lock().unwrap().clone()
    }
}

struct Bench {
    app: App,
    files: FakeFiles,
}

fn open(dir: &Path) -> Bench {
    let files = FakeFiles::default();
    // Facteur scrypt réduit : seulement pour la vitesse des tests.
    let store = Store::open(dir.to_path_buf(), 4).unwrap();
    Bench {
        app: App::new(store, Box::new(files.clone())),
        files,
    }
}

impl Bench {
    fn send(&mut self, mut v: Value) -> Result<Value, Value> {
        if v.get("today").is_none() {
            v["today"] = TODAY.into();
        }
        let (ok, body) = self.app.handle(v.to_string().as_bytes());
        let body = serde_json::from_slice(&body).unwrap();
        if ok {
            Ok(body)
        } else {
            Err(body)
        }
    }
    fn ok(&mut self, v: Value) -> Value {
        let label = v.to_string();
        self.send(v).unwrap_or_else(|e| panic!("{label} -> {e}"))
    }
    fn refused(&mut self, v: Value) -> String {
        let label = v.to_string();
        let e = self.send(v).expect_err(&label);
        assert_eq!(e["code"], "refused", "{label} -> {e}");
        e["message"].as_str().unwrap().to_string()
    }
    fn account(&mut self, name: &str, currency: &str) -> i64 {
        self.ok(
            json!({"cmd":"account_save","id":null,"name":name,"currency":currency,
            "opening":"100,00","opening_on":"2026-01-01"}),
        )["id"]
            .as_i64()
            .unwrap()
    }
    fn op(&mut self, account: i64, on: &str, amount: &str, label: &str) -> i64 {
        self.ok(
            json!({"cmd":"operation_save","id":null,"account_id":account,"booked_on":on,
            "value_on":null,"amount":amount,"label":label,"category_id":null}),
        )["id"]
            .as_i64()
            .unwrap()
    }
    fn load(&mut self, csv: &str) -> Value {
        let (ok, body) = self.app.handle_file("releve.csv", csv.as_bytes());
        assert!(ok, "{}", String::from_utf8_lossy(&body));
        serde_json::from_slice::<Value>(&body).unwrap()["config"].clone()
    }
    fn import(&mut self, account: i64, csv: &str) -> Result<Value, Value> {
        let config = self.load(csv);
        self.send(json!({"cmd":"import_commit","account_id":account,"config":config}))
    }
    fn budget(&mut self, month: &str) -> Value {
        self.ok(json!({"cmd":"budget","month":month,"currency":"EUR"}))
    }
    fn count(&mut self) -> i64 {
        self.ok(json!({"cmd":"operations"}))["count"]
            .as_i64()
            .unwrap()
    }
    fn balance(&mut self) -> String {
        self.ok(json!({"cmd":"state"}))["accounts"][0]["balance"]
            .as_str()
            .unwrap()
            .to_string()
    }
}

const CSV: &str = "Date;Libellé;Montant\n05/03/2026;CAFÉ;-2,50\n05/03/2026;CAFÉ;-2,50\n06/03/2026;PAIE;1\u{a0}000,00\n";

#[test]
fn import_puis_reimport_puis_annulation() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    assert_eq!(b.import(a, CSV).unwrap()["imported"], 3);
    assert_eq!(b.balance(), "1095.00");

    let config = b.load(CSV);
    let p = b.ok(json!({"cmd":"import_preview","account_id":a,"config":config}));
    assert_eq!((&p["new"], &p["duplicate"]), (&json!(0), &json!(3)));
    b.refused(json!({"cmd":"import_commit","account_id":a,"config":config}));
    assert_eq!(b.count(), 3);

    // Doublon imposé explicitement pour une ligne.
    b.ok(json!({"cmd":"import_commit","account_id":a,"config":config,"force":[2]}));
    assert_eq!(b.count(), 4);
    let imports = b.ok(json!({"cmd":"imports"}));
    b.ok(json!({"cmd":"import_undo","id":imports[0]["id"]}));
    assert_eq!(b.count(), 3);
}

#[test]
fn reimport_reconnu_apres_correction_de_l_operation() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    b.import(a, CSV).unwrap();
    let op = b.ok(json!({"cmd":"operations","search":"paie"}))["items"][0].clone();
    b.ok(
        json!({"cmd":"operation_save","id":op["id"],"account_id":a,"booked_on":"2026-03-30",
        "value_on":null,"amount":"1000","label":"Salaire de mars","category_id":null}),
    );
    let config = b.load(CSV);
    let p = b.ok(json!({"cmd":"import_preview","account_id":a,"config":config}));
    assert_eq!(p["duplicate"], 3);
}

#[test]
fn erreurs_bloquent_sauf_accord_explicite() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    let csv = "Date;Libellé;Montant\n31/02/2026;X;-1,00\n01/03/2026;OK;-1,00\n";
    let e = b.import(a, csv).unwrap_err();
    assert!(e["message"].as_str().unwrap().contains("1 ligne"));
    assert_eq!(b.count(), 0, "aucune écriture partielle");
    let config = b.load(csv);
    b.ok(json!({"cmd":"import_commit","account_id":a,"config":config,"skip_errors":true}));
    assert_eq!(b.count(), 1);
}

#[test]
fn identifiants_externes_et_doublon_impose() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    let csv = "id;date;libellé;montant\nA1;01/03/2026;Café;-2,50\nA2;01/03/2026;Café;-2,50\n";
    assert_eq!(b.import(a, csv).unwrap()["imported"], 2);
    let config = b.load(csv);
    b.ok(json!({"cmd":"import_commit","account_id":a,"config":config,"force":[2]}));
    assert_eq!(b.count(), 3);
}

#[test]
fn virement_neutre_et_liens_proteges() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let (a, l) = (b.account("Courant", "EUR"), b.account("Livret", "EUR"));
    let x = b.op(a, "2026-03-05", "-300", "VERS LIVRET");
    let y = b.op(l, "2026-03-06", "300", "DEPUIS COURANT");
    assert_eq!(b.budget("2026-03")["expense"], "300.00");
    let found = b.ok(json!({"cmd":"transfer_candidates","id":x}));
    assert_eq!(found[0]["id"], y);
    b.ok(json!({"cmd":"transfer_link","a":x,"b":y}));
    let m = b.budget("2026-03");
    assert_eq!(
        (&m["income"], &m["expense"]),
        (&json!("0.00"), &json!("0.00"))
    );
    b.refused(
        json!({"cmd":"operation_save","id":x,"account_id":a,"booked_on":"2026-03-05",
        "value_on":null,"amount":"-299","label":"V","category_id":null}),
    );
    // Supprimer une jambe délie l'autre, qui redevient une entrée visible.
    b.ok(json!({"cmd":"operation_delete","id":x}));
    assert_eq!(b.budget("2026-03")["income"], "300.00");

    b.ok(json!({"cmd":"transfer_create","from":a,"to":l,"on":"2026-03-10","amount":"50","label":"V"}));
    assert_eq!(b.budget("2026-03")["income"], "300.00");
    let chf = b.account("Suisse", "CHF");
    b.refused(json!({"cmd":"transfer_create","from":a,"to":chf,"on":"2026-03-10","amount":"50","label":"V"}));
    b.ok(json!({"cmd":"transfer_create","from":a,"to":chf,"on":"2026-03-10","amount":"50","received":"47","label":"V"}));
}

#[test]
fn remboursement_et_date_de_valeur() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    let buy = b.op(a, "2026-03-05", "-80", "CHAUSSURES");
    let back = b.op(a, "2026-03-15", "30", "AVOIR");
    let found = b.ok(json!({"cmd":"refund_candidates","id":back}));
    assert_eq!(found[0]["id"], buy);
    b.ok(json!({"cmd":"refund_link","id":back,"purchase":buy}));
    let m = b.budget("2026-03");
    assert_eq!(
        (&m["income"], &m["expense"]),
        (&json!("0.00"), &json!("50.00"))
    );
    let again = b.op(a, "2026-03-16", "60", "AVOIR 2");
    b.refused(json!({"cmd":"refund_link","id":again,"purchase":buy}));

    b.ok(
        json!({"cmd":"operation_save","id":null,"account_id":a,"booked_on":"2026-02-27",
        "value_on":"2026-03-02","amount":"-10","label":"DECALE","category_id":null}),
    );
    assert_eq!(b.budget("2026-02")["expense"], "10.00");
    b.ok(json!({"cmd":"setting","key":"basis","value":"value"}));
    assert_eq!(b.budget("2026-02")["expense"], "0.00");
    let march = b.ok(json!({"cmd":"operations","month":"2026-03","search":"decale"}));
    assert_eq!(march["count"], 1);
}

#[test]
fn mises_a_jour_actives_et_desactivables() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let updates = |b: &mut Bench| b.ok(json!({"cmd":"state"}))["settings"]["updates"].clone();
    assert_eq!(updates(&mut b), "on");
    b.ok(json!({"cmd":"setting","key":"updates","value":"off"}));
    assert_eq!(updates(&mut b), "off");
    b.refused(json!({"cmd":"setting","key":"updates","value":"peut-être"}));
}

#[test]
fn rapprochement_signale_l_ecart() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    b.op(a, "2026-03-05", "-20", "A");
    // Antérieure à l'ouverture : déjà dans le solde initial.
    b.op(a, "2025-12-31", "-999", "AVANT");
    b.ok(json!({"cmd":"statement_save","account_id":a,"on":"2026-03-31","balance":"80,00"}));
    let s = |b: &mut Bench| b.ok(json!({"cmd":"state"}))["accounts"][0]["statements"][0].clone();
    assert_eq!(s(&mut b)["balanced"], true);
    b.op(a, "2026-03-20", "-5", "OUBLI");
    assert_eq!(
        (&s(&mut b)["balanced"], &s(&mut b)["gap"]),
        (&json!(false), &json!("5.00"))
    );
}

#[test]
fn devises_separees_partout() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let (e, u) = (b.account("Euro", "EUR"), b.account("Dollar", "USD"));
    b.op(e, "2026-03-05", "-10", "X");
    b.op(u, "2026-03-05", "-10", "Y");
    assert_eq!(b.budget("2026-03")["expense"], "10.00");
    let list = b.ok(json!({"cmd":"operations"}));
    assert_eq!(list["totals"].as_array().unwrap().len(), 2);
}

fn month_of_streaming(b: &mut Bench, a: i64) {
    for on in ["2026-01-05", "2026-02-05", "2026-03-05", "2026-04-05"] {
        b.op(a, on, "-9,99", "PRLV STREAMING 8841");
    }
}

#[test]
fn recurrence_confirmee_puis_resiliee() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    month_of_streaming(&mut b, a);
    let r = b.ok(json!({"cmd":"recurrences"}));
    let c = r["candidates"][0].clone();
    assert_eq!(
        (&c["merchant"], &c["count"]),
        (&json!("STREAMING"), &json!(4))
    );
    let events = |b: &mut Bench| {
        b.ok(json!({"cmd":"treasury","currency":"EUR","months":3}))["events"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(
        events(&mut b),
        0,
        "une détection non confirmée n'est pas prévue"
    );
    b.ok(
        json!({"cmd":"recurrence_save","id":null,"account_id":a,"merchant":c["merchant"],
        "label":"Streaming","amount":c["amount"],"period":c["period"],"anchor":c["last_on"]}),
    );
    assert_eq!(events(&mut b), 3);
    let r = b.ok(json!({"cmd":"recurrences"}));
    assert!(r["candidates"].as_array().unwrap().is_empty());
    assert_eq!(r["confirmed"][0]["next_on"], "2026-05-05");
    b.ok(json!({"cmd":"recurrence_end","id":r["confirmed"][0]["id"],"on":"2026-05-20"}));
    assert_eq!(events(&mut b), 1);
    b.ok(json!({"cmd":"recurrence_end","id":r["confirmed"][0]["id"],"on":TODAY}));
    assert_eq!(events(&mut b), 0);
}

#[test]
fn enveloppes_et_tresorerie_sans_double_compte() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    month_of_streaming(&mut b, a);
    let state = b.ok(json!({"cmd":"state"}));
    let id = |n: &str| {
        let all = state["categories"].as_array().unwrap();
        all.iter().find(|c| c["name"] == n).unwrap()["id"].clone()
    };
    let subs = id("Abonnements");
    assert_eq!(
        b.ok(json!({"cmd":"rule_save","pattern":"streaming","category_id":subs}))["applied"],
        4
    );
    b.ok(json!({"cmd":"envelope_set","category_id":subs,"currency":"EUR","month":"2026-03","amount":"15"}));
    let line = |v: &Value| {
        let all = v["categories"].as_array().unwrap();
        all.iter().find(|c| c["id"] == subs).unwrap().clone()
    };
    assert_eq!(line(&b.budget("2026-03"))["left"], "5.01");
    assert_eq!(line(&b.budget("2026-02"))["envelope"], Value::Null);
    b.refused(json!({"cmd":"envelope_set","category_id":id("Revenus"),"currency":"EUR","month":"2026-03","amount":"15"}));

    b.ok(
        json!({"cmd":"recurrence_save","id":null,"account_id":a,"merchant":"STREAMING",
        "label":"Streaming","amount":"-9.99","period":"monthly","anchor":"2026-04-05"}),
    );
    let t = b.ok(json!({"cmd":"treasury","currency":"EUR","months":2,"envelopes":true}));
    let got: Vec<_> = t["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["on"].as_str().unwrap(), e["amount"].as_str().unwrap()))
        .collect();
    assert_eq!(
        got,
        [
            ("2026-04-30", "-5.01"),
            ("2026-05-05", "-9.99"),
            ("2026-05-31", "-5.01"),
            ("2026-06-05", "-9.99"),
        ]
    );
    assert_eq!(t["balance"], "60.04");
}

#[test]
fn mois_incomplet_mentionne() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    b.op(a, "2026-03-10", "-1", "X");
    let m = b.budget("2026-03");
    assert!(m["gaps"][0].as_str().unwrap().contains("10/03/2026"));
    b.ok(json!({"cmd":"statement_save","account_id":a,"on":"2026-03-31","balance":"99"}));
    assert_eq!(b.budget("2026-03")["gaps"], json!([]));
    assert!(b.budget("2026-04")["gaps"][0]
        .as_str()
        .unwrap()
        .contains("en cours"));
}

#[test]
fn scenario_exige_un_taux_date() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let s = |rate: Value, on: Value| {
        json!({"cmd":"scenario_save","id":null,"name":"Mobilité","currency":"CHF","base":"EUR",
        "salary":"5000","bonus_yearly":"","other_income":"","housing":"1500","living":"1500",
        "setup_cost":"","car_monthly":"","car_target":"","rate":rate,"rate_on":on,"notes":""})
    };
    b.refused(s(json!("1,05"), json!(null)));
    b.refused(s(json!("1,05"), json!("2027-01-01")));
    b.ok(s(json!(null), json!(null)));
    b.ok(s(json!("1,05"), json!("2026-04-01")));
    let compare = |b: &mut Bench, base: &str| {
        b.ok(json!({"cmd":"scenarios","base":base,"months":12,"shock":10}))["items"].clone()
    };
    let r = compare(&mut b, "EUR");
    assert!(r[0]["result"]["error"].as_str().unwrap().contains("taux"));
    let o = &r[1]["result"];
    assert_eq!(
        (&o["available_base"], &o["low"], &o["high"]),
        (&json!("25200.00"), &json!("22680.00"), &json!("27720.00"))
    );
    assert_eq!(r[1]["rate_on"], "2026-04-01");
    // Un taux vers l'euro n'est pas réutilisé vers le dollar.
    assert!(compare(&mut b, "USD")[1]["result"]["error"].is_string());
}

#[test]
fn coffre_cycle_complet() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    b.op(a, "2026-03-05", "-10", "SECRETDIVULGUE");
    b.refused(json!({"cmd":"vault_enable","passphrase":"court"}));
    // Une ancienne copie en clair ne doit pas survivre au chiffrement.
    fs::write(
        dir.path().join("rmoney-avant-restauration.db"),
        b"SECRETDIVULGUE",
    )
    .unwrap();
    b.ok(json!({"cmd":"vault_enable","passphrase":PASS}));
    b.op(a, "2026-03-06", "-10", "SECRETDIVULGUE DEUX");
    for f in fs::read_dir(dir.path()).unwrap() {
        let path = f.unwrap().path();
        if path.extension().is_some_and(|e| e == "verrou") {
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        assert!(
            !bytes.windows(14).any(|w| w == b"SECRETDIVULGUE"),
            "{path:?}"
        );
    }
    b.ok(json!({"cmd":"lock"}));
    assert_eq!(
        b.send(json!({"cmd":"operations"})).unwrap_err()["code"],
        "locked"
    );
    assert_eq!(b.ok(json!({"cmd":"state"}))["accounts"], Value::Null);
    drop(b);

    let mut b = open(dir.path());
    assert_eq!(
        b.send(json!({"cmd":"unlock","passphrase":"mauvaise phrase"}))
            .unwrap_err()["code"],
        "passphrase"
    );
    b.ok(json!({"cmd":"unlock","passphrase":PASS}));
    assert_eq!(b.count(), 2);
    b.ok(json!({"cmd":"vault_change","current":PASS,"passphrase":"une autre phrase"}));
    assert_eq!(
        b.send(json!({"cmd":"vault_disable","passphrase":PASS}))
            .unwrap_err()["code"],
        "passphrase"
    );
    b.ok(json!({"cmd":"vault_disable","passphrase":"une autre phrase"}));
    drop(b);
    let mut b = open(dir.path());
    assert_eq!(b.ok(json!({"cmd":"state"}))["mode"], "plain");
    assert_eq!(b.count(), 2);
}

#[test]
fn coffre_echec_d_ecriture_ne_ment_pas() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    b.ok(json!({"cmd":"vault_enable","passphrase":PASS}));
    // Le fichier temporaire ne peut pas être créé : l'écriture échoue.
    let block = dir.path().join("rmoney.age.partiel");
    fs::create_dir(&block).unwrap();
    let r = b.send(
        json!({"cmd":"operation_save","id":null,"account_id":a,"booked_on":TODAY,
        "value_on":null,"amount":"-1","label":"PERDUE","category_id":null}),
    );
    assert_eq!(r.unwrap_err()["code"], "io");
    assert_eq!(b.count(), 0, "la mémoire revient à l'état du disque");
    fs::remove_dir(&block).unwrap();
    b.op(a, TODAY, "-1", "OK");
    assert_eq!(b.count(), 1);
}

#[test]
fn sauvegarde_et_restauration_sur_profil_vide() {
    let (d1, d2, out) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let file = out.path().join("copie.age");
    let mut b = open(d1.path());
    let a = b.account("Courant", "EUR");
    b.import(a, CSV).unwrap();
    *b.files.0.lock().unwrap() = Some(file.clone());
    b.ok(json!({"cmd":"backup","passphrase":PASS}));

    let mut e = open(d2.path());
    assert_eq!(
        e.ok(json!({"cmd":"restore","passphrase":PASS}))["cancelled"],
        true
    );
    *e.files.0.lock().unwrap() = Some(file.clone());
    assert_eq!(
        e.send(json!({"cmd":"restore","passphrase":"mauvaise phrase"}))
            .unwrap_err()["code"],
        "passphrase"
    );
    assert_eq!(e.count(), 0);
    e.ok(json!({"cmd":"restore","passphrase":PASS}));
    assert_eq!(e.count(), 3);
    assert_eq!(e.balance(), "1095.00");
    drop(e);
    assert_eq!(open(d2.path()).count(), 3, "la restauration est durable");

    // Copie interrompue ou altérée : refusée sans toucher aux données.
    let full = fs::read(&file).unwrap();
    for bytes in [
        &full[..full.len() / 2],
        &full[..full.len() - 1],
        &full[..10],
        b"",
    ] {
        fs::write(&file, bytes).unwrap();
        b.send(json!({"cmd":"restore","passphrase":PASS}))
            .unwrap_err();
        assert_eq!(b.count(), 3);
    }
}

#[test]
fn sauvegarde_interrompue_conserve_la_precedente() {
    let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = out.path().join("copie.age");
    let mut b = open(dir.path());
    b.account("Courant", "EUR");
    *b.files.0.lock().unwrap() = Some(file.clone());
    b.ok(json!({"cmd":"backup","passphrase":PASS}));
    let before = fs::read(&file).unwrap();
    fs::create_dir(out.path().join("copie.age.partiel")).unwrap();
    assert_eq!(
        b.send(json!({"cmd":"backup","passphrase":PASS}))
            .unwrap_err()["code"],
        "io"
    );
    assert_eq!(fs::read(&file).unwrap(), before);
    *b.files.0.lock().unwrap() = Some(dir.path().join("rmoney.db"));
    b.refused(json!({"cmd":"backup","passphrase":PASS}));
}

#[test]
fn export_csv_sans_formule_et_relisible() {
    let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = out.path().join("export.csv");
    let mut b = open(dir.path());
    let a = b.account("=compte()", "EUR");
    b.op(
        a,
        "2026-03-05",
        "-12,50",
        "=HYPERLINK(\"http://exemple.invalid\")",
    );
    b.op(a, "2026-03-06", "7", "Café; noir");
    *b.files.0.lock().unwrap() = Some(file.clone());
    b.ok(json!({"cmd":"export_csv"}));
    let csv = fs::read_to_string(&file).unwrap();
    assert!(csv.starts_with('\u{feff}'));
    assert!(csv.contains(";'=compte();EUR;\"'=HYPERLINK(\"\"http"));
    assert!(csv.contains(";-12,50;"));
    let c = b.account("Copie", "EUR");
    assert_eq!(b.import(c, &csv).unwrap()["imported"], 2);
}

#[test]
fn seconde_instance_refusee() {
    let dir = tempfile::tempdir().unwrap();
    let _b = open(dir.path());
    assert!(Store::open(dir.path().to_path_buf(), 4).is_err());
}

#[test]
fn commandes_invalides_sans_panique() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    for body in [
        "",
        "{}",
        "[]",
        r#"{"cmd":"inconnue","today":"2026-01-01"}"#,
        r#"{"cmd":"state","today":"hier"}"#,
    ] {
        assert!(!b.app.handle(body.as_bytes()).0, "{body}");
    }
    b.refused(
        json!({"cmd":"import_preview","account_id":1,"config":{"separator":";","first_row":0,
        "date_order":"dmy","decimal":"comma","date":0,"label":1,"amount":2}}),
    );
}

#[test]
fn demonstration_coherente_toute_l_annee() {
    for today in ["2026-01-01", "2026-02-28", "2026-08-31", "2026-12-24"] {
        let mut b = Bench {
            app: App::demo(Box::new(FakeFiles::default()), today).unwrap(),
            files: FakeFiles::default(),
        };
        let r = b.ok(json!({"cmd":"recurrences","today":today}));
        assert!(!r["confirmed"].as_array().unwrap().is_empty(), "{today}");
        assert!(!r["candidates"].as_array().unwrap().is_empty(), "{today}");
        assert_eq!(b.ok(json!({"cmd":"state","today":today}))["mode"], "demo");
    }
}

#[test]
fn moyenne_realisee_coherente_au_centime() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    for m in ["01", "02", "03"] {
        b.op(a, &format!("2026-{m}-05"), "100", "PAIE");
    }
    b.op(a, "2026-01-06", "-0,02", "FRAIS");
    b.ok(json!({"cmd":"statement_save","account_id":a,"on":"2026-03-31","balance":"0"}));
    let r =
        b.ok(json!({"cmd":"scenarios","base":"EUR","months":12,"shock":10}))["realized"].clone();
    // 0,02 / 3 s'arrondit à 0,01 ; le net affiché doit rester la différence.
    assert_eq!(
        (&r["income"], &r["expense"], &r["net"]),
        (&json!("100.00"), &json!("0.01"), &json!("99.99"))
    );
}

const COURANT: &str = "Date;Libellé;Montant\n\
    05/03/2026;VIR Virement depuis Banque M EXEMPLE ALIX;-80,00\n\
    05/03/2026;VIR INST EXEMPLE ALIX vers autre banque;-80,00\n\
    06/03/2026;VIR Virement depuis Livret M EXEMPLE ALIX;30,00\n\
    06/03/2026;VIR INST CAMILLE FICTIF;30,00\n\
    07/03/2026;CB ALIX FLEURS;-15,00\n";
const LIVRET: &str = "Date;Libellé;Montant\n\
    06/03/2026;VIR Virement depuis Banque EXEMPLE ALIX;80,00\n\
    06/03/2026;VIR Virement depuis Livret M EXEMPLE ALIX;-30,00\n\
    07/03/2026;VIR ALIX;15,00\n\
    20/03/2026;VIR Virement depuis Banque EXEMPLE ALIX;80,00\n";

#[test]
fn import_relie_les_virements_entre_comptes() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let (a, l) = (b.account("Courant", "EUR"), b.account("Livret", "EUR"));
    assert_eq!(b.import(a, COURANT).unwrap()["linked"], 0);
    assert_eq!(b.import(l, LIVRET).unwrap()["linked"], 2);

    let linked = b.ok(json!({"cmd":"operations","category":"transfer"}));
    let labels: Vec<_> = linked["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["label"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(labels.len(), 4);
    // Ni le tiers de même montant, ni l'achat par carte, ni la date éloignée.
    assert!(!labels
        .iter()
        .any(|l| l.contains("CAMILLE") || l.contains("autre banque") || l.contains("FLEURS")));
    // Restent 80 + 15 en dépenses, 30 + 15 + 80 en entrées.
    let m = b.budget("2026-03");
    assert_eq!(
        (&m["expense"], &m["income"]),
        (&json!("95.00"), &json!("125.00"))
    );
}

#[test]
fn detection_a_la_demande_et_choix_ambigu_laisse_a_l_utilisateur() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let (a, l) = (b.account("Courant", "EUR"), b.account("Livret", "EUR"));
    b.op(a, "2026-03-05", "-40", "VIR EPARGNE ALIX");
    b.op(l, "2026-03-05", "40", "VIR EPARGNE ALIX");
    assert_eq!(b.ok(json!({"cmd":"transfer_detect"}))["linked"], 1);
    assert_eq!(b.ok(json!({"cmd":"transfer_detect"}))["linked"], 0);

    let autre = b.account("Livret B", "EUR");
    b.op(a, "2026-03-08", "-60", "VIR EPARGNE ALIX");
    b.op(l, "2026-03-08", "60", "VIR EPARGNE ALIX");
    b.op(autre, "2026-03-08", "60", "VIR EPARGNE ALIX");
    assert_eq!(b.ok(json!({"cmd":"transfer_detect"}))["linked"], 0);
}

#[test]
fn categorie_virement_entre_comptes_hors_budget() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    let state = b.ok(json!({"cmd":"state"}));
    let category = state["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "transfer")
        .expect("catégorie présente")["id"]
        .clone();
    let id = b.op(a, "2026-03-05", "-500", "VIR VERS LIVRET NON SUIVI");
    b.op(a, "2026-03-06", "-20", "CB MARCHE");
    b.ok(json!({"cmd":"operation_save","id":id,"account_id":a,"booked_on":"2026-03-05",
        "value_on":null,"amount":"-500","label":"VIR VERS LIVRET NON SUIVI","category_id":category}));
    let m = b.budget("2026-03");
    assert_eq!(
        (&m["expense"], &m["income"]),
        (&json!("20.00"), &json!("0.00"))
    );
    b.refused(
        json!({"cmd":"envelope_set","category_id":category,"currency":"EUR",
        "month":"2026-03","amount":"10"}),
    );
}

#[test]
fn la_liste_des_operations_est_complete() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = open(dir.path());
    let a = b.account("Courant", "EUR");
    let mut csv = String::from("Date;Libellé;Montant\n");
    for i in 0..350 {
        csv.push_str(&format!("05/03/2026;ACHAT FICTIF {i};-1,00\n"));
    }
    b.import(a, &csv).unwrap();
    let list = b.ok(json!({"cmd":"operations"}));
    assert_eq!(list["count"], 350);
    assert_eq!(list["items"].as_array().unwrap().len(), 350);
}
