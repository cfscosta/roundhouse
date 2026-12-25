//! The native half of `emit_and_run::loop_alias_reader_splat` (#2426).

use super::loop_alias_reader_splat_app as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_reader_splat_replaces_a_loops_alias_only_by_name_natively() {
    let run = contract::app().run_spinel(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("reader splat passed"), "{}", run.stdout);
}
