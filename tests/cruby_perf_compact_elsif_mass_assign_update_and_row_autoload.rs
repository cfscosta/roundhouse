//! CRuby compact codegen & lazy Row autoloads: flat `elsif` chains,
//! table-driven O(1) `_assign_mass_attribute`, deduplicated `update`/`update!`,
//! and lazy `autoload` for synthesized `<Model>Row` classes in `app/models.rb`.

#[path = "support/prerequisite.rs"]
#[allow(dead_code)]
mod prerequisite;

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

#[test]
fn cruby_compact_elsif_mass_assign_update_dedup_and_row_autoload() {
    let run = emit_and_run::empty_app()
        .write(
            "db/schema.rb",
            r#"ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "widgets" do |t|
    t.string "code", null: false
    t.string "title", null: false
    t.string "summary"
    t.integer "count", default: 0, null: false
    t.float "weight", default: 0.0, null: false
    t.boolean "active", default: true, null: false
    t.datetime "published_at"
    t.datetime "created_at", null: false
    t.datetime "updated_at", null: false
    t.string "spare0"
    t.string "spare1"
    t.string "spare2"
    t.string "spare3"
    t.string "spare4"
    t.string "spare5"
    t.string "spare6"
    t.string "spare7"
    t.string "spare8"
    t.string "spare9"
    t.string "spare10"
    t.string "spare11"
    t.string "spare12"
    t.string "spare13"
    t.string "spare14"
    t.string "spare15"
    t.string "spare16"
    t.string "spare17"
    t.string "spare18"
    t.string "spare19"
    t.string "spare20"
    t.string "spare21"
    t.string "spare22"
    t.string "spare23"
    t.string "spare24"
    t.string "spare25"
    t.string "spare26"
    t.string "spare27"
    t.string "spare28"
    t.string "spare29"
    t.string "spare30"
    t.string "spare31"
    t.string "spare32"
    t.string "spare33"
    t.string "spare34"
    t.string "spare35"
  end

  create_table "notes" do |t|
    t.string "title"
    t.string "body"
    t.integer "stars"
    t.boolean "pinned"
    t.string "source"
  end

  create_table "groups" do |t|
    t.string "name", null: false
  end

  create_table "group_steps" do |t|
    t.integer "group_id", null: false
    t.string "label", null: false
  end
end
"#,
        )
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/note.rb", "class Note < ApplicationRecord\nend\n")
        .write(
            "app/models/widget.rb",
            r#"class Widget < ApplicationRecord
  validates :code, presence: true

  def grade
    if count >= 100
      "A"
    elsif count >= 50
      "B"
    elsif count >= 10
      "C"
    else
      "D"
    end
  end

  private

  def secret_note=(v)
    @secret_note = v
  end
end
"#,
        )
        .write(
            "app/models/group.rb",
            r#"class Group < ApplicationRecord
end
"#,
        )
        .write(
            "app/models/group/step.rb",
            r#"class Group::Step < ApplicationRecord
  self.table_name = "group_steps"
end
"#,
        )
        .run_ruby(
            r##"
def assert_eq(expected, actual, msg = nil)
  raise "#{msg || 'mismatch'}: expected #{expected.inspect}, got #{actual.inspect}" unless expected == actual
end

# 1. Synthesized *Row classes are registered via autoload and NOT eagerly loaded at boot
assert_eq(true, !Object.autoload?(:WidgetRow).nil?, "WidgetRow should be registered via autoload")
assert_eq(true, !Group.autoload?(:StepRow).nil?, "Group::StepRow should be registered via autoload on class Group")
models_rb = File.read("app/models.rb")
raise "app/models.rb should not eagerly require widget_row" if models_rb.include?('require_relative "models/widget_row"')
raise "app/models.rb should autoload WidgetRow" unless models_rb.include?("Object.autoload(:WidgetRow")

# Referencing WidgetRow and Group::StepRow transparently autoloads them
assert_eq(Class, WidgetRow.class)
assert_eq(Class, Group::StepRow.class)
assert_eq(nil, Object.autoload?(:WidgetRow), "autoload should clear after constant loads")

# 2. Emitted Ruby uses flat `elsif`, O(1) `_rh_mass_attrs`, and deduplicated `_rh_apply_update_attrs`
widget_rb = File.read("app/models/widget.rb")
assert_eq(true, widget_rb.include?("elsif self.count >= 50"), "expected flat elsif in emitted widget.rb")
assert_eq(false, widget_rb.include?("else\n    if self.count >= 50"), "expected no nested else-if")
assert_eq(true, widget_rb.include?("def self._rh_mass_attrs"), "expected table-driven _rh_mass_attrs")
assert_eq(true, widget_rb.include?("def _rh_apply_update_attrs("), "expected deduplicated _rh_apply_update_attrs")
assert_eq(false, File.read("app/models/note.rb").include?("_rh_mass_attrs"), "a model of a few columns keeps the comparisons")
note = Note.new
note.assign_attributes("title" => "T", "stars" => "3", "pinned" => "1", "source" => nil)
assert_eq(["T", nil, 3, true, nil], [note.title, note.body, note.stars, note.pinned, note.source])
wide = Widget.new
wide.assign_attributes("spare0" => "first", "spare35" => "last", "count" => "4")
assert_eq(["first", "last", 4], [wide.spare0, wide.spare35, wide.count])

# 3. Runtime parity for elsif, mass assignment (casts + temporal + private + unknown), and update / update!
w = Widget.new(
  "code" => "W1",
  "title" => "Alpha",
  "summary" => "Desc",
  "count" => "55",
  "weight" => "2.5",
  "active" => "false",
  "published_at" => Time.utc(2026, 6, 1, 10, 0, 0)
)
assert_eq("W1", w.code)
assert_eq(55, w.count)
assert_eq(2.5, w.weight)
assert_eq(false, w.active)
assert_eq(2026, w.published_at.year)
assert_eq("B", w.grade)
w.count = 120
assert_eq("A", w.grade)
w.count = 15
assert_eq("C", w.grade)
w.count = 0
assert_eq("D", w.grade)

# Unknown and private mass attributes still raise ActiveModel::UnknownAttributeError
for bad_key in ["no_such_attr", "secret_note"]
  raised_unknown = false
  begin
    w.assign_attributes(bad_key => 1)
  rescue ActiveModel::UnknownAttributeError
    raised_unknown = true
  end
  raise "expected UnknownAttributeError for #{bad_key}" unless raised_unknown
end

# update / update! deduplication preserves return values & validation errors
assert_eq(true, w.save)
assert_eq(true, w.update(title: "Beta", count: 70))
assert_eq("Beta", Widget.find(w.id).title)
assert_eq(70, Widget.find(w.id).count)

ret_bang = w.update!(title: "Gamma", count: 105)
raise "update! should return self" unless ret_bang.equal?(w)
assert_eq("Gamma", Widget.find(w.id).title)

assert_eq(false, w.update(code: ""))
raised_invalid = false
begin
  w.update!(code: "")
rescue ActiveRecord::RecordInvalid
  raised_invalid = true
end
raise "expected RecordInvalid on update! with blank code" unless raised_invalid

# Private writer + private _unknown_mass_attribute hook still raises ActiveModel::UnknownAttributeError
priv_w = Widget.new
priv_w.singleton_class.class_eval { private :title=, :_unknown_mass_attribute }
raised_priv_hook = false
begin
  priv_w.assign_attributes(title: "Blocked")
rescue ActiveModel::UnknownAttributeError
  raised_priv_hook = true
end
raise "expected UnknownAttributeError with private _unknown_mass_attribute hook" unless raised_priv_hook

puts "OK"
"##,
        );
    run.assert_passes();
}
