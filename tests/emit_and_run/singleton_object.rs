//! #2528: a constant's object with methods of its own, `Object.new.tap do |o| def o.x … end end.freeze`. The native
//! half is `spinel_toolchain::singleton_object`.

use super::singleton_object_app as contract;

#[test]
fn a_constants_object_answers_its_own_methods() {
    let run = contract::app().run_ruby(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("singleton object passed"), "{}", run.stdout);
}

/// The object is asked for its class, runs a statement ahead of a `def`, or is no plain Object: each stays reported as
/// a nested `def`, and the visibility message names none of them.
#[test]
fn an_object_a_class_would_answer_differently_for_stays_reported() {
    let source = |body: &str| format!("module Odd\n  {body}\n\n  def self.kind = Thing.class\nend\n");
    for (body, sites) in [
        ("Thing = Object.new.tap do |thing|\n    def thing.to_s = \"thing\"\n  end.freeze", 1),
        ("Other = Object.new.tap do |other|\n    other.to_s\n    def other.to_s = \"other\"\n  end.freeze\n  Thing = 1", 1),
        ("Thing = Class.new do\n    def to_s = \"thing\"\n  end.new.freeze", 1),
    ] {
        let (_, errors) = super::emit_and_run::real_blog().write("app/models/odd.rb", &source(body)).emit(roundhouse::project::BuildTarget::Ruby);
        assert_eq!(errors.iter().filter(|e| e.contains("nested def")).count(), sites, "{body}: {}", errors.join("\n"));
        assert!(!errors.iter().any(|e| e.contains("visibility")), "{}", errors.join("\n"));
    }
}
