//! The Ruby-lane half is `emit_and_run/param_selector_send.rs`.

use super::param_selector_send_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_symbol_every_caller_passes_picks_the_method_natively() {
    let run = contract::app().run_spinel_slim(&[], contract::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("param selector passed"), "{}", run.stdout);
}
