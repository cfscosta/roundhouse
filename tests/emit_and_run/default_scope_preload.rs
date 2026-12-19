//! `includes` / `preload` of a belongs_to whose target has a
//! `default_scope` loads the targets in one query and answers nil for a
//! row the scope hides, as Rails' preloader does. The compiled
//! `_preload_dispatch` had no arm for such an association, so the preload
//! did nothing and each record read its own. The answers and the numbers
//! of queries are Rails 8.1's (`bin/rails runner`).

use super::emit_and_run;

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "makers", force: :cascade do |t|
    t.string "name"
    t.boolean "gone", default: false, null: false
  end
  create_table "gadgets", force: :cascade do |t|
    t.string "name"
    t.integer "maker_id"
    t.datetime "archived_at"
  end
  create_table "notes", force: :cascade do |t|
    t.integer "gadget_id"
    t.string "body"
  end
end
"##;

const PROBE: &str = r##"module Probe
  def self.queries
    count = 0
    counter = ->(event) { count += 1 unless event.payload[:name] == "SCHEMA" }
    ActiveSupport::Notifications.subscribed(counter, "sql.active_record") { yield }
    count
  end

  def self.names(notes) = notes.map { |note| [ note.gadget&.name, note.gadget&.maker&.name ] }

  def self.run
    [ Note.includes(:gadget), Note.preload(gadget: :maker) ].map do |notes|
      read = nil
      [ queries { read = names(notes.order(:id)) }, read ]
    end
  end
end
"##;

const SCRIPT: &str = r##"ann = Maker.create!(name: "ann")
bob = Maker.create!(name: "bob", gone: true)
a = Gadget.create!(name: "a", maker_id: ann.id)
b = Gadget.create!(name: "b", maker_id: bob.id)
c = Gadget.create!(name: "c", maker_id: ann.id, archived_at: Time.now)
[a, b, c, a, a].each { |gadget| Note.create!(gadget_id: gadget.id, body: "n") }
names = [["a", "ann"], ["b", nil], [nil, nil], ["a", "ann"], ["a", "ann"]]
got = Probe.run
raise "got: #{got.inspect}" unless got.map(&:last) == [names, names]
# Notes, gadgets, then a maker for each of the two gadgets; notes, gadgets, makers.
raise "queries: #{got.map(&:first).inspect}" unless got.map(&:first) == [4, 3]
puts "probe passed"
"##;

#[test]
fn a_belongs_to_with_a_default_scoped_target_preloads_like_rails() {
    let run = emit_and_run::empty_app()
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write("db/schema.rb", SCHEMA)
        .write("app/models/maker.rb", "class Maker < ApplicationRecord\n  default_scope { where(gone: false) }\nend\n")
        .write(
            "app/models/gadget.rb",
            "class Gadget < ApplicationRecord\n  belongs_to :maker, optional: true\n  default_scope { where(archived_at: nil) }\nend\n",
        )
        .write("app/models/note.rb", "class Note < ApplicationRecord\n  belongs_to :gadget, optional: true\nend\n")
        .write("app/models/probe.rb", PROBE)
        .run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}
