//! The native half of `emit_and_run::paginate_limits`.

use super::paginate_limits_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_relation_keeps_kaminaris_limits_natively() {
    app().run_spin_test(TEST).assert_passes();
}
