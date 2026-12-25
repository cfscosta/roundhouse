use super::surfguard_app::{app, ASSERTIONS};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn surfguard_policy_runs_natively() {
    let run = app().run_spinel(ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("surfguard policy passed"), "{}", run.stdout);
}
