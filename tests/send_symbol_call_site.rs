//! `recv.send(:m, a)` is a call of `m` with `a`: its arguments type m's
//! parameters as a plain `recv.m(a)` would.
//!
//! tzinfo's `Timestamp.new!` builds through
//! `result.__send__(:initialize!, value, sub_second, utc_offset)`. Read as a
//! call of `__send__` alone, `initialize!` was typed from its other caller
//! and its `= 0` default: `(Integer value, ?Integer sub_second)`, where
//! sub_second is a Rational as often as 0. The RBS written from it pinned
//! the slot to Integer, and Spinel refused the `@value.to_r + @sub_second`
//! that read it.

use roundhouse::analyze::{diagnose, Analyzer, DiagnosticKind};

fn errors(model: &str) -> Vec<String> {
    errors_with(model, &[])
}

fn errors_with(model: &str, extra: &[(&str, &str)]) -> Vec<String> {
    let mut tree: std::collections::HashMap<std::path::PathBuf, Vec<u8>> = [
        (
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\nend\n",
        ),
        ("app/models/thing.rb", model),
        (
            "db/schema.rb",
            "ActiveRecord::Schema.define(version: 1) do\n  create_table \"things\", force: :cascade do |t|\n    t.string \"name\"\n  end\nend\n",
        ),
    ]
    .iter()
    .map(|(p, c)| (std::path::PathBuf::from(p), c.as_bytes().to_vec()))
    .collect();
    tree.extend(extra.iter().map(|(p, c)| (std::path::PathBuf::from(p), c.as_bytes().to_vec())));
    let mut app = roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest tree");
    Analyzer::new(&app).analyze(&mut app);
    diagnose(&app)
        .into_iter()
        .filter(|d| matches!(d.kind, DiagnosticKind::IncompatibleBinop { .. } | DiagnosticKind::SendDispatchFailed { .. }))
        .map(|d| format!("{:?}", d.kind))
        .collect()
}

#[test]
fn a_literal_symbol_send_types_the_method_it_names() {
    for via in ["send", "__send__", "public_send"] {
        let found = errors(&format!(
            "class Thing < ApplicationRecord\n  def plain(left)\n    left + 1\n  end\n\n  def go\n    {via}(:plain, \"a\")\n  end\nend\n"
        ));
        assert_eq!(found.len(), 1, "{via}: {found:?}");
    }
}

#[test]
fn a_send_on_another_receiver_counts_for_its_class() {
    let found = errors(
        "class Thing < ApplicationRecord\n  def fill(v)\n    v + 1\n  end\n\n  def go\n    t = Thing.new\n    t.__send__(:fill, \"x\")\n  end\nend\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_computed_name_types_nothing() {
    let found = errors(
        "class Thing < ApplicationRecord\n  def plain(left)\n    left + 1\n  end\n\n  def go(m)\n    send(m, \"a\")\n  end\nend\n",
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn an_allocated_instance_of_self_is_the_class_instance() {
    let found = errors(
        "class Thing < ApplicationRecord\n  def self.make(v, s = 0)\n    r = allocate\n    r.__send__(:fill, v, s)\n    r\n  end\n\n  def fill(v, s = 0)\n    s + 1\n  end\n\n  def self.go\n    make(1, \"x\")\n  end\nend\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_new_instance_of_self_takes_the_classes_methods() {
    let found = errors(
        "class Thing < ApplicationRecord\n  def self.make(v, s = 0)\n    r = new\n    r.__send__(:fill, v, s)\n    r\n  end\n\n  def fill(v, s = 0)\n    s + 1\n  end\n\n  def self.go\n    make(1, \"x\")\n  end\nend\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

// tzinfo's sub-second comes from these; left untyped, the callers that pass the `= 0` default alone typed it Integer.
#[test]
fn a_times_fraction_of_a_second_is_a_rational() {
    for read in ["Time.now.subsec", "DateTime.parse(\"2026-01-01\").sec_fraction"] {
        let found = errors(&format!(
            "class Thing < ApplicationRecord\n  def go\n    {read}.upcase\n  end\nend\n"
        ));
        assert!(found.len() == 1 && found[0].contains("upcase"), "{read}: {found:?}");
    }
}

#[test]
fn a_rationals_digit_count_picks_its_class_like_cruby() {
    for (read, class) in [
        ("round", "Int"),
        ("round(0)", "Int"),
        ("floor(-1)", "Int"),
        ("round(2)", "Rational"),
        ("ceil(1)", "Rational"),
        ("truncate(3)", "Rational"),
        ("round(1, half: :even)", "Rational"),
        ("round(0, **{})", "Int"),
        ("fdiv(2)", "Float"),
    ] {
        let found = errors(&format!(
            "class Thing < ApplicationRecord\n  def go\n    DateTime.parse(\"2026-01-01\").sec_fraction.{read}.upcase\n  end\nend\n"
        ));
        assert!(found.len() == 1 && found[0].contains(class), "{read}: {found:?}");
    }
}

#[test]
fn forwarded_keywords_are_not_a_digit_count() {
    let found = errors(
        "class Thing < ApplicationRecord\n  def go(**)\n    DateTime.parse(\"2026-01-01\").sec_fraction.round(2, **).foo\n  end\nend\n",
    );
    assert_eq!(found, [r#"SendDispatchFailed { method: Symbol("foo"), recv_ty: Class { id: ClassId(Symbol("Rational")), args: Shared([]) } }"#], "Rational");
    let found = errors("class Thing < ApplicationRecord\n  def go(**)\n    1.5.round(2, **).foo\n  end\nend\n");
    assert_eq!(found, [r#"SendDispatchFailed { method: Symbol("foo"), recv_ty: Float }"#], "Float");
}

#[test]
fn a_reopened_rationals_own_round_answers_what_it_returns() {
    let found = errors_with(
        "class Thing < ApplicationRecord\n  def go\n    DateTime.parse(\"2026-01-01\").sec_fraction.round(2).foo\n  end\nend\n",
        &[("lib/rational_round.rb", "class Rational\n  def round(n)\n    \"x\"\n  end\nend\n")],
    );
    assert!(found.len() == 1 && found[0].contains("recv_ty: Str"), "{found:?}");
    let found = errors_with(
        "class Thing < ApplicationRecord\n  def go\n    Rational.round(2).foo\n  end\nend\n",
        &[("lib/rational_round.rb", "class Rational\n  def self.round(n)\n    \"x\"\n  end\nend\n")],
    );
    assert!(found.len() == 1 && found[0].contains("recv_ty: Str"), "class side: {found:?}");
}

#[test]
fn a_class_s_own_allocate_answers_what_it_returns() {
    let found = errors(
        "class Thing < ApplicationRecord\n  def self.allocate\n    \"x\"\n  end\n\n  def self.make(v, s = 0)\n    r = allocate\n    r.__send__(:fill, v, s)\n    r\n  end\n\n  def fill(v, s = 0)\n    s + 1\n  end\n\n  def self.go\n    make(1, \"x\")\n  end\nend\n",
    );
    assert!(!found.iter().any(|e| e.contains("IncompatibleBinop")), "{found:?}");
}

#[test]
fn a_class_s_own_send_is_not_a_dispatch() {
    let found = errors(
        "class Thing < ApplicationRecord\n  def send(name, v)\n    v\n  end\n\n  def plain(left)\n    left + 1\n  end\n\n  def go\n    send(:plain, \"a\")\n  end\nend\n",
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_class_side_send_leaves_the_instance_send_a_dispatch() {
    let found = errors(
        "class Thing < ApplicationRecord\n  def self.send(name, v)\n    v\n  end\n\n  def plain(left = 0)\n    left + 1\n  end\n\n  def go\n    send(:plain, \"a\")\n  end\nend\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn an_arrays_send_is_the_arrays_own() {
    let found = errors(
        "class Thing < ApplicationRecord\n  def push(left = 0)\n    left + 1\n  end\n\n  def go\n    [Thing.new].send(:push, \"x\")\n  end\nend\n",
    );
    assert!(!found.iter().any(|e| e.contains("IncompatibleBinop")), "{found:?}");
}
