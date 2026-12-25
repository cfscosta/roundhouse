//! The Ruby-lane half is `emit_and_run/validates_computed_constants.rs`.

use super::validates_computed_constants_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn options_computed_from_constants_validate_natively() {
    let run = contract::app().run_spinel_with_db(contract::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("computed options passed"), "{}", run.stdout);
}
