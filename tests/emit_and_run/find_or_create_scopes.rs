//! The Ruby half of `support/find_or_create_scopes_app.rs`.

use super::find_or_create_scopes_app::{app, script};

#[test]
fn a_find_or_create_left_to_the_runtime_answers_as_rails() {
    let run = app().run_ruby(&script());
    run.assert_passes();
    assert!(run.stdout.contains("find-or-create scopes passed"), "{}", run.stdout);
}

/// The strict targets keep the report the runtime's answer took off the Ruby family.
#[test]
fn a_strict_target_still_reports_one() {
    let (_tree, errors) = app().emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("find-or-create")), "{errors:#?}");
}

/// A called value of a polymorphic key says its class only when it runs: the key is not taken for its id column.
#[test]
fn a_polymorphic_key_keeps_its_type() {
    let run = app()
        .edit("db/schema.rb", "  create_table(:owners)", "  create_table(:notes) { |t| t.string :subject_type; t.integer :subject_id }\n  create_table(:owners)")
        .write(
            "app/models/note.rb",
            "class Note < ApplicationRecord\n  belongs_to :subject, polymorphic: true\n\n  def self.about(id) = Note.find_or_initialize_by(subject: Owner.find(id))\nend\n",
        )
        .run_ruby(
            r#"
owner = Owner.create!(name: "o")
Note.create!(subject: Thing.create!(owner: owner, name: "t"))
note = Note.about(owner.id)
raise "took another class's note" if note.persisted?
raise note.inspect unless note.subject_type == "Owner" && note.subject_id == owner.id
"#,
        );
    run.assert_passes();
}

/// A class of its own that names a method so is not the model's finder.
#[test]
fn an_ordinary_class_keeps_its_own_method_on_a_strict_target() {
    let own = app()
        .write("app/models/thing.rb", "class Thing < ApplicationRecord\nend\n")
        .write("app/models/owner.rb", "class Owner < ApplicationRecord\n  def self.ask = Registry.find_or_create_by!(\"key\")\nend\n")
        .write("app/models/registry.rb", "class Registry\n  def self.find_or_create_by!(name) = name.upcase\nend\n");
    let (_tree, errors) = own.emit(roundhouse::project::BuildTarget::Rust);
    assert!(!errors.iter().any(|e| e.contains("find-or-create")), "{errors:#?}");
}
