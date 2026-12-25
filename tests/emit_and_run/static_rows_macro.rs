//! `scope`, `field` and `data=` of a base class that defines methods for them, as active_hash's does, against what plain
//! Ruby answers (`support/static_rows/oracle.rb`).

use super::emit_and_run::{self, Overlay};

fn app(plan: &str) -> Overlay {
    emit_and_run::empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define do\nend\n")
        .write("app/models/static_base.rb", include_str!("../support/static_rows/static_base.rb"))
        .write("app/models/plan.rb", plan)
}

const PLAN: &str = include_str!("../support/static_rows/plan.rb");

#[test]
fn a_macro_given_rows_and_lambdas_defines_what_ruby_does() {
    let script = format!(
        "{}\nwant = {:?}.lines(chomp: true)\nraise \"#{{LINES.size}} lines, want #{{want.size}}\" unless LINES.size == want.size\napart = want.zip(LINES).reject {{ |a, b| a == b }}\nraise apart.map {{ |a, b| \"want #{{a}}\\n got #{{b}}\" }}.join(\"\\n\") unless apart.empty?\n",
        include_str!("../support/static_rows/probe.rb"),
        include_str!("../support/static_rows/ruby.txt"),
    );
    app(PLAN).run_ruby(&script).assert_passes();
}

/// The base's own `define_method`s stay reported on Spinel; the calls are written out.
#[test]
fn the_calls_are_written_out_for_spinel() {
    let (tree, errors) = app(PLAN).emit(roundhouse::project::BuildTarget::Spinel);
    assert!(!errors.iter().any(|e| e.contains("class macro")), "{errors:#?}");
    let plan = std::fs::read_to_string(tree.join("app/models/plan.rb")).expect("plan.rb");
    assert!(plan.contains("def self.named(first, last = \"b\")"), "{plan}");
}

/// A lambda that reads a local around it is no method's body, and rows made by a splat are known only when it runs.
#[test]
fn what_is_known_only_when_it_runs_is_still_reported() {
    for (name, body) in [
        ("scope", "  least = 2\n  scope :over, -> { all.select { |plan| plan.id > least } }\n"),
        // Its own `least` in the block is not the one it reads after it, nor is a write a local of its own.
        ("scope", "  least = 2\n  scope :over, -> { [1, 2, 3].select { |least| least > 1 }.size + least }\n"),
        ("scope", "  least = 2\n  scope :over, -> { least = 3 }\n"),
        ("scope", "  scope :skip, -> { next 7 }\n"),
        ("scope", "  scope :given, -> { block_given? }\n"),
        ("scope", "  scope :frame, -> { __method__ }\n"),
        ("scope", "  scope :tail, ->(*values, last) { [values, last] }\n"),
        // `instance_exec` hands it no block, where a method takes its caller's.
        ("scope", "  scope :blockless, ->(&passed) { passed.nil? }\n"),
        ("scope", "  def self.instance_exec(*) = :own\n\n  scope :one, -> { 1 }\n"),
        ("data=", "  self.data = [{ id: 1, name: \"a\" }, *(2..3).map { |i| { id: i, name: \"x\" } }]\n"),
    ] {
        let (_tree, errors) = app(&format!("class Plan < StaticBase\n{body}end\n")).emit(roundhouse::project::BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains(&format!("`{name}`"))), "{name}: {errors:#?}");
    }
}
