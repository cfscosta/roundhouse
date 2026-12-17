//! The native half of `emit_and_run::after_rollback`.

use super::after_rollback_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_rolled_back_record_runs_its_after_rollback_natively() {
    let run = app()
        .without_rbs("Spinel drops every poly arm of `_rolled_back` for the general Array `_kinds_of` answers into its seeded `Array[Integer]`; remove once matz/spinel#16131 is merged")
        .run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("after_rollback passed"), "{}", run.stdout);
}
