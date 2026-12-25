//! The Spinel lane of `emit_and_run::tag_argument_order`.

use super::tag_argument_order_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_tags_content_runs_ahead_of_its_attributes_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
