//! The native half of `emit_and_run::singleton_mixins`.

use super::singleton_mixins_app as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_module_included_in_the_singleton_class_answers_natively() {
    let run = contract::app().run_spinel(&contract::assertions());
    run.assert_passes();
    assert!(run.stdout.contains("singleton mixins passed"), "{}", run.stdout);
}
