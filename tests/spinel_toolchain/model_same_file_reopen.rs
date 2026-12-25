//! The native half of `emit_and_run::model_same_file_reopen` (#1000).

use super::model_same_file_reopen_app as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_model_reopened_in_its_own_file_and_in_lib_keeps_both_bodies_natively() {
    let run = contract::app().run_spinel_with_db(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("model reopen passed"), "{}", run.stdout);
}
