//! CRuby hydration, lazy Dirty baseline, partial SELECT, JSON::Coder, SQL join splitting,
//! deferred SQL payload normalization, and UTC zone fast-path regressions.

#[path = "support/prerequisite.rs"]
#[allow(dead_code)]
mod prerequisite;

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "folders", force: :cascade do |t|
    t.string "name", null: false
    t.integer "notes_count", default: 0, null: false
  end

  create_table "notes", force: :cascade do |t|
    t.integer "folder_id"
    t.string "code", null: false
    t.string "title", null: false
    t.text "body"
    t.boolean "pinned", default: false, null: false
    t.float "score", default: 0.0, null: false
    t.json "meta"
    t.string "tags", default: [], array: true
    t.datetime "created_at", null: false
    t.datetime "updated_at", null: false
  end

  create_table "hooks", force: :cascade do |t|
    t.string "label", null: false
    t.string "token"
  end

  create_table "custom_inits", force: :cascade do |t|
    t.string "name", null: false
  end

  create_table "vehicles", force: :cascade do |t|
    t.string "type"
    t.string "make", null: false
  end
end
"#;

const FOLDER: &str = r#"class Folder < ApplicationRecord
  has_many :notes
end
"#;

const NOTE: &str = r#"class Note < ApplicationRecord
  belongs_to :folder, optional: true, counter_cache: true
  normalizes :code, with: ->(v) { v.strip.downcase }
  attribute :comments_total, :integer
  attribute :custom_note, :string

  def custom_note=(val)
    raise "custom writer must not run during select"
  end
end
"#;

const STAMPED: &str = r#"class Stamped < ApplicationRecord
  self.table_name = "hooks"
  def self.next_stamp
    @seq = (@seq || 0) + 1
  end
  attribute :stamp, :integer, default: -> { Stamped.next_stamp }
end
"#;

const HOOK: &str = r#"class Hook < ApplicationRecord
  after_initialize do
    if persisted? && has_attribute?(:token)
      self.token ||= "init:#{label}"
    end
  end
end
"#;

const CUSTOM_INIT_BASE: &str = r#"class CustomInitBase < ApplicationRecord
  self.abstract_class = true
  attr_reader :init_ran

  def initialize(attrs = {})
    super(attrs)
    @init_ran = true
  end
end
"#;

const CUSTOM_INIT: &str = r#"class CustomInit < CustomInitBase
end
"#;

const VEHICLE: &str = r#"class Vehicle < ApplicationRecord
end
"#;

const CAR: &str = r#"class Car < Vehicle
end
"#;

const CONTROLLER: &str = r#"class NotesController < ApplicationController
  def index
    render json: {
      ok: true,
      at: Time.utc(2026, 3, 4, 5, 6, 7),
      indifferent: ActiveSupport::HashWithIndifferentAccess.new(a: 1, b: "two"),
      safe: "<b>hi</b>".html_safe,
      nan: Float::NAN,
      inf: Float::INFINITY,
      nested: [{ custom: Note.order(:id).first&.as_json(only: [:id, :code, :title]) }]
    }
  end
end
"#;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  resources :notes, only: %i[index]\nend\n",
        )
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/folder.rb", FOLDER)
        .write("app/models/note.rb", NOTE)
        .write("app/models/stamped.rb", STAMPED)
        .write("app/models/hook.rb", HOOK)
        .write("app/models/custom_init_base.rb", CUSTOM_INIT_BASE)
        .write("app/models/custom_init.rb", CUSTOM_INIT)
        .write("app/models/vehicle.rb", VEHICLE)
        .write("app/models/car.rb", CAR)
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::API\nend\n",
        )
        .write("app/controllers/notes_controller.rb", CONTROLLER)
}

#[test]
fn direct_hydration_lazy_dirty_and_normalizes_parity() {
    app()
        .run_ruby(
            r##"
folder = Folder.create!(name: "Work")
n1 = Note.create!(
  folder_id: folder.id,
  code: "  AB-1  ",
  title: "First",
  body: "Hello",
  pinned: true,
  score: 2.5,
  meta: { "a" => 1 },
  tags: ["x", "y"]
)
raise "normalizes on create failed: #{n1.code.inspect}" unless n1.code == "ab-1"

# Direct SQL write with unnormalized value: DB fetch must NOT invoke normalizes (Rails 8.1 parity).
Db.exec("INSERT INTO notes (folder_id, code, title, body, pinned, score, meta, tags, created_at, updated_at) VALUES (#{folder.id}, '  RAW-2  ', 'Second', NULL, 0, 1.25, '{\"k\":2}', '[\"z\"]', '2026-01-01 00:00:00', '2026-01-01 00:00:00')")
raw_note = Note.where(title: "Second").first
raise "normalizes ran on DB fetch: #{raw_note.code.inspect}" unless raw_note.code == "  RAW-2  "
raise "nullable body must be nil" unless raw_note.body.nil?
raise "strict bool false for pinned" unless raw_note.pinned == false
raise "float score mismatch" unless raw_note.score == 1.25
raise "strict false for folder_loaded?" unless raw_note.folder_loaded? == false
raise "strict false for id_previously_changed?" unless raw_note.id_previously_changed? == false
raise "strict false for previously_new_record?" unless raw_note.previously_new_record? == false
raise "lazy dirty row should hold @__rh_raw_row" if raw_note.instance_variable_get(:@__rh_raw_row).nil?
raise "lazy dirty row should not eagerly materialize @__last_saved_attributes" unless raw_note.instance_variable_get(:@__last_saved_attributes).nil?

# Assignment STILL runs normalizes and triggers lazy Dirty materialization accurately.
raw_note.code = "  CLEAN-2  "
raise "normalizes on write failed: #{raw_note.code.inspect}" unless raw_note.code == "clean-2"
raise "changed? must be true" unless raw_note.changed?
raise "changes mismatch: #{raw_note.changes.inspect}" unless raw_note.changes == { "code" => ["  RAW-2  ", "clean-2"] }
raise "code_was mismatch" unless raw_note.attribute_was("code") == "  RAW-2  "
raw_note.save!
raise "changed? after save must be false" if raw_note.changed?
raise "saved_changes mismatch: #{raw_note.saved_changes.inspect}" unless raw_note.saved_changes["code"] == ["  RAW-2  ", "clean-2"]
raise "previously_was mismatch" unless raw_note.attribute_previously_was("code") == "  RAW-2  "

# In-place JSON & array mutations are detected via lazy baseline.
loaded = Note.find(n1.id)
loaded.meta["a"] = 99
raise "in-place JSON mutation not detected: #{loaded.changes.inspect}" unless loaded.changed? && loaded.changes["meta"] == [{ "a" => 1 }, { "a" => 99 }]
loaded.tags << "w"
raise "in-place array mutation not detected: #{loaded.changes.inspect}" unless loaded.changes["tags"] == [["x", "y"], ["x", "y", "w"]]
loaded.save!
reloaded = Note.find(n1.id)
raise "saved JSON/tags mismatch" unless reloaded.meta == { "a" => 99 } && reloaded.tags == ["x", "y", "w"]

# Rollback restores lazy baseline cleanly.
ActiveRecord::Base.transaction do
  reloaded.title = "Transient"
  reloaded.save!
  raise ActiveRecord::Rollback
end
raise "rollback did not restore pending change: #{reloaded.changes.inspect}" unless reloaded.changed? && reloaded.attribute_was("title") == "First"

# Dup clears lazy baseline and starts unpersisted.
fresh = Note.find(n1.id)
copy = fresh.dup
raise "dup must not be persisted" if copy.persisted?
raise "dup must clear lazy baseline" unless copy.instance_variable_get(:@__rh_raw_row).nil?

# Counter cache adjustment works on a lazily-hydrated parent.
p_loaded = Folder.find(folder.id)
raise "parent must be lazily hydrated" if p_loaded.instance_variable_get(:@__rh_raw_row).nil?
child = Note.create!(folder: p_loaded, code: "c3", title: "Third")
raise "counter cache did not increment on lazy parent: #{p_loaded.notes_count}" unless p_loaded.notes_count == 2 && !p_loaded.changed?

# after_initialize fires once on persisted record.
h = Hook.create!(label: "alpha")
Db.exec("UPDATE hooks SET token = NULL WHERE id = #{h.id}")
h_loaded = Hook.find(h.id)
raise "after_initialize on from_stmt failed: #{h_loaded.token.inspect}" unless h_loaded.token == "init:alpha"
h_partial = Hook.select(:id, :label).where(id: h.id).first
raise "after_initialize must see unselected token as absent" if h_partial.has_attribute?(:token)

# Custom initialize is NOT bypassed.
ci = CustomInit.create!(name: "x")
ci_loaded = CustomInit.find(ci.id)
raise "custom initialize was bypassed" unless ci_loaded.init_ran == true

# STI still hydrates as subclass.
car = Car.create!(make: "Honda")
v = Vehicle.find(car.id)
raise "STI subclass hydration broken: #{v.class}" unless v.is_a?(Car)

# Callable virtual-attribute default stays unchanged on Dirty checks.
sh = Hook.create!(label: "stamped")
st = Stamped.find(sh.id)
_ = st.stamp
raise "callable default made untouched record dirty: #{st.changes.inspect}" if st.changed?

# Pluck decoding by Symbol works cleanly.
plucked = Note.where(id: n1.id).pluck(:meta, :tags)
raise "pluck decode failed: #{plucked.inspect}" unless plucked == [[{ "a" => 99 }, ["x", "y", "w"]]]

puts "ok"
"##,
        )
        .assert_passes();
}

#[test]
fn partial_select_direct_hydration_cow_unloaded_aliases_and_query_cache() {
    app()
        .run_ruby(
            r##"
20.times { |i| Note.create!(code: "c#{i}", title: "Title#{i}", body: "Body#{i}", pinned: i.even?, score: i.to_f) }

# Partial SELECT allocates zero Hashes per row (excluding alias Hashes).
Note.select(:id, :title, :pinned).order(:id).limit(20).to_a
Note.select(:id, :title, :pinned).order(:id).limit(1).to_a
stat = {}
measure_hashes = lambda do |limit|
  GC.start
  GC.disable
  before = ObjectSpace.count_objects(stat)[:T_HASH]
  Note.select(:id, :title, :pinned).order(:id).limit(limit).to_a
  ObjectSpace.count_objects(stat)[:T_HASH] - before
ensure
  GC.enable
end
per_row = (measure_hashes.call(20) - measure_hashes.call(1)) / 19.0
raise "partial select allocated #{per_row} Hashes/row, want 0.0" unless per_row == 0.0

rows = Note.select(:id, :title, :pinned).order(:id).limit(2).to_a
r1, r2 = rows
raise "values mismatch" unless r1.title == "Title0" && r1.pinned == true && r2.title == "Title1" && r2.pinned == false

# Shared frozen @__unloaded_columns across rows from the same query.
u1 = r1.instance_variable_get(:@__unloaded_columns)
u2 = r2.instance_variable_get(:@__unloaded_columns)
raise "expected shared frozen @__unloaded_columns" unless u1.frozen? && u1.equal?(u2)

# Missing attribute raises on unselected column.
raised = false
begin
  r1.body
rescue ActiveModel::MissingAttributeError
  raised = true
end
raise "expected MissingAttributeError for unselected body" unless raised

# CoW _note_loaded mutates only r1 without FrozenError or leaking into r2.
r1.body = "Patched"
raise "r1.body should now be loaded" unless r1.body == "Patched" && r1.has_attribute?(:body)
raise "r2 must still have :body unloaded" if r2.has_attribute?(:body)
r1.save!
raise "r1.body save failed" unless Note.find(r1.id).body == "Patched"

# restore_attributes on a CoW partial row must not hit FrozenError.
r2.body = "Temp"
r2.restore_attributes([:body])
raise "r2 :body should be unloaded again" if r2.has_attribute?(:body)

# SQL aliases work through _hydrate_selected_all, including declared attributes with casting writers,
# while user-defined writers on declared attributes are NOT invoked during select hydration.
aliased = Note.select("notes.id, notes.title, LENGTH(notes.title) AS title_len, '007' AS comments_total, 'raw' AS custom_note").order(:id).first
raise "alias reader mismatch: #{aliased.title_len.inspect}" unless aliased.title_len == 6 && aliased[:title_len] == 6 && aliased.has_attribute?(:title_len)
raise "declared attribute cast mismatch: #{[aliased.comments_total, aliased[:comments_total]].inspect}" unless aliased.comments_total == 7 && aliased[:comments_total] == 7
raise "schema_attribute_api_names must keep custom_note" unless Note.schema_attribute_api_names.include?(:custom_note)
raise "schema_attribute_api_casting_names must exclude custom_note" if Note.schema_attribute_api_casting_names.include?(:custom_note)

# QueryCache replay works with _hydrate_selected_all.
ActiveRecord::Base.cache do
  a = Note.select(:id, :title).order(:id).limit(3).map(&:title)
  b = Note.select(:id, :title).order(:id).limit(3).map(&:title)
  raise "query cache replay mismatch: #{a.inspect} vs #{b.inspect}" unless a == b && a == %w[Title0 Title1 Title2]
end

puts "ok"
"##,
        )
        .assert_passes();
}

#[test]
fn json_coder_split_joins_lazy_sql_payload_and_utc_zone() {
    app()
        .run_ruby(
            r##"
require "json"
require_relative "app/controllers/notes_controller"
n = Note.create!(code: "  J1 ", title: "JsonNote", body: "b")

# 1. JSON::Coder fast path via controller render json:
ctrl = NotesController.new
ctrl.index
parsed = JSON.parse(ctrl.response_body)
raise "json ok mismatch" unless parsed["ok"] == true
raise "json time mismatch: #{parsed['at'].inspect}" unless parsed["at"].start_with?("2026-03-04T05:06:07")
raise "json indifferent mismatch" unless parsed["indifferent"] == { "a" => 1, "b" => "two" }
raise "json safe buffer mismatch" unless parsed["safe"] == "<b>hi</b>"
raise "json NaN must encode as null" unless parsed["nan"].nil?
raise "json Infinity must encode as null" unless parsed["inf"].nil?
raise "json nested record mismatch: #{parsed['nested'].inspect}" unless parsed["nested"][0]["custom"]["code"] == "j1"

# Key context uses to_s (not as_json), and String subclasses honor custom as_json.
key_obj = Object.new
key_obj.define_singleton_method(:to_s) { "key_name" }
key_obj.define_singleton_method(:as_json) { |_opts = nil| "wrong_key" }
custom_str_cls = Class.new(String) do
  def as_json(_opts = nil) = "display:#{self}"
end
encoded_sub = ActionController::JsonRender.encode({ key_obj => custom_str_cls.new("raw") })
raise "JSON::Coder key/String-subclass mismatch: #{encoded_sub}" unless encoded_sub == '{"key_name":"display:raw"}'

# 2. split_join_clauses fast path parity (simple, chained, comments, strings, parens, unclosed).
rel = Note.all
cases = [
  ["INNER JOIN folders ON folders.id = notes.folder_id", ["INNER JOIN folders ON folders.id = notes.folder_id"]],
  [
    "INNER JOIN folders ON folders.id = notes.folder_id LEFT OUTER JOIN hooks ON hooks.id = notes.id",
    ["INNER JOIN folders ON folders.id = notes.folder_id", "LEFT OUTER JOIN hooks ON hooks.id = notes.id"],
  ],
  [
    "LEFT JOIN (SELECT * FROM folders INNER JOIN hooks ON hooks.id = folders.id) sub ON sub.id = notes.folder_id",
    ["LEFT JOIN (SELECT * FROM folders INNER JOIN hooks ON hooks.id = folders.id) sub ON sub.id = notes.folder_id"],
  ],
  [
    "INNER JOIN folders ON folders.name = 'a JOIN b' /* LEFT JOIN c */ -- RIGHT JOIN d\n LEFT JOIN hooks ON hooks.id = notes.id",
    ["INNER JOIN folders ON folders.name = 'a JOIN b' /* LEFT JOIN c */ -- RIGHT JOIN d\n", "LEFT JOIN hooks ON hooks.id = notes.id"],
  ],
  [
    "INNER JOIN folders ON folders.id = notes.folder_id /* unclosed comment JOIN x",
    ["INNER JOIN folders ON folders.id = notes.folder_id /* unclosed comment JOIN x"],
  ],
]
cases.each do |sql, want|
  got = rel.send(:split_join_clauses, sql)
  raise "split_join_clauses mismatch for #{sql.inspect}: got #{got.inspect}, want #{want.inspect}" unless got == want
end

# 3. Normalized SQL in LazySqlPayload is visible through to_a, **payload, and [] (including frozen payloads).
captured = []
sub = ActiveSupport::Notifications.subscribe("sql.active_record") do |_name, _start, _finish, _id, payload|
  captured << payload
end
begin
  Note.count
ensure
  ActiveSupport::Notifications.unsubscribe(sub)
end
raise "no sql.active_record notification captured" if captured.empty?
payload = captured.last
raise "payload should be LazySqlPayload" unless payload.is_a?(ActiveSupport::Notifications::LazySqlPayload)
# Native Hash conversions before any indexed read must see the same normalized SQL as payload[:sql].
from_to_a = Hash[payload.to_a][:sql]
from_splat = (lambda { |**kw| kw[:sql] }).call(**payload)
payload.freeze
sql_val = payload[:sql]
binds_val = payload[:binds]
raise "to_a SQL mismatch: #{from_to_a.inspect} vs #{sql_val.inspect}" unless from_to_a == sql_val && sql_val.include?("SELECT")
raise "**payload SQL mismatch: #{from_splat.inspect} vs #{sql_val.inspect}" unless from_splat == sql_val
raise "frozen payload :binds invalid: #{binds_val.inspect}" unless binds_val.is_a?(Array)

# 4. UTC fast path in ActiveSupport.present_db / present_in_zone.
prev_zone = Time.zone
begin
  Time.zone = "UTC"
  utc_zone_name = ActiveSupport.current_zone.name
  t1 = n.created_at
  t2 = n.created_at
  raise "UTC present_db should reuse cached UTC Time" unless t1.utc? && t1.equal?(t2) && t1.time_zone.name == utc_zone_name
  utc_t = Time.utc(2026, 6, 15, 12, 30, 0)
  presented = ActiveSupport.present(utc_t)
  raise "UTC present mismatch: #{presented.inspect}" unless presented.utc? && presented == utc_t
  Time.zone = "America/New_York"
  ny = ActiveSupport.present(utc_t)
  raise "non-UTC present mismatch: #{ny.inspect} (#{ny.utc_offset})" unless ny.utc_offset == -4 * 3600 && ny.hour == 8
  ny_db = n.created_at
  raise "non-UTC present_db mismatch: #{ny_db.inspect} (#{ny_db.utc_offset})" unless ny_db.utc_offset == -4 * 3600 || ny_db.utc_offset == -5 * 3600
  raise "previous UTC Time must not be mutated" unless t1.utc? && t1.time_zone.name == utc_zone_name
ensure
  Time.zone = prev_zone
end

puts "ok"
"##,
        )
        .assert_passes();
}

#[test]
fn normalizes_hydration_and_dirty_match_rails() {
    let contract = r##"
n1 = Note.create!(code: "  AB-1  ", title: "First")
exec_sql("INSERT INTO notes (code, title, pinned, score, created_at, updated_at) VALUES ('  RAW-2  ', 'Second', 0, 1.25, '2026-01-01 00:00:00', '2026-01-01 00:00:00')")
raw_note = Note.where(title: "Second").first
fetched_code = raw_note.code
fetched_changed = raw_note.changed?
raw_note.code = "  CLEAN-2  "
assigned_code = raw_note.code
changes_before_save = raw_note.changes["code"]
raw_note.save!
saved_change = raw_note.saved_changes["code"]
reloaded_code = Note.find(raw_note.id).code
puts [n1.code, fetched_code, fetched_changed, assigned_code, changes_before_save, saved_change, reloaded_code].inspect
"##;

    let emitted = app().run_ruby(&format!("def exec_sql(sql) = Db.exec(sql)\n{contract}"));
    emitted.assert_passes();
    let emitted_line = emitted.stdout.lines().last().unwrap_or("").trim().to_string();

    let helper = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/rails_oracle.rb");
    let rails_script = format!(
        r#"
require {helper:?}
unless RailsOracle.available?("activerecord", sqlite3: ">= 2.9")
  puts "skip: Rails oracle and sqlite3 are unavailable"
  exit
end
RailsOracle.activate("activerecord", sqlite3: ">= 2.9")
require "active_record"
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
ActiveRecord::Schema.define do
  create_table "notes", force: :cascade do |t|
    t.integer "folder_id"
    t.string "code", null: false
    t.string "title", null: false
    t.text "body"
    t.boolean "pinned", default: false, null: false
    t.float "score", default: 0.0, null: false
    t.json "meta"
    t.string "tags"
    t.datetime "created_at", null: false
    t.datetime "updated_at", null: false
  end
end
class Note < ActiveRecord::Base
  normalizes :code, with: ->(v) {{ v.strip.downcase }}
end
def exec_sql(sql)
  ActiveRecord::Base.connection.execute(sql)
end
{contract}
"#
    );
    let out = emit_and_run::ruby().args(["-e", &rails_script]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let rails_stdout = String::from_utf8_lossy(&out.stdout);
    if rails_stdout.contains("skip:") {
        prerequisite::missing(rails_stdout.trim());
        return;
    }
    let rails_line = rails_stdout.lines().last().unwrap_or("").trim();
    assert_eq!(emitted_line, rails_line, "emitted vs native Rails normalizes hydration parity");
}
