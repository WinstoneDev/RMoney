//! Mesures de docs/RECETTE.md : `cargo run --release -p rmoney-app --example mesures`.
//! Données synthétiques, dossier temporaire supprimé à la fin.
use rmoney_app::{App, Files, Store, WORK_FACTOR};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Instant;

struct NoFiles;
impl Files for NoFiles {
    fn save(&mut self, _: &str) -> Option<PathBuf> {
        None
    }
    fn open(&mut self) -> Option<PathBuf> {
        None
    }
}

const ROWS: usize = 50_000;
const RUNS: usize = 30;

fn send(app: &mut App, mut v: Value) -> Value {
    v["today"] = "2026-12-24".into();
    let (ok, body) = app.handle(v.to_string().as_bytes());
    assert!(ok, "{v} : {}", String::from_utf8_lossy(&body));
    serde_json::from_slice(&body).expect("JSON")
}

fn measure(name: &str, mut f: impl FnMut(usize)) {
    let mut ms: Vec<f64> = (0..RUNS)
        .map(|i| {
            let t = Instant::now();
            f(i);
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    let cold = ms[0];
    ms.sort_by(f64::total_cmp);
    println!(
        "{name:<34} premier {cold:8.1}  médiane {:8.1}  p95 {:8.1} ms",
        ms[RUNS / 2],
        ms[RUNS * 95 / 100]
    );
}

fn main() {
    let dir = std::env::temp_dir().join(format!("rmoney-mesures-{}", std::process::id()));
    let open = || Store::open(dir.clone(), WORK_FACTOR).expect("ouverture");
    let mut app = App::new(open(), Box::new(NoFiles));
    let account = send(
        &mut app,
        json!({"cmd":"account_save","id":null,"name":"Mesure","currency":"EUR",
        "opening":"0","opening_on":"2019-01-01"}),
    )["id"]
        .clone();
    let start = rmoney::date::Date::iso("2019-01-01").expect("date");
    let mut csv = String::from("Date;Libellé;Montant\n");
    for i in 0..ROWS {
        let on = start.add_days((i * 2900 / ROWS) as i32);
        csv.push_str(&format!(
            "{on};CB COMMERCE FICTIF {} REF {i};-{},{:02}\n",
            (b'A' + (i % 26) as u8) as char,
            i % 90 + 1,
            i % 100
        ));
    }
    println!("{ROWS} opérations, {RUNS} répétitions");
    let (_, info) = app.handle_file("m.csv", csv.as_bytes());
    let config = serde_json::from_slice::<Value>(&info).expect("JSON")["config"].clone();
    let preview = json!({"cmd":"import_preview","account_id":account,"config":config});
    measure("aperçu d'import", |_| {
        send(&mut app, preview.clone());
    });
    let t = Instant::now();
    send(
        &mut app,
        json!({"cmd":"import_commit","account_id":account,"config":config}),
    );
    println!(
        "enregistrement de l'import : {:.0} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let queries = [
        ("état", json!({"cmd":"state"})),
        (
            "liste d'un mois",
            json!({"cmd":"operations","month":"2026-11"}),
        ),
        (
            "recherche sur tout",
            json!({"cmd":"operations","search":"fictif q"}),
        ),
        (
            "budget et douze mois",
            json!({"cmd":"budget","month":"2026-11","currency":"EUR"}),
        ),
        ("récurrences", json!({"cmd":"recurrences"})),
        (
            "trésorerie douze mois",
            json!({"cmd":"treasury","currency":"EUR","months":12,"envelopes":true}),
        ),
    ];
    for (name, q) in queries {
        measure(name, |_| {
            send(&mut app, q.clone());
        });
    }
    let op = |i: usize| {
        json!({"cmd":"operation_save","id":null,"account_id":account,"booked_on":"2026-12-01",
        "value_on":null,"amount":"-1","label":format!("AJOUT {i}"),"category_id":null})
    };
    measure("écriture, fichier clair", |i| {
        send(&mut app, op(i));
    });
    send(
        &mut app,
        json!({"cmd":"vault_enable","passphrase":"phrase fictive de mesure"}),
    );
    measure("écriture, coffre chiffré", |i| {
        send(&mut app, op(i));
    });
    send(&mut app, json!({"cmd":"lock"}));
    let t = Instant::now();
    send(
        &mut app,
        json!({"cmd":"unlock","passphrase":"phrase fictive de mesure"}),
    );
    println!(
        "déverrouillage : {:.0} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let size = std::fs::metadata(dir.join("rmoney.age")).map_or(0, |m| m.len());
    println!("coffre : {:.1} Mio", size as f64 / 1_048_576.0);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
