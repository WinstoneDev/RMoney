//! P2 à P4 · virements, budget, récurrences, trésorerie, scénarios.
use rmoney::budget::{gaps, Budget, BudgetError, Coverage, Gap};
use rmoney::date::{Date, Month};
use rmoney::ledger::*;
use rmoney::money::Currency;
use rmoney::recurrence::*;
use rmoney::reserve::Reserve;
use rmoney::scenario::*;
use rmoney::treasury::{project, Event};

fn d(s: &str) -> Date {
    Date::iso(s).unwrap()
}
fn cur(s: &str) -> Currency {
    Currency::parse(s).unwrap()
}
fn tx(id: i64, account_id: i64, on: &str, amount_minor: i64) -> Transaction {
    Transaction {
        id,
        account_id,
        booked_on: d(on),
        value_on: None,
        amount_minor,
        currency: cur("EUR"),
        label: "FICTIF".into(),
        external_id: None,
        transfer_id: None,
        refund_of: None,
        category_id: None,
    }
}

#[test]
fn calendrier() {
    assert_eq!(d("1970-01-01").days(), 0);
    assert_eq!(d("2000-03-01").days(), 11_017);
    let mut day = d("1999-12-30");
    for _ in 0..1500 {
        let next = day.add_days(1);
        assert_eq!(next.days(), day.days() + 1);
        assert_eq!(Date::iso(&next.to_string()), Some(next));
        day = next;
    }
    assert_eq!(d("2026-01-31").add_months(1), d("2026-02-28"));
    assert_eq!(d("2026-01-31").add_months(-2), d("2025-11-30"));
}

#[test]
fn virement_interne_neutre() {
    let (mut a, mut b) = (
        tx(1, 1, "2026-03-01", -50_000),
        tx(2, 2, "2026-03-02", 50_000),
    );
    assert_eq!(check_transfer(&a, &b), Ok(()));
    a.transfer_id = Some(9);
    b.transfer_id = Some(9);
    let mut budget = Budget::new(cur("EUR"));
    budget.add(&a, None).unwrap();
    budget.add(&b, None).unwrap();
    assert_eq!((budget.income, budget.expense), (0, 0));
}

#[test]
fn virements_invalides() {
    let a = tx(1, 1, "2026-03-01", -500);
    assert_eq!(
        check_transfer(&a, &tx(2, 1, "2026-03-01", 500)),
        Err(LinkError::SameAccount)
    );
    assert_eq!(
        check_transfer(&a, &tx(2, 2, "2026-03-01", -500)),
        Err(LinkError::SameSign)
    );
    assert_eq!(
        check_transfer(&a, &tx(2, 2, "2026-03-01", 499)),
        Err(LinkError::Unbalanced)
    );
    let mut usd = tx(2, 2, "2026-03-01", 540);
    usd.currency = cur("USD");
    assert_eq!(
        check_transfer(&a, &usd),
        Ok(()),
        "devises différentes : montants libres"
    );
}

#[test]
fn remboursement_reduit_la_depense() {
    let achat = tx(1, 1, "2026-03-01", -10_000);
    let mut retour = tx(2, 1, "2026-03-09", 4_000);
    assert_eq!(check_refund(&retour, &achat, 0), Ok(()));
    assert_eq!(
        check_refund(&retour, &achat, 7_000),
        Err(LinkError::RefundTooLarge)
    );
    retour.refund_of = Some(1);
    let mut b = Budget::new(cur("EUR"));
    b.add(&achat, None).unwrap();
    b.add(&retour, None).unwrap();
    assert_eq!((b.income, b.expense), (0, 6_000));
    assert_eq!(b.net(), -6_000);
}

#[test]
fn devises_jamais_additionnees() {
    let mut usd = tx(1, 1, "2026-03-01", 100);
    usd.currency = cur("USD");
    assert_eq!(
        Budget::new(cur("EUR")).add(&usd, None),
        Err(BudgetError::Currency)
    );
}

#[test]
fn categorie_de_depense_nette() {
    let mut b = Budget::new(cur("EUR"));
    let mut avoir = tx(1, 1, "2026-03-01", 500);
    avoir.category_id = Some(3);
    b.add(&avoir, Some(Kind::Expense)).unwrap();
    assert_eq!((b.income, b.expense), (0, -500));
    assert_eq!(b.by_category[&Some(3)], 500);
}

#[test]
fn mois_incomplet_explicite() {
    let month = Month::iso("2026-03").unwrap();
    let c = |since, until: Option<&str>| Coverage {
        account: "Courant".into(),
        since: d(since),
        until: until.map(d),
    };
    let ok = [c("2026-01-01", Some("2026-03-30"))];
    assert_eq!(gaps(month, d("2026-04-02"), &ok), vec![]);
    assert_eq!(
        gaps(month, d("2026-03-15"), &ok),
        vec![Gap::Ongoing(d("2026-03-15"))]
    );
    assert_eq!(
        gaps(
            month,
            d("2026-05-01"),
            &[c("2026-03-10", Some("2026-03-12"))]
        ),
        vec![
            Gap::StartsLate("Courant".into(), d("2026-03-10")),
            Gap::EndsEarly("Courant".into(), Some(d("2026-03-12")))
        ]
    );
    assert_eq!(gaps(month, d("2026-05-01"), &[]), vec![Gap::NoData]);
}

fn seen(on: &str, amount: i64) -> Seen {
    Seen {
        account_id: 1,
        merchant: "STREAMING".into(),
        on: d(on),
        amount_minor: amount,
    }
}

#[test]
fn recurrence_detectee_puis_resiliee() {
    let ops = [
        seen("2026-01-05", -999),
        seen("2026-02-05", -999),
        seen("2026-03-06", -1199),
    ];
    let found = detect(&ops, d("2026-03-20"));
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].period, found[0].amount_minor, found[0].count),
        (Period::Monthly, -1199, 3)
    );
    assert!(
        detect(&ops[..2], d("2026-02-20")).is_empty(),
        "deux mois ne suffisent pas"
    );
    assert!(detect(&ops, d("2026-09-01")).is_empty(), "série éteinte");

    let mut r = Recurrence {
        period: Period::Monthly,
        amount_minor: -1199,
        anchor: d("2026-03-06"),
        ended_on: None,
    };
    let seen = [d("2026-03-06")];
    let next = r.upcoming(&seen, d("2026-03-20"), d("2026-06-30"));
    assert_eq!(
        next.iter().map(|e| e.on).collect::<Vec<_>>(),
        [d("2026-04-06"), d("2026-05-06"), d("2026-06-06")]
    );
    r.ended_on = Some(d("2026-05-01"));
    assert_eq!(r.upcoming(&seen, d("2026-03-20"), d("2026-06-30")).len(), 1);
    r.ended_on = Some(d("2026-03-20"));
    assert!(r
        .upcoming(&seen, d("2026-03-20"), d("2026-06-30"))
        .is_empty());
}

#[test]
fn echeance_en_retard_ou_deja_passee() {
    let r = Recurrence {
        period: Period::Monthly,
        amount_minor: -500,
        anchor: d("2026-01-31"),
        ended_on: None,
    };
    let late = r.upcoming(&[], d("2026-03-03"), d("2026-03-31"));
    assert_eq!((late[0].on, late[0].late), (d("2026-02-28"), true));
    assert_eq!(late[1].on, d("2026-03-31"));
    // Prélevée deux jours en avance : pas comptée deux fois.
    let r2 = r.upcoming(&[d("2026-03-29")], d("2026-03-30"), d("2026-03-31"));
    assert!(r2.is_empty());
}

#[test]
fn deux_abonnements_chez_le_meme_marchand() {
    let mut ops = Vec::new();
    for m in ["01", "02", "03"] {
        ops.push(seen(&format!("2026-{m}-05"), -500));
        ops.push(seen(&format!("2026-{m}-20"), -2000));
    }
    assert_eq!(detect(&ops, d("2026-03-25")).len(), 2);
}

#[test]
fn reserve_annuelle() {
    let r = Reserve {
        target_minor: 60_000,
        saved_minor: 9_999,
        due_on: Some(d("2025-09-15")),
        yearly: true,
    };
    let p = r.plan(d("2026-03-20"));
    assert_eq!(p.due_on, Some(d("2026-09-15")));
    assert_eq!(p.monthly_minor, 8_334, "arrondi au centime supérieur");
    let once = Reserve { yearly: false, ..r };
    assert!(once.plan(d("2026-03-20")).overdue);
    let open = Reserve { due_on: None, ..r };
    assert_eq!(open.plan(d("2026-03-20")).monthly_minor, 0);
}

#[test]
fn tresorerie_point_bas() {
    let e = |on: &str, amount_minor| Event {
        on: d(on),
        amount_minor,
    };
    let p = project(
        d("2026-03-20"),
        1_000,
        &[e("2026-04-02", 5_000), e("2026-04-01", -1_500)],
    )
    .unwrap();
    assert_eq!(p.lowest, (d("2026-04-01"), -500));
    assert_eq!(p.points.last(), Some(&(d("2026-04-02"), 4_500)));
    assert!(project(d("2026-03-20"), i64::MAX, &[e("2026-04-02", 1)]).is_none());
}

fn plan(currency: &str, rate: Option<Rate>) -> Scenario {
    Scenario {
        currency: cur(currency),
        salary: 300_000,
        bonus_yearly: 120_000,
        other_income: 0,
        housing: 100_000,
        living: 80_000,
        setup_cost: 50_000,
        car_monthly: 20_000,
        car_target: 100_000,
        rate,
    }
}

#[test]
fn scenario_sans_taux_implicite() {
    let eur = cur("EUR");
    assert_eq!(
        plan("CHF", None).outcome(eur, 12, 0),
        Err(ScenarioError::MissingRate)
    );
    let o = plan("EUR", None).outcome(eur, 12, 0).unwrap();
    assert_eq!(o.monthly_net, 120_000);
    assert_eq!((o.car_saved, o.car_month), (100_000, Some(5)));
    assert_eq!(o.available, 12 * 120_000 + 120_000 - 50_000 - 100_000);
    assert_eq!(o.available_base, o.available);
}

#[test]
fn scenario_sensibilite_change() {
    let eur = cur("EUR");
    let rate = Rate {
        nano: parse_rate("1,05").unwrap(),
        on: d("2026-03-01"),
    };
    let s = plan("CHF", Some(rate));
    let mid = s.outcome(eur, 12, 0).unwrap();
    assert_eq!(mid.available_base, 1_480_500);
    assert_eq!(s.outcome(eur, 12, -1000).unwrap().available_base, 1_332_450);
    // Yen sans décimale vers euro à deux décimales.
    let jpy = Rate {
        nano: parse_rate("0.006").unwrap(),
        on: d("2026-03-01"),
    };
    assert_eq!(convert(1_000, cur("JPY"), eur, jpy.nano), Some(600));
    assert_eq!(
        convert(-1, eur, eur, 500_000_000),
        Some(-1),
        "demi-centime vers l’extérieur"
    );
    for bad in ["0", "-1", "", "abc", "1,2,3", "1.0000000001"] {
        assert!(parse_rate(bad).is_none(), "{bad}");
    }
}
