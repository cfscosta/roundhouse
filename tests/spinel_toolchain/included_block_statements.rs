//! The native half of `emit_and_run::included_block_statements`: the same
//! Concern blocks compile with Spinel and leave the same values.

use super::included_block_app::{app, shapes, HOOKS, MIXED, MIXED_CHECK, SHAPES_CHECK};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_mixed_block_runs_in_its_own_order_natively() {
    app(MIXED, HOOKS).run_spinel(MIXED_CHECK).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn the_remaining_shapes_run_natively() {
    shapes().run_spinel(SHAPES_CHECK).assert_passes();
}
