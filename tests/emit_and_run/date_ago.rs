//! The Ruby half of `support/date_ago_app.rs`.

use super::date_ago_app::{app, script};

#[test]
fn ago_and_since_answer_as_rails() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("ago and since passed"), "{}", run.stdout);
}

/// Ruby raises for a Range between the two that is no condition's value.
#[test]
fn a_range_from_a_time_to_a_date_elsewhere_is_reported() {
    for body in ["(day.ago(1.month)..day).cover?(time)", "where.not(at: day.ago(1.month)..day).count"] {
        let (_tree, errors) = app()
            .edit("app/models/item.rb", "  def self.day = Date.new(2025, 3, 31)\n", &format!("  def self.day = Date.new(2025, 3, 31)\n  def self.asked = {body}\n"))
            .emit(roundhouse::project::BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("a Range between a Time and a Date")), "{body}: {errors:#?}");
    }
}
