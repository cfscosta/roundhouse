//! The native half of `emit_and_run::after_rollback`.

use super::after_rollback_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_rolled_back_record_runs_its_after_rollback_natively() {
    let run = app()
        .without_rbs("Spinel roots a splat-sent writer's element, an expression, for the handle-held `@body` the RBS seeds, and the C does not build; remove once matz/spinel#16361 is merged")
        .run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("after_rollback passed"), "{}", run.stdout);
}
