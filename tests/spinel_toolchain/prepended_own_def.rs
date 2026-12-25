//! The Spinel lane of `emit_and_run::prepended_own_def`.

use super::prepended_own_def_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_prepended_method_wins_over_the_controllers_own_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
