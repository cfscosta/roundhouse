//! The Spinel lane of `emit_and_run::alias_after_private`.

use super::alias_after_private_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_alias_after_private_of_a_public_method_is_an_action_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
