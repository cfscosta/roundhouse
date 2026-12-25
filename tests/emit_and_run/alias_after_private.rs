//! The Ruby lane of `support/alias_after_private_app.rs`.

use super::alias_after_private_app::{TEST, app};

#[test]
fn an_alias_after_private_of_a_public_method_is_an_action() {
    app().run_test(TEST).assert_passes();
}

/// Ruby looks an aliased method's `super` up under the method's own name, which the copy doesn't have.
#[test]
fn a_routed_alias_of_a_method_that_calls_super_is_refused() {
    let errors = app()
        .edit("app/controllers/plains_controller.rb", "    render plain: \"old\"\n", "    super\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("alias not supported") && e.contains("whose `super`")), "{errors:?}");
}

/// `__method__` is the aliased method's name in Ruby, which the copy would answer as its own.
#[test]
fn a_routed_alias_of_a_method_that_reads_its_name_is_refused() {
    let errors = app()
        .edit("app/controllers/plains_controller.rb", "    render plain: \"old\"\n", "    render plain: __method__.to_s\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("alias not supported") && e.contains("`__method__`")), "{errors:?}");
}
