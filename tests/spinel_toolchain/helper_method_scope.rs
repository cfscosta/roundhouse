//! The Spinel lane of `emit_and_run::helper_method_scope`.

use super::helper_method_scope_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_helper_method_is_its_controllers_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
