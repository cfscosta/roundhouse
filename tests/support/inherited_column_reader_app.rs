//! A method a class between the model and `ActiveRecord::Base` defines with a column's name (#1822), itself or through
//! a module it includes, is the one Rails calls: no attribute method is generated over it, and the column stays
//! readable through `[]`. The answers are activerecord 8.1.4's. Shared by `emit_and_run::inherited_column_reader`
//! (ruby) and `spinel_toolchain::inherited_column_reader`.

use super::emit_and_run;

const APPLICATION_RECORD: &str = r#"class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class
  include Shout

  def body
    "inherited body"
  end

  private

  def secret
    "hidden"
  end
end
"#;

const SHOUT: &str = "module Shout\n  def title\n    \"shout\"\n  end\n\n  def flag?\n    false\n  end\nend\n";

const WIDGET: &str = "class Widget < ApplicationRecord\n  alias_attribute :text, :body\n\n  def rank\n    super.to_i + 1\n  end\nend\n";

const GADGET: &str = "class Gadget < Widget\n  def title\n    super + \"!\"\n  end\nend\n";

const COLUMNS: &str = "create_table \"widgets\", force: :cascade do |t|\n    t.string \"title\"\n    t.text \"body\"\n    t.integer \"rank\"\n    t.boolean \"flag\"\n    t.string \"secret\"\n    t.string \"type\"\n  end\n\n  create_table \"articles\", force: :cascade do |t|";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", COLUMNS)
        .write("app/models/application_record.rb", APPLICATION_RECORD)
        .write("app/models/concerns/shout.rb", SHOUT)
        .write("app/models/widget.rb", WIDGET)
        .write("app/models/gadget.rb", GADGET)
        .edit("db/schema.rb", "create_table \"widgets\"", "create_table \"gizmos\", force: :cascade do |t|\n    t.text \"body\"\n  end\n\n  create_table \"widgets\"")
        .write("app/models/gizmo.rb", "class Gizmo < ApplicationRecord\n  def custom = \"custom\"\n  alias body custom\nend\n")
}

pub const SCRIPT: &str = r##"def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
w = Widget.new(title: "t", body: "column text", rank: 1, flag: true)
check("the parent's reader", w.body, "inherited body")
check("a module's", w.title, "shout")
check("a module's predicate", [w.flag, w.flag?], [true, false])
check("the column", [w[:body], w[:title]], ["column text", "t"])
check("an alias reads the column", w.text, "column text")
check("the model's own reader", w.rank, 2)
w.body = "written"
check("the writer", [w.body, w[:body]], ["inherited body", "written"])
w.save!
found = Widget.find(w.id)
check("a loaded row", [found.title, found.body, found[:title], found[:body], found.rank], ["shout", "inherited body", "t", "written", 2])
g = Gadget.create!(title: "q", body: "r")
check("an STI subclass", [g.title, g.body, g[:title]], ["shout!", "inherited body", "q"])
check("an alias the model gives", Gizmo.new(body: "x").body, "custom")
puts "inherited readers passed"
"##;
