use super::form_field_reader_app::{TEST, app};

#[test]
fn a_field_named_after_a_reader_renders_its_value() {
    app().run_test(TEST).assert_passes();
}
