//! The native half is `spinel_toolchain/validates_computed_constants.rs`.

use super::emit_and_run;
use super::validates_computed_constants_contract as contract;

#[test]
fn options_computed_from_constants_validate_as_rails() {
    let warnings = contract::app().ingest_warnings();
    assert!(!warnings.iter().any(|w| w.contains("validates ")), "{warnings:#?}");
    let run = contract::app().run_ruby(contract::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("computed options passed"), "{}", run.stdout);
}

/// No fixed copy of a list the class changes, nor a Float bound, whose message Rails spells `1440.0`.
#[test]
fn an_option_with_no_known_value_is_still_reported() {
    for rule in [
        "MODES = %i[a b]\n  MODES << :c\n  NAMES = MODES.map(&:to_s)\n  validates :title, inclusion: { in: NAMES }",
        "NAMES = %i[a b].map(&:to_s)\n  NAMES << \"z\"\n  validates :title, inclusion: { in: NAMES }",
        "validates :id, numericality: { less_than: 1.day.in_minutes }",
    ] {
        let warnings = emit_and_run::real_blog()
            .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord\n  {rule}\n"))
            .ingest_warnings();
        assert!(warnings.iter().any(|w| w.contains("validates ") && w.contains("not supported")), "{rule}: {warnings:#?}");
    }
}
