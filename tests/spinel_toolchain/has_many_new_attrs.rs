//! The native half of `emit_and_run::has_many_new_attrs`.

use super::has_many_new_attrs_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_new_records_has_many_key_goes_through_its_writer_natively() {
    let run = app()
        .without_rbs("Spinel roots a splat-sent writer's element, an expression, for the handle-held `@body` the RBS seeds, and the C does not build; remove once matz/spinel#16361 is merged")
        .run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("new attrs passed"), "{}", run.stdout);
}
