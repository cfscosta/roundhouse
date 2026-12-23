//! activerecord-import's `Model.import` / `import!` (`runtime/gems/activerecord_import/activerecord_import.rb`, `lower::activerecord_import`).

use super::activerecord_import_app::{CONFLICTS, RECORDS, ROWS, app};

#[test]
fn records_are_validated_and_written_as_the_gem_does() {
    app().run_ruby(RECORDS).assert_passes();
}

#[test]
fn a_duplicate_key_updates_what_the_gem_updates() {
    app().run_ruby(CONFLICTS).assert_passes();
}

#[test]
fn hashes_and_rows_are_cast_as_an_assignment() {
    app().run_ruby(ROWS).assert_passes();
}

#[test]
fn an_option_the_runtime_lacks_is_reported() {
    let errors = app()
        .write("app/models/runner.rb", "class Runner\n  def run(options)\n    Tag.import([Tag.new], recursive: true)\n    Tag.import([Tag.new], **options)\n  end\nend\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("`recursive:` option is not modeled")), "{errors:#?}");
    assert!(errors.iter().any(|e| e.contains("whose names are not written out")), "{errors:#?}");
}

/// Without the gem, or with a method of its own, the name means nothing special and nothing ships.
#[test]
fn only_a_call_the_gem_answers_brings_the_runtime() {
    let (emitted, _) = app().write("Gemfile.lock", "GEM\n  specs:\n\nDEPENDENCIES\n").emit(roundhouse::project::BuildTarget::Ruby);
    assert!(!emitted.join("runtime/gems/activerecord_import").exists());

    let own = "class Tag < ApplicationRecord\n  belongs_to :team\n\n  def self.import(text)\n    text.length\n  end\nend\n";
    let (emitted, errors) = app()
        .write("app/models/tag.rb", own)
        .write("app/models/loader.rb", "class Loader\nend\n")
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(!emitted.join("runtime/gems/activerecord_import").exists());
    assert!(!std::fs::read_to_string(emitted.join("app/models/tag.rb")).unwrap().contains("_import_validating?"));
}

/// The gem's own code never loads beside this one: the tree names neither it nor its file.
#[test]
fn the_ruby_tree_does_not_load_the_real_gem_too() {
    let (emitted, errors) = app().emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(emitted.join("runtime/gems/activerecord_import/activerecord_import.rb").exists());
    for file in ["Gemfile", "boot.rb"] {
        assert!(!std::fs::read_to_string(emitted.join(file)).unwrap().contains("activerecord-import"), "{file}");
    }
}
