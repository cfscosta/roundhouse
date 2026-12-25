//! The native half of `emit_and_run::model_name_collision`.

use super::model_name_collision_app::{app, CHILD, FOO_BAR, SCRIPT};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn two_models_that_underscore_alike_are_both_emitted_natively() {
    let run = app(&[FOO_BAR, CHILD]).run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("model names passed"), "{}", run.stdout);
}
