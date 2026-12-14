//! The Spinel lane of `emit_and_run::format_variant_to_param`.

use super::format_variant_to_param_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_format_variant_fills_its_segment_with_to_param_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
