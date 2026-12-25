//! The expected values are Ruby 4.0.9's with ActiveModel 8.1.4.

use super::emit_and_run;

const ENTRY: &str = r#"class Entry
  include ActiveModel::Model

  def initialize
    @h = {}
  end

  def []=(k, v)
    @h[k] = [v]
  end

  def [](k)
    @h[k] || []
  end

  def distinguished
    self[:dn].first.to_s
  end
end
"#;

const NOTE: &str = r#"class Note
  include ActiveModel::Model

  attr_accessor :subject

  validates :subject, presence: true
end
"#;

// The nearer `Admin::BaseForm` is Active Record's; the top-level one of the name is not.
const MEMO: &str = r#"module Admin
  class Memo < BaseForm
    self.table_name = "memos"
  end
end
"#;

pub const SCRIPT: &str = r#"entry = Entry.new
entry[:dn] = "cn=x"
got = [entry.distinguished, Entry.new.distinguished]
raise got.inspect unless got == ["cn=x", ""]
note = Note.new(subject: "s")
raise "note" unless note.subject == "s" && note.valid? && !Note.new.valid? && !note.persisted?
raise "note answers the table's column" if note.respond_to?(:pinned)
memo = Admin::Memo.new(subject: "kept")
raise "memo" unless memo.subject == "kept" && Admin::Memo.table_name == "memos"
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "db/schema.rb",
            "  create_table \"comments\"",
            "  create_table \"entries\", force: :cascade do |t|\n    t.string \"dn\"\n  end\n\n  create_table \"notes\", force: :cascade do |t|\n    t.boolean \"pinned\"\n  end\n\n  create_table \"memos\", force: :cascade do |t|\n    t.string \"subject\"\n  end\n\n  create_table \"comments\"",
        )
        .write("app/models/entry.rb", ENTRY)
        .write("app/models/note.rb", NOTE)
        .write("app/models/base_form.rb", "class BaseForm\n  include ActiveModel::Model\nend\n")
        .write("app/models/admin/base_form.rb", "module Admin\n  class BaseForm < ApplicationRecord\n    self.abstract_class = true\n  end\nend\n")
        .write("app/models/admin/memo.rb", MEMO)
}
