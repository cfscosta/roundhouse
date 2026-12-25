//! An Integer enum's write keeps its input's own type (#2068): nil or a blank is nil whatever the column allows, and
//! the INSERT is what NOT NULL refuses; an Integer is a stored value, a String a label. The answers are activerecord
//! 8.1.4's. Shared by `emit_and_run::enum_input_type` (ruby) and `spinel_toolchain::enum_input_type`.

use super::emit_and_run;

const COLUMNS: &str = "create_table \"plain_widgets\", force: :cascade do |t|\n    t.integer \"status\", null: false\n  end\n\n  create_table \"widgets\", force: :cascade do |t|\n    t.integer \"status\", default: 0, null: false\n    t.integer \"kind\"\n    t.integer \"level\"\n    t.string \"tone\"\n  end\n\n  create_table \"articles\", force: :cascade do |t|";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", COLUMNS)
        .write("app/models/plain_widget.rb", "class PlainWidget < ApplicationRecord\n  enum :status, %i[draft archived]\nend\n")
        .write(
            "app/models/widget.rb",
            "class Widget < ApplicationRecord\n  enum :status, %i[draft archived]\n  enum :kind, { other: 1, \"1\" => 0 }, prefix: true\n  enum :level, { low: 0, high: 1 }\n  enum :tone, { soft: \"s\", loud: \"l\" }\n\n  def level=(value)\n    super(value == \"top\" ? \"high\" : value)\n  end\n\n  def tone=(value)\n    super\n  end\nend\n",
        )
}

pub const SCRIPT: &str = r##"def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
def raised
  yield
  "nothing"
rescue ActiveRecord::NotNullViolation
  "NotNullViolation"
rescue ArgumentError => e
  e.message
end
check("no default", PlainWidget.new.status, nil)
check("no default, new", PlainWidget.new(status: nil).status, nil)
check("no default, saved", raised { PlainWidget.new.save }, "NotNullViolation")
check("the column's default", Widget.new.status, "draft")
check("new with nil", Widget.new(status: nil).status, nil)
check("new with a blank", Widget.new(status: "").status, nil)
w = Widget.new
w.status = nil
check("assigned nil", [w.status, w.draft?, w[:status]], [nil, false, nil])
w.status = 0
check("the value 0", w.status, "draft")
w[:status] = nil
check("[]= nil", w.status, nil)
w.assign_attributes(status: "archived")
check("a label", w.status, "archived")
check("create with nil", raised { Widget.create(status: nil) }, "NotNullViolation")
check("nothing stored", Widget.count, 0)
w.save!
check("update to nil", raised { w.update(status: nil) }, "NotNullViolation")
check("the row keeps its value", Widget.find(w.id).status, "archived")
check("an Integer is a value", Widget.new(kind: 1).kind, "other")
check("a String is a label", Widget.new(kind: "1").kind, "1")
w = Widget.create!(kind: 1)
check("created", Widget.find(w.id).kind, "other")
w.update(kind: "1")
check("updated by label", Widget.find(w.id).kind, "1")
w.update(kind: 1)
check("updated by value", Widget.find(w.id).kind, "other")
w[:kind] = 0
check("[]= by value", w.kind, "1")
check("a value's text is no label", raised { Widget.new(status: "1") }, "'1' is not a valid status")
check("an unknown value", raised { Widget.new(status: 7) }, "'7' is not a valid status")
check("a writer's super casts", [Widget.new(level: "low").level, Widget.new(level: "top").level, Widget.new(level: 1).level, Widget.new(tone: :loud).tone], ["low", "high", "high", "loud"])
w.level = :high
w.tone = "soft"
w.save!
check("a writer's super, saved", [Widget.find(w.id).level, Widget.find(w.id).tone, Widget.where(level: 1, tone: "soft").count], ["high", "soft", 1])
w.update_columns(status: "1")
check("update_columns casts as the column", Widget.find(w.id).status, "archived")
w.update_column(:status, "0")
check("update_column too", Widget.find(w.id).status, "draft")
puts "enum input passed"
"##;
