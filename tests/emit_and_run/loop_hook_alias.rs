//! #2420: an `alias_method` in the `included do` a concern's `class_eval` loop writes reaches the includer. The
//! controllers are in `tests/concern_include_order.rs`; the native half is `spinel_toolchain::loop_hook_alias`.

use super::loop_hook_alias_app as contract;

#[test]
fn a_loop_strings_included_alias_method_reaches_the_class_that_includes_it() {
    let run = contract::app().run_ruby(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("loop hook alias passed"), "{}", run.stdout);
}

/// A model is not given what the string's hook runs besides a `def` or an `include`: each statement is reported.
#[test]
fn a_loop_strings_included_statements_are_reported_on_a_model() {
    let (_, errors) = contract::app()
        .edit("app/models/comment.rb", "  belongs_to :article\n", "  belongs_to :article\n  include Labeled\n  include Checked\n")
        .write("app/models/concerns/checked.rb", "module Checked\n  extend ActiveSupport::Concern\n\n  %w[x].each { |m| class_eval \"included do\\n  validates :body, presence: true\\nend\" }\nend\n")
        .emit(roundhouse::project::BuildTarget::Ruby);
    let reported = errors.iter().filter(|e| e.contains("included block statement") && e.contains("`Comment`")).count();
    assert_eq!(reported, 2, "{}", errors.join("\n"));
}
