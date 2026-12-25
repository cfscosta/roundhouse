//! The native half of `emit_and_run::loop_hook_alias` (#2420).

use super::loop_hook_alias_app as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_loop_strings_included_alias_method_reaches_the_class_that_includes_it_natively() {
    let run = contract::app().run_spinel(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("loop hook alias passed"), "{}", run.stdout);
}
