//! The Spinel lane of `emit_and_run::preload_scope_order`.

use super::preload_scope_order_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_preload_keeps_the_association_scope_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
