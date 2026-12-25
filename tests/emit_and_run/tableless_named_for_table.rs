use super::tableless_named_for_table_app::{SCRIPT, app};

#[test]
fn a_tableless_class_named_for_a_table_keeps_its_own_methods() {
    app().run_ruby(SCRIPT).assert_passes();
}
