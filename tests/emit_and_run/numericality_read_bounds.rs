//! See `support/numericality_read_bounds_app.rs`.

use super::numericality_read_bounds_app::{SCRIPT, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_numericality_bound_is_read_on_the_record() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("read bounds passed"), "{}", run.stdout);
}

/// The strict targets parse no bound as Rails does: the rule is dropped with its warning, and a Float written out is not.
#[test]
fn a_strict_target_reports_a_bound_the_record_answers() {
    let warnings: Vec<String> = app().lowering_warnings(BuildTarget::Go).into_iter().map(|d| d.message).collect();
    for construct in ["validates :price, numericality: equal_to:", "validates :amount, numericality: other_than:", "validates :big, numericality: greater_than:"] {
        assert!(warnings.iter().any(|w| w.contains(construct) && w.contains("validation option not lowered")), "{construct}: {warnings:#?}");
    }
    assert!(!warnings.iter().any(|w| w.contains(":ratio, numericality: equal_to:")), "{warnings:#?}");
}
