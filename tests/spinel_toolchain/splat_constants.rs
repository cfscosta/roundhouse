//! The native half of `emit_and_run::splat_constants`.

use super::splat_constants_app as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_splat_and_a_group_write_each_constant_natively() {
    let run = contract::app().run_spinel(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("splat constants passed"), "{}", run.stdout);
}
