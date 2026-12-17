//! The native half of `emit_and_run::has_many_new_attrs`.

use super::has_many_new_attrs_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_new_records_has_many_key_goes_through_its_writer_natively() {
    let run = app()
        .without_rbs("Spinel drops every poly arm of `_rolled_back` for the general Array `_kinds_of` answers into its seeded `Array[Integer]`; remove once matz/spinel#16131 is merged")
        .run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("new attrs passed"), "{}", run.stdout);
}
