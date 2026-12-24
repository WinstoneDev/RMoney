use rmoney::*;
#[test]
fn scenario_0() {
    assert!(totals(&[100, -120]).unwrap() == (100, 120, -20));
}
#[test]
fn scenario_1() {
    assert!(totals(&[i64::MAX, 1]).is_err());
}
#[test]
fn scenario_2() {
    assert!(totals(&[i64::MIN]).is_err());
}
#[test]
fn scenario_3() {
    assert!(totals(&[]).unwrap() == (0, 0, 0));
}
#[test]
fn scenario_4() {
    assert!(run(&[]).is_err());
}
