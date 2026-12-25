//! A module a class body mixes into its singleton class answers as Ruby finds it (#2744).

use super::emit_and_run;
use super::singleton_mixins_app as contract;

#[test]
fn a_module_included_in_the_singleton_class_answers_as_an_extended_one() {
    let run = contract::app().run_ruby(&contract::assertions());
    run.assert_passes();
    assert!(run.stdout.contains("singleton mixins passed"), "{}", run.stdout);
}

#[test]
fn a_module_prepended_to_the_singleton_class_answers_before_the_class() {
    let run = contract::prepended::app().run_ruby(&contract::prepended::assertions());
    run.assert_passes();
    assert!(run.stdout.contains("singleton mixins passed"), "{}", run.stdout);
}

#[test]
fn a_mixin_the_output_cannot_carry_is_reported() {
    use roundhouse::project::BuildTarget;
    let hooked = "module Hooked\n  def self.included(base)\n    base.define_method(:hello) { \"hook\" }\n  end\n\n  def name_of\n    \"hooked\"\n  end\nend\n";
    let app = || contract::app().write("app/models/hooked.rb", hooked);
    let named = |warnings: Vec<roundhouse::diagnostic::Diagnostic>, text: &str| {
        assert!(warnings.iter().any(|w| w.message.contains(text)), "{text}: {warnings:?}");
    };
    named(
        app().write("app/models/hooking.rb", "class Hooking\n  singleton_class.include Hooked\n\n  def self.run = 1\nend\n").emit_warnings(BuildTarget::Ruby),
        "`include` in the body of `Hooking` is not modelled",
    );
    named(
        app().write("app/models/renamed.rb", "class Renamed\n  def self.run = 1\n  singleton_class.alias_method :old_run, :run\nend\n").emit_warnings(BuildTarget::Ruby),
        "`alias_method` in the body of `Renamed` is not modelled",
    );
    named(contract::prepended::app().emit_warnings(BuildTarget::Spinel), "`prepend` in the body of `Ahead` is not modelled");
    let (_, errors) = contract::prepended::app().emit(BuildTarget::Typescript);
    assert!(errors.iter().any(|e| e.contains("class body statement") && e.contains("singleton_class.prepend(Greets)")), "{errors:?}");
    let errors = app()
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  singleton_class.prepend Greets\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("singleton_class.prepend")), "{errors:?}");
}
