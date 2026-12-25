//! The Ruby lane of `support/prepended_own_def_app.rs`, and what is refused.

use super::prepended_own_def_app::{TEST, app};

#[test]
fn a_prepended_method_wins_over_the_controllers_own() {
    app().run_test(TEST).assert_passes();
}

/// A definition the flattened controller can't keep under a name of its own is refused, not left winning.
#[test]
fn a_prepended_super_that_cannot_reach_the_controllers_own_is_refused() {
    for own in ["  delegate :label, to: :request\n", "  attr_reader :label\n", "  def label = \"own\" + super\n", "  def label = __method__.to_s\n"] {
        let errors = app()
            .write("app/controllers/stacks_controller.rb", &format!("class StacksController < ApplicationController\n  prepend PrependA\n{own}\n  def show\n    render plain: label\n  end\nend\n"))
            .check_errors();
        assert!(errors.iter().any(|e| e.contains("prepend not supported")), "{own}: {errors:?}");
    }
}
