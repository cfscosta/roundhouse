//! The native half of `emit_and_run::singleton_object` (#2528).

use super::singleton_object_app as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_constants_object_answers_its_own_methods_natively() {
    let run = contract::app().run_spinel(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("singleton object passed"), "{}", run.stdout);
}
