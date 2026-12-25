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
        .write("app/models/note.rb", "class Note < ApplicationRecord\nend\n")
        .write("app/models/registry.rb", "class Registry\n  def self.find_or_create_by!(name) = name.upcase\nend\n");
    let (_tree, errors) = own.emit(roundhouse::project::BuildTarget::Rust);
    assert!(!errors.iter().any(|e| e.contains("find-or-create")), "{errors:#?}");
}

/// Nor does another method that starts with the name, or one on the instance, stand for it.
#[test]
fn a_method_of_a_longer_name_does_not_take_the_report_off() {
    let (_tree, errors) = app()
        .write("app/models/owner.rb", "class Owner < ApplicationRecord\nend\n")
        .write("app/models/note.rb", "class Note < ApplicationRecord\nend\n")
        .write(
            "app/models/thing.rb",
            "class Thing < ApplicationRecord\n  def self.find_or_create_by_name(name) = [Thing.find_or_create_by!(name: name)]\n  def find_or_create_by!(name) = name\nend\n",
        )
        .emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("find-or-create")), "{errors:#?}");
}

/// A `belongs_to` that holds another column of its record: the lookup would read the record's id.
#[test]
fn a_key_that_holds_another_column_is_reported() {
    for call in ["Thing.find_or_create_by!(keeper: keeper, name: name)", "[Thing.find_or_create_by!(keeper: keeper, name: name)]"] {
        let (_tree, errors) = app()
            .write(
                "app/models/thing.rb",
                &format!(
                    "class Thing < ApplicationRecord\n  belongs_to :owner\n  belongs_to :keeper, class_name: \"Owner\", foreign_key: :owner_token, primary_key: :token\n\n  def self.kept(keeper, name)\n    {call}\n  end\nend\n"
                ),
            )
            .edit("app/models/owner.rb", "  has_many :coded, class_name: \"Thing\", primary_key: :token, foreign_key: :owner_token\n", "")
            .emit(roundhouse::project::BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("find-or-create")), "{call}: {errors:#?}");
    }
}

/// A list held across the call takes the record it made, and not one it found.
#[test]
fn a_held_list_takes_what_it_creates() {
    let run = app().run_ruby(
        r#"
owner = Owner.create!(name: "o")
Thing.create!(owner: owner, name: "a")
held = owner.things
raise held.map(&:name).inspect unless held.map(&:name) == ["a"]
held.find_or_create_by!(name: "b")
held.find_or_create_by(name: "c")
Thing.create!(owner: owner, name: "d")
held.find_or_create_by!(name: "d")
held.find_or_create_by!(name: "a")
raise held.map(&:name).inspect unless held.map(&:name) == ["a", "b", "c"]
"#,
    );
    run.assert_passes();
}
