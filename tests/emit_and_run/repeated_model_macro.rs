//! Each call of a model macro starts from what the model's body, and its superclass's, left before it (#2908).

use super::emit_and_run;
use super::repeated_model_macro_app as contract;

fn assert_modules(app: emit_and_run::Overlay, expected: &str) {
    let run = app.run_ruby("puts Article.gizmo_modules.inspect\n");
    run.assert_passes();
    assert_eq!(run.stdout.trim(), expected);
}

#[test]
fn a_second_call_adds_to_what_the_first_left() {
    let run = contract::app(contract::TWICE).run_ruby(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("repeated model macro passed"), "{}", run.stdout);
    let model = std::fs::read_to_string(run.emitted.join("app/models/article.rb")).unwrap();
    assert_eq!(model.matches("include Gizmo::Base").count(), 1, "{model}");
}

#[test]
fn a_call_sees_what_was_set_since_the_last_one() {
    assert_modules(
        contract::app("  gizmo :tracking\n  self.gizmo_modules += [:custom]\n  validates :title, length: { maximum: 90 }\n  gizmo :auditing\n"),
        "[:tracking, :custom, :auditing]",
    );
    assert_modules(contract::app("  gizmo :tracking\n  gizmo_modules << :pushed\n  gizmo :auditing\n"), "[:tracking, :pushed, :auditing]");
    assert_modules(
        contract::app("  def self.reset_gizmos\n    self.gizmo_modules = [:reset]\n  end\n  gizmo :tracking\n  reset_gizmos\n  gizmo :auditing\n"),
        "[:reset, :auditing]",
    );
    assert_modules(contract::app("  include Gizmo::Base\n  self.gizmo_modules = [:first]\n  gizmo :auditing\n"), "[:first, :auditing]");
}

#[test]
fn a_call_adds_to_what_the_superclass_holds() {
    let run = contract::app("  gizmo :auditing\n")
        .edit("app/models/application_record.rb", "  primary_abstract_class\n", "  primary_abstract_class\n  gizmo :tracking\n")
        .run_ruby("puts Article.gizmo_modules.inspect, Comment.gizmo_modules.inspect, ApplicationRecord.gizmo_modules.inspect\n");
    run.assert_passes();
    assert_eq!(run.stdout.lines().take(3).collect::<Vec<_>>(), ["[:tracking, :auditing]", "[:tracking]", "[:tracking]"]);
}

#[test]
fn a_list_set_from_what_the_compile_cannot_read_is_reported() {
    let errors = contract::app("  gizmo :tracking\n  self.gizmo_modules = ENV.fetch(\"GIZMOS\", \"a b\").split.map(&:to_sym)\n  gizmo :auditing\n").check_errors();
    assert!(errors.iter().any(|e| e.contains("`gizmo` declares on the class what this call does not expand")), "{errors:?}");
}
