//! The native half of `emit_and_run::attributes_writer`.

use super::attributes_writer_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_attributes_writer_assigns_natively() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("attributes writer passed"), "{}", run.stdout);
}
