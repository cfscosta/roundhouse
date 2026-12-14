use super::format_variant_to_param_app::{TEST, app};

#[test]
fn a_format_variant_fills_its_segment_with_to_param() {
    app().run_test(TEST).assert_passes();
}
