//! The Ruby-lane half is `emit_and_run/optional_block_param_yield.rs`.

use super::optional_block_param_yield_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_optional_block_parameter_takes_the_yielded_value_natively() {
    let run = contract::app().run_spinel_slim(&[], contract::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("optional block params passed"), "{}", run.stdout);
}
