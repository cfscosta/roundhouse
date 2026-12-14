use super::preload_scope_order_app::{TEST, app};

#[test]
fn a_preload_keeps_the_association_scope() {
    app().run_test(TEST).assert_passes();
}
