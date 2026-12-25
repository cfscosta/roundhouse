//! See `support/enum_input_type_app.rs`.

use super::enum_input_type_app::{SCRIPT, app};
use roundhouse::project::BuildTarget;

#[test]
fn an_enum_write_keeps_its_input_s_type() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("enum input passed"), "{}", run.stdout);
}

/// A strict target casts the input as text, which cannot tell the Integer 1 from the label "1".
#[test]
fn a_strict_target_reports_a_label_that_spells_a_value() {
    let warnings: Vec<String> = app().lowering_warnings(BuildTarget::Go).into_iter().map(|d| d.message).collect();
    assert!(warnings.iter().any(|w| w.contains("enum :kind") && w.contains("spells another label's value")), "{warnings:#?}");
    assert!(!warnings.iter().any(|w| w.contains("enum :status")), "{warnings:#?}");
}
