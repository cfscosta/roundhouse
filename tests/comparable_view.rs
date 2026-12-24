//! An app class that includes `Comparable` and defines `<=>` answers
//! Comparable's `<`, `<=`, `>` and `>=` as Bools, as the Ruby family's
//! runtime Comparable does: `slot.starts_at >= other.starts_at` over a
//! value class (an `ActiveRecord::Type` subclass included) dispatches and
//! is no incompatible operand pair. A class without the `<=>`, or one
//! that defines the operator itself, keeps its own answer.

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::analyze::{diagnose, DiagnosticKind};
use roundhouse::ingest::ingest_app_from_tree;

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const CLOCK: &str = "class Clock\n  include Comparable\n\n  attr_reader :total\n\n  def initialize(total = 0)\n    @total = total\n  end\n\n  def <=>(other)\n    total <=> other.total\n  end\nend\n";

/// The analysis failures of `controller_body`, with `clock` as the `Clock` class:
/// `Receiver#method` for a failed dispatch, `incompatible <op>` for an operand pair.
fn failures(clock: &str, controller_body: &str) -> Vec<String> {
    let controller = format!("class SlotsController < ApplicationController\n{controller_body}\nend\n");
    let files: Vec<(&str, &str)> = vec![
        ("db/schema.rb", "ActiveRecord::Schema.define do\nend\n"),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n"),
        ("app/models/clock.rb", clock),
        ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n"),
        ("app/controllers/slots_controller.rb", controller.as_str()),
        ("config/routes.rb", "Rails.application.routes.draw do\n  get \"/slots\", to: \"slots#index\"\nend\n"),
    ];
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

const COMPARISONS: &str = "  def index\n    a = Clock.new(60)\n    b = Clock.new(90)\n    @flags = [a < b, a <= b, a > b, a >= b]\n  end";

#[test]
fn comparable_operators_dispatch_over_the_classs_spaceship() {
    assert_eq!(failures(CLOCK, COMPARISONS), Vec::<String>::new());
}

#[test]
fn a_comparable_operator_answers_a_bool() {
    let f = failures(CLOCK, "  def index\n    @x = (Clock.new(1) >= Clock.new(2)).no_such_method\n  end");
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(f[0].ends_with("#no_such_method") && !f[0].starts_with("Clock"), "{f:?}");
}

#[test]
fn a_value_class_over_an_active_record_type_compares_too() {
    let hour = CLOCK.replace("class Clock\n", "class Clock < ActiveRecord::Type::String\n");
    assert_eq!(failures(&hour, COMPARISONS), Vec::<String>::new());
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
fn an_operator_the_class_defines_keeps_its_own_answer() {
    let own = CLOCK.replace("  def <=>(other)", "  def <(other)\n    \"earlier\"\n  end\n\n  def <=>(other)");
    let f = failures(&own, "  def index\n    @x = (Clock.new(1) < Clock.new(2)).no_such_method\n  end");
    assert_eq!(f, vec!["String#no_such_method"]);
}

const SLOT: &str = "class Slot\n  def initialize(starts_at, ends_at)\n    @starts_at = Clock.new(starts_at)\n    @ends_at = Clock.new(ends_at)\n  end\n\n  def ordered?\n    @starts_at < @ends_at && @ends_at >= @starts_at && !(@starts_at > @ends_at) && @starts_at <= @starts_at\n  end\nend\n";

const SCRIPT: &str = "raise \"ordered\" unless Slot.new(60, 90).ordered?\nraise \"unordered\" if Slot.new(90, 60).ordered?\nputs \"comparable passed\"\n";

fn comparable_app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define do\nend\n")
        .write("app/models/clock.rb", CLOCK)
        .write("app/models/slot.rb", SLOT)
}

#[test]
fn comparable_operators_run_on_the_emitted_ruby() {
    let run = comparable_app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("comparable passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn comparable_operators_run_on_spinel() {
    let run = comparable_app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("comparable passed"), "{}", run.stdout);
}
