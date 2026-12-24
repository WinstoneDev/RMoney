//! Jeu fictif du mode démonstration, construit par les mêmes cas d'usage.
use crate::api::App;
use crate::error::{Error, Result};
use rmoney::date::Date;
use serde_json::{json, Value};

pub fn fill(app: &mut App, today: Date) -> Result<()> {
    let start = today.month().plus(-7);
    let mut run = |v: Value| -> Result<Value> {
        let mut v = v;
        v["today"] = today.to_string().into();
        app.execute(serde_json::from_value(v).map_err(|e| Error::Refused(e.to_string()))?)
    };
    let mut account = |name: &str, cur: &str, opening: &str| -> Result<i64> {
        let r = run(
            json!({ "cmd": "account_save", "id": null, "name": name, "currency": cur,
            "opening": opening, "opening_on": start.first().to_string() }),
        )?;
        Ok(r["id"].as_i64().unwrap_or_default())
    };
    let main = account("Compte courant (fictif)", "EUR", "1840")?;
    let savings = account("Livret (fictif)", "EUR", "5200")?;
    account("Compte CHF (fictif)", "CHF", "350")?;

    for (pattern, category) in [
        ("SALAIRE", "Revenus"),
        ("LOYER", "Logement"),
        ("ELECTRICITE", "Logement"),
        ("STREAMING", "Abonnements"),
        ("MOBILE", "Abonnements"),
        ("MARCHE", "Courses"),
        ("RAIL", "Transports"),
        ("BISTROT", "Restaurants"),
        ("LIBRAIRIE", "Loisirs"),
    ] {
        let list = run(json!({ "cmd": "state" }))?;
        let id = list["categories"]
            .as_array()
            .and_then(|a| a.iter().find(|c| c["name"] == category))
            .map(|c| c["id"].clone());
        run(json!({ "cmd": "rule_save", "pattern": pattern, "category_id": id }))?;
    }

    // Montants répétables : aucune source aléatoire.
    let month_ops: &[(u32, &str, i64, i64)] = &[
        (1, "PRLV LOYER RESIDENCE FICTIVE", -76000, 0),
        (2, "CB MARCHE DES HALLES", -6840, 610),
        (3, "PRLV MOBILE EXEMPLE", -1299, 0),
        (5, "PRLV STREAMING EXEMPLE", -1199, 0),
        (6, "CB BISTROT DU PORT", -2450, 730),
        (6, "CB BISTROT DU PORT", -2450, 730),
        (9, "CB MARCHE DES HALLES", -7215, 480),
        (11, "PRLV ELECTRICITE EXEMPLE", -5890, 240),
        (13, "CB RAIL VOYAGES", -3400, 1150),
        (16, "CB MARCHE DES HALLES", -5930, 720),
        (18, "CB LIBRAIRIE DU COIN", -2190, 890),
        (21, "CB QUINCAILLERIE EXEMPLE", -1845, 1310),
        (23, "CB MARCHE DES HALLES", -6475, 390),
        (27, "VIR SALAIRE EMPLOYEUR FICTIF", 231000, 0),
    ];
    let mut csv = String::from("Date;Libellé;Montant\n");
    for m in 0..8i64 {
        let first = start.plus(m as i32).first();
        for (i, (day, label, amount, spread)) in month_ops.iter().enumerate() {
            let on = first.add_days(*day as i32 - 1);
            // Le doublon légitime garde le même montant.
            let seed = if i == 5 { 4 } else { i as i64 };
            let n = amount - spread * ((m * 3 + seed) % 5 - 2) / 2;
            if on <= today {
                csv.push_str(&format!(
                    "{on};{label};{}{}.{:02}\n",
                    if n < 0 { "-" } else { "" },
                    n.abs() / 100,
                    n.abs() % 100
                ));
            }
        }
    }
    let info = app.load_import("releve-fictif.csv", csv.as_bytes())?;
    let mut run = |v: Value| -> Result<Value> {
        let mut v = v;
        v["today"] = today.to_string().into();
        app.execute(serde_json::from_value(v).map_err(|e| Error::Refused(e.to_string()))?)
    };
    run(json!({ "cmd": "import_commit", "account_id": main, "config": info["config"] }))?;
    for m in 1..8 {
        let on = start.plus(m).first().add_days(1);
        if on <= today {
            run(
                json!({ "cmd": "transfer_create", "from": main, "to": savings,
                "on": on.to_string(), "amount": "200", "label": "Épargne mensuelle" }),
            )?;
        }
    }
    let state = run(json!({ "cmd": "state" }))?;
    for (name, amount) in [
        ("Courses", "280"),
        ("Restaurants", "60"),
        ("Transports", "50"),
        ("Loisirs", "40"),
        ("Logement", "830"),
        ("Abonnements", "30"),
    ] {
        let id = state["categories"]
            .as_array()
            .and_then(|a| a.iter().find(|c| c["name"] == name))
            .map(|c| c["id"].clone());
        run(
            json!({ "cmd": "envelope_set", "category_id": id, "currency": "EUR",
            "month": start.to_string(), "amount": amount }),
        )?;
    }
    let found = run(json!({ "cmd": "recurrences" }))?;
    for c in found["candidates"].as_array().into_iter().flatten() {
        // Une détection reste à confirmer, pour montrer le parcours.
        let merchant = c["merchant"].as_str().unwrap_or_default();
        if merchant.contains("MOBILE") || merchant.contains("MARCHE") {
            continue;
        }
        run(
            json!({ "cmd": "recurrence_save", "id": null, "account_id": c["account_id"],
            "merchant": merchant, "label": merchant, "amount": c["amount"],
            "period": c["period"], "anchor": c["last_on"], "ended_on": null, "category_id": null }),
        )?;
    }
    run(
        json!({ "cmd": "reserve_save", "id": null, "name": "Assurance habitation", "currency": "EUR",
        "target": "264", "saved": "110", "due_on": today.add_months(4).to_string(), "yearly": true }),
    )?;
    run(
        json!({ "cmd": "reserve_save", "id": null, "name": "Précaution", "currency": "EUR",
        "target": "6000", "saved": "2300", "due_on": null, "yearly": false }),
    )?;
    let base = json!({ "cmd": "scenario_save", "id": null, "base": "EUR", "bonus_yearly": "",
        "other_income": "", "setup_cost": "", "car_target": "12000", "rate": null, "rate_on": null });
    let with = |extra: Value| {
        let mut v = base.clone();
        if let (Some(v), Value::Object(e)) = (v.as_object_mut(), extra) {
            v.extend(e);
        }
        v
    };
    run(with(
        json!({ "name": "Carrière publique", "currency": "EUR", "salary": "2310",
        "bonus_yearly": "600", "housing": "760", "living": "820", "car_monthly": "250",
        "notes": "Hypothèses fictives." }),
    ))?;
    run(with(
        json!({ "name": "Mobilité internationale", "currency": "CHF", "salary": "5400",
        "housing": "1750", "living": "1900", "setup_cost": "4500", "car_monthly": "400",
        "rate": "1.05", "rate_on": today.add_days(-20).to_string(),
        "notes": "Taux et salaire fictifs, à remplacer." }),
    ))?;
    Ok(())
}
