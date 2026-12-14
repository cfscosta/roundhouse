//! A `db/seeds.rb` the SQL seed generator declines ships the schema
//! alone (fail closed), and `db/seed.sql` names the first statement it
//! declined, so the author knows which line to rewrite. The header said
//! only "or its seeds use a shape the generator declines".

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

fn app(seeds: &str) -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table :tags do |t|\n    t.string :name\n    t.string :color\n  end\nend\n")
        .write("app/models/tag.rb", "class Tag < ApplicationRecord\nend\n")
        .write("db/seeds.rb", seeds)
}

#[test]
fn a_declined_seed_names_its_first_declined_line() {
    let (emitted, errors) = app(
        "Tag.create!(name: \"first\")\nTag.find_or_create_by!(name: \"second\") do |tag|\n  tag.color = \"red\"\nend\n",
    )
    .emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:?}");
    let seed = std::fs::read_to_string(emitted.join("db/seed.sql")).expect("db/seed.sql");
    assert!(
        !seed.contains("INSERT INTO"),
        "a declined seed ships no rows:\n{seed}"
    );
    assert!(
        seed.contains("seeds.rb:2:\n--   Tag.find_or_create_by!(name: \"second\") do |tag|\n"),
        "the header names the declined line:\n{seed}"
    );
}

#[test]
fn a_rendered_seed_names_no_declined_line() {
    let (emitted, errors) = app("Tag.create!(name: \"first\")\n").emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:?}");
    let seed = std::fs::read_to_string(emitted.join("db/seed.sql")).expect("db/seed.sql");
    assert!(seed.contains("INSERT INTO"), "{seed}");
    assert!(!seed.contains("declines"), "{seed}");
}
