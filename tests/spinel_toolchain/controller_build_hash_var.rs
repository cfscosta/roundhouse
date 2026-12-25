//! The Spinel twin of `tests/emit_and_run/controller_build_hash_var.rs`.

use super::controller_build_hash_var_app::{app, SCRIPT};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_controllers_has_many_constructor_takes_attributes_in_a_variable_natively() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("controller build hash var passed"), "{}", run.stdout);
}
