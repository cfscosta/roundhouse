//! ActiveSupport's `String#starts_with?` and `ends_with?` answer as the
//! `start_with?` and `end_with?` they alias. `check` typed them as those
//! predicates while no runtime defined them, so the emitted call raised
//! NoMethodError. The expected values are ActiveRecord 8.1.4's answers,
//! with `active_support/all` loaded as a Rails app loads it.

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##)
        .write("app/models/badge.rb", r##"class Badge < ApplicationRecord
  def question?
    label.starts_with?("Ask")
  end

  def plain?
    !label.ends_with?("!", "?")
  end
end
"##)
        .write("app/models/custom_label.rb", r##"class CustomLabel
  def starts_with?(prefix)
    prefix == "Ask"
  end
end
"##)
        .write("app/models/probe.rb", r##"module Probe
  def self.check(label, ok)
    raise "#{label} differs from Rails" unless ok
  end

  def self.kind(value)
    return "question" if value&.starts_with?("Ask")
    return "loud" if value&.ends_with?("!", "?")
    "plain"
  end

  def self.run
    asked = Badge.new(label: "Ask me")
    loud = Badge.new(label: "Hey!")
    # Rails: true, false, true, false
    check("starts_with?", asked.question?)
    check("starts_with? false", !loud.question?)
    check("ends_with? of several", asked.plain?)
    check("ends_with? true", !loud.plain?)
    check("untyped prefix", kind("Ask me") == "question")
    check("untyped suffix", kind("Really?") == "loud")
    check("neither", kind("ordinary") == "plain")
    check("nil", kind(nil) == "plain")
    check("custom predicate", kind(CustomLabel.new) == "question")
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "badges", force: :cascade do |t|
    t.string "label"
  end
end
"##)
}

const SCRIPT: &str = "Probe.run\nputs \"probe passed\"\n";

#[test]
fn string_starts_with_alias_answers_as_start_with() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn string_starts_with_alias_answers_as_start_with_on_spinel() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
fn spinel_boot_supplies_string_aliases_for_untyped_receivers() {
    let (tree, errors) = app().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let boot = std::fs::read_to_string(tree.join("boot.rb")).unwrap();
    assert!(boot.contains("alias_method :starts_with?, :start_with?"));
    assert!(boot.contains("alias_method :ends_with?, :end_with?"));
}

#[test]
fn spinel_only_installs_predicates_still_called_after_lowering() {
    let source = r#"class Probe
  def self.call(value)
    value&.starts_with?("Ask")
  end

  def ends_with?(suffix)
    suffix == "ends_with?"
  end
end
"#;
    let boot = |src: &str| {
        let (tree, errors) = emit_and_run::empty_app()
            .write("app/models/probe.rb", src)
            .emit(roundhouse::project::BuildTarget::Spinel);
        assert!(errors.is_empty(), "{errors:#?}");
        std::fs::read_to_string(tree.join("boot.rb")).unwrap()
    };
    let mixed = boot(source);
    assert!(mixed.contains("alias_method :starts_with?, :start_with?"));
    assert!(!mixed.contains("alias_method :ends_with?"));

    // A known String is lowered to the core method. The definition
    // and literal above alone must not trigger either alias.
    let typed = boot(&source.replace("value&.", r#""Ask me"."#));
    assert!(!typed.contains("alias_method :starts_with?"));
    assert!(!typed.contains("alias_method :ends_with?"));
}
