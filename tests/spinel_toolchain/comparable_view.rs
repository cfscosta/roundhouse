use super::comparable_view_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn comparable_operators_run_on_spinel() {
    let run = contract::overlay().run_spinel(contract::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("comparable passed"), "{}", run.stdout);
}
