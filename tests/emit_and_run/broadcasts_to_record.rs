//! `broadcasts_to :entry` sends a note's create, update and destroy to its entry's stream, the one
//! `turbo_stream_from @entry` subscribes to. The expected streams and targets are what turbo-rails 2.0.23 sent on
//! Rails 8.1.4 for the same declarations.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

fn app(declaration: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "db/schema.rb",
            "  create_table \"comments\"",
            "  create_table \"entries\", force: :cascade do |t|\n    t.string \"name\"\n  end\n\n  create_table \"notes\", force: :cascade do |t|\n    t.integer \"entry_id\"\n    t.string \"kind\"\n    t.string \"body\"\n  end\n\n  create_table \"comments\"",
        )
        .write("app/models/entry.rb", "class Entry < ApplicationRecord\n  has_many :notes, dependent: :destroy\nend\n")
        .write(
            "app/models/note.rb",
            &format!("class Note < ApplicationRecord\n  belongs_to :entry, optional: true\n  {declaration}\n\n  after_create_commit {{ self.class.created << body }}\n\n  def self.created\n    @created ||= []\n  end\nend\n"),
        )
        .write("app/views/notes/_note.html.erb", "<div id=\"<%= dom_id(note) %>\"><%= note.body %></div>\n")
        .write(
            "app/controllers/entries_controller.rb",
            "class EntriesController < ApplicationController\n  def show\n    @entry = Entry.find_by(id: params[:id])\n  end\nend\n",
        )
        .write("app/views/entries/show.html.erb", "<%= turbo_stream_from @entry if @entry %>\n")
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :entries, only: [ :show ]\n")
}

/// Saves, updates and destroys a note of an entry, then saves one without; `<E>` and `<N>` are the two ids.
fn sent(declaration: &str, expected: &str) {
    let run = app(declaration).run_ruby(&format!(
        r##"entry = Entry.create!(name: "first")
other = Entry.create!(name: "second")
Note.create!(entry: other, kind: "k 1", body: "skew the ids")
Broadcasts.reset_log!
note = Note.create!(entry: other, kind: "k 1", body: "one")
note.update!(body: "two")
note.destroy!
Note.create!(kind: "", body: "alone")
got = Broadcasts.log.map {{ |e| "#{{e[:stream]}} #{{e[:action]}} #{{e[:target]}}" }}
got = got.map {{ |l| l.gsub(other.to_gid_param, "<E>").gsub(note.to_gid_param, "<N>").gsub("note_#{{note.id}}", "note_N").gsub("entry_#{{other.id}}", "entry_E") }}
raise got.inspect unless got == {expected}
raise Note.created.inspect unless Note.created.last == "alone"
puts "sent"
"##
    ));
    run.assert_passes();
    assert!(run.stdout.contains("sent"), "{}", run.stdout);
}

#[test]
fn an_association_names_the_records_stream() {
    let expected = r#"["<E> append notes", "<E> replace note_N", "<E> remove note_N"]"#;
    sent("broadcasts_to :entry", expected);
    sent("broadcasts_to \"entry\"", expected);
    sent("broadcasts_to ->(note) { note.entry }", expected);
}

#[test]
fn a_column_names_the_stream_and_a_blank_one_sends_nothing() {
    let expected = r#"["k 1 append notes", "k 1 replace note_N", "k 1 remove note_N"]"#;
    sent("broadcasts_to :kind", expected);
    sent("broadcasts_to ->(note) { note.kind }", expected);
}

#[test]
fn the_create_target_is_the_plural_model_name_or_the_one_given() {
    sent(
        "broadcasts_to ->(note) { \"entry_#{note.entry_id}_notes\" }",
        r#"["entry_E_notes append notes", "entry_E_notes replace note_N", "entry_E_notes remove note_N", "entry__notes append notes"]"#,
    );
    sent(
        "broadcasts_to :entry, inserts_by: :prepend, target: ->(note) { \"list_#{note.kind}\" }",
        r#"["<E> prepend list_k 1", "<E> replace note_N", "<E> remove note_N"]"#,
    );
    sent("broadcasts_to :entry, target: :pile", r#"["<E> append pile", "<E> replace note_N", "<E> remove note_N"]"#);
}

#[test]
fn destroying_the_entry_removes_its_notes_from_its_stream() {
    let run = app("broadcasts_to :entry").run_ruby(
        r##"entry = Entry.create!(name: "first")
notes = [Note.create!(entry: entry, body: "a"), Note.create!(entry: entry, body: "b")]
Broadcasts.reset_log!
entry.destroy!
got = Broadcasts.log.map { |e| [e[:stream], e[:action].to_s, e[:target]] }
want = notes.map { |n| [entry.to_gid_param, "remove", "note_#{n.id}"] }
raise got.inspect unless got == want
"##,
    );
    run.assert_passes();
}

#[test]
fn the_page_subscribes_to_the_stream_the_note_is_sent_to() {
    app("broadcasts_to :entry")
        .write(
            "test/controllers/entries_controller_test.rb",
            r##"require "test_helper"

class EntriesControllerTest < ActionDispatch::IntegrationTest
  include Turbo::Streams::StreamName

  test "the page's stream is the note's" do
    entry = Entry.create!(name: "first")
    Broadcasts.reset_log!
    Note.create!(entry: entry, body: "one")
    streams = Broadcasts.log.map { |e| e[:stream] }
    assert_equal [ entry.to_gid_param ], streams
    get entry_url(entry)
    assert_select "turbo-cable-stream-source[signed-stream-name='#{signed_stream_name(streams.first)}']"
  end
end
"##,
        )
        .run_test("test/controllers/entries_controller_test.rb")
        .assert_passes();
}

#[test]
fn a_form_whose_stream_is_not_known_stays_an_error() {
    for (declaration, reason) in [
        ("broadcasts_to \"board\"", "its stream is not known"),
        ("broadcasts_to :nothing", "its stream is not known"),
        ("broadcasts_to ->(note) { [ note.entry, :notes ] }", "its stream is not known"),
        ("broadcasts_to ->(note) { stream_key(note) }", "calls a method of the class"),
        ("broadcasts_to -> { \"notes\" }", "does not take the record alone"),
        ("broadcasts_to :entry, partial: \"notes/row\"", "option `partial:`"),
        ("broadcasts_to :entry, target: ->(note) { note.entry }", "`target:` is not known"),
    ] {
        let errors = app(declaration).check_errors();
        assert!(errors.iter().any(|e| e.contains("`broadcasts_to` in the body of `Note`") && e.contains(reason)), "{declaration}: {errors:#?}");
    }
}

#[test]
fn a_record_stream_is_refused_where_models_have_no_gid_param() {
    for target in [BuildTarget::Typescript, BuildTarget::Rust, BuildTarget::Go, BuildTarget::Python, BuildTarget::Crystal] {
        let refused = |declaration: &str| {
            let (_tree, errors) = app(declaration).emit(target);
            errors.iter().any(|e| e.contains("its stream is a record"))
        };
        assert!(refused("broadcasts_to :entry"), "{target:?}");
        assert!(refused("broadcasts_to ->(note) { note.entry }"), "{target:?}");
        assert!(!refused("broadcasts_to ->(note) { \"notes_#{note.kind}\" }"), "{target:?}");
    }
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn an_association_names_the_records_stream_on_spinel() {
    app("broadcasts_to :entry")
        .run_spinel_with_db(
            r##"entry = Entry.create!(name: "first")
Broadcasts.reset_log!
note = Note.create!(entry: entry, body: "one")
note.destroy!
Note.create!(body: "alone")
got = Broadcasts.log.map { |e| "#{e[:stream]} #{e[:action]} #{e[:target]}" }
want = ["#{entry.to_gid_param} append notes", "#{entry.to_gid_param} remove note_#{note.id}"]
raise got.inspect unless got == want
puts "sent""##,
        )
        .assert_passes();
}
