//! The native half of `emit_and_run::repeated_model_macro`.

use super::repeated_model_macro_app as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_second_macro_call_adds_to_the_first_natively() {
    let run = contract::app(contract::TWICE).run_spinel(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("repeated model macro passed"), "{}", run.stdout);
}
