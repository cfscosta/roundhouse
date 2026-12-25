use super::surfguard_app::{app, ASSERTIONS};

#[test]
fn surfguard_policy_runs() {
    let run = app().run_ruby(ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("surfguard policy passed"), "{}", run.stdout);
}
