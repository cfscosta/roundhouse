use super::tableless_named_for_table_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_tableless_class_named_for_a_table_keeps_its_own_methods_natively() {
    app().run_spinel(SCRIPT).assert_passes();
}
