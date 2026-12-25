//! An app class that includes `Comparable` and defines `<=>` answers
//! Comparable's `<`, `<=`, `>` and `>=` as Bools, as the Ruby family's
//! runtime Comparable does: `slot.starts_at >= other.starts_at` over a
//! value class (an `ActiveRecord::Type` subclass included) dispatches and
//! is no incompatible operand pair. A class without the instance `<=>`,
//! one that defines the operator itself, or an operand the `<=>` cannot
//! read keeps its own answer.

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::analyze::{diagnose, DiagnosticKind};
use roundhouse::ingest::ingest_app_from_tree;

#[path = "support/emit_and_run.rs"]
mod emit_and_run;
#[path = "support/comparable_view.rs"]
mod comparable_view_contract;

use comparable_view_contract::CLOCK;

/// The analysis failures of `controller_body`, with `clock` as the `Clock` class and `extra` written beside it:
/// `Receiver#method` for a failed dispatch, `incompatible <op>` for an operand pair.
fn failures_with(clock: &str, extra: &[(&str, &str)], controller_body: &str) -> Vec<String> {
    let controller = format!("class SlotsController < ApplicationController\n{controller_body}\nend\n");
    let mut files: Vec<(&str, &str)> = vec![
        ("db/schema.rb", "ActiveRecord::Schema.define do\nend\n"),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n"),
        ("app/models/clock.rb", clock),
        ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n"),
        ("app/controllers/slots_controller.rb", controller.as_str()),
        ("config/routes.rb", "Rails.application.routes.draw do\n  get \"/slots\", to: \"slots#index\"\nend\n"),
    ];
    files.extend_from_slice(extra);
    let tree: HashMap<PathBuf, Vec<u8>> = files.iter().map(|(p, c)| (PathBuf::from(p), c.as_bytes().to_vec())).collect();
    let mut app = ingest_app_from_tree(tree).expect("ingest");
    roundhouse::session::analyze_and_lower(&mut app);
    diagnose(&app)
        .into_iter()
        .filter_map(|d| match d.kind {
            DiagnosticKind::SendDispatchFailed { method, recv_ty } => {
                Some(format!("{}#{}", roundhouse::ide::render_ty(&recv_ty), method.as_str()))
            }
            DiagnosticKind::IncompatibleBinop { op, .. } => Some(format!("incompatible {}", op.as_str())),
            _ => None,
        })
        .collect()
}

fn failures(clock: &str, controller_body: &str) -> Vec<String> {
    failures_with(clock, &[], controller_body)
}

const COMPARISONS: &str = "  def index\n    a = Clock.new(60)\n    b = Clock.new(90)\n    @flags = [a < b, a <= b, a > b, a >= b]\n  end";

#[test]
fn comparable_operators_dispatch_over_the_classs_spaceship() {
    assert_eq!(failures(CLOCK, COMPARISONS), Vec::<String>::new());
}

#[test]
fn a_comparable_operator_answers_a_bool() {
    let f = failures(CLOCK, "  def index\n    @x = (Clock.new(1) >= Clock.new(2)).no_such_method\n  end");
    let bool_receiver = roundhouse::ide::render_ty(&roundhouse::ty::Ty::Bool);
    assert_eq!(f, vec![format!("{bool_receiver}#no_such_method")]);
}

#[test]
fn a_value_class_over_an_active_record_type_compares_too() {
    let hour = CLOCK.replace("class Clock\n", "class Clock < ActiveRecord::Type::String\n");
    assert_eq!(failures(&hour, COMPARISONS), Vec::<String>::new());
}

#[test]
fn an_operand_of_a_subclass_compares() {
    let late = [("app/models/late_clock.rb", "class LateClock < Clock\nend\n")];
    let f = failures_with(CLOCK, &late, "  def index\n    @x = Clock.new(1) < LateClock.new(2)\n  end");
    assert_eq!(f, Vec::<String>::new());
}

#[test]
fn an_operand_the_spaceship_cannot_read_stays_unknown() {
    // `Clock#<=>` reads `other.total`, which an Integer lacks.
    let f = failures(CLOCK, "  def index\n    @x = Clock.new(1) < 5\n  end");
    assert!(f.contains(&"Clock#<".to_string()), "{f:?}");
}

#[test]
fn without_a_spaceship_the_operators_stay_unknown() {
    // Ruby's Comparable reads `<=>`, which Object answers nil for two
    // distinct objects, so the comparison raises.
    let no_spaceship = "class Clock\n  include Comparable\n\n  def initialize(total = 0)\n    @total = total\n  end\nend\n";
    let f = failures(no_spaceship, "  def index\n    @x = Clock.new(1) < Clock.new(2)\n  end");
    assert!(f.contains(&"Clock#<".to_string()), "{f:?}");
}

#[test]
fn a_modules_singleton_spaceship_is_not_the_instances() {
    let ordering = [("app/models/ordering.rb", "module Ordering\n  def self.<=>(other)\n    0\n  end\nend\n")];
    let clock = "class Clock\n  include Comparable\n  include Ordering\n\n  def initialize(total = 0)\n    @total = total\n  end\nend\n";
    let f = failures_with(clock, &ordering, "  def index\n    @x = Clock.new(1) < Clock.new(2)\n  end");
    assert!(f.contains(&"Clock#<".to_string()), "{f:?}");
}

#[test]
fn an_operator_the_class_defines_keeps_its_own_answer() {
    let own = CLOCK.replace("  def <=>(other)", "  def <(other)\n    \"earlier\"\n  end\n\n  def <=>(other)");
    let f = failures(&own, "  def index\n    @x = (Clock.new(1) < Clock.new(2)).no_such_method\n  end");
    assert_eq!(f, vec!["String#no_such_method"]);
}

#[test]
fn comparable_operators_run_on_the_emitted_ruby() {
    let run = comparable_view_contract::overlay().run_ruby(comparable_view_contract::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("comparable passed"), "{}", run.stdout);
}
