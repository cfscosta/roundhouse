//! `… if column_names.include?("x")` in a model's body: `db/schema.rb` answers it, and the branch Rails runs is the body's.

use super::emit_and_run::{Overlay, real_blog};

fn app(body: &str) -> Overlay {
    real_blog().write("app/models/note.rb", &format!("class Note < ApplicationRecord\n  self.table_name = \"articles\"\n{body}end\n"))
}

#[test]
fn the_branch_the_schema_picks_is_the_bodys_own() {
    app(
        r#"  validates :title, inclusion: { in: %w[a b] } if column_names.include?("title")
  validates :missing, presence: true if column_names.include?("missing")
  if table_exists? && columns_hash.key?("body")
    # Kept with its comment.
    enum :body, { short: "s", long: "l" }, prefix: :body
    scope :shorts, -> { where(body: "s") }
  else
    acts_as_nothing
  end
  acts_as_nothing unless self.column_names.include?("title")

  def self.found = line_of_this
  def self.column_names_for_export = []
  def self.line_of_this = __LINE__
"#,
    )
    .run_ruby(
        r#"note = Note.create!(title: "a", body: "short")
raise "enum" unless note.body_short? && !note.body_long? && Note.shorts.count == 1
raise "validation" if Note.new(title: "c", body: "short").valid?
raise Note.found.to_s unless Note.found == 16
"#,
    )
    .assert_passes();
}

#[test]
fn a_condition_the_schema_does_not_settle_stays_reported() {
    for body in [
        "  validates :title, presence: true if column_names.include?(ENV[\"COLUMN\"])\n",
        "  validates :title, presence: true if column_names.include?(\"title\") && ENV[\"STRICT\"]\n",
        "  validates :title, presence: { message: <<~TEXT } if column_names.include?(\"missing\")\n    is needed\n  TEXT\n",
        "  def self.table_exists? = false\n  validates :title, presence: true if table_exists?\n",
        "  if column_names.include?(\"title\")\n    validates :title, presence: { message: <<~TEXT }\n      is needed\n    TEXT\n  end\n",
        "  include Module.new\n  validates :title, presence: true if column_names.include?(\"title\")\n",
        // Rails' list leaves the ignored one out.
        "  self.only_columns = [\"id\"]\n  validates :title, presence: true if column_names.include?(\"title\")\n",
        "  self.ignored_columns = [\"title\"]\n  validates :title, presence: true if column_names.include?(\"title\")\n",
    ] {
        let errors = app(body).check_errors();
        assert!(errors.iter().any(|e| e.contains("validates")), "{body}: {errors:#?}");
    }
}

#[test]
fn a_column_a_parent_ignores_is_not_the_schemas_to_answer() {
    let errors = app("  validates :title, presence: true if column_names.include?(\"title\")\n")
        .edit("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n", "class ApplicationRecord < ActiveRecord::Base\n  self.ignored_columns = [\"title\"]\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("validates")), "{errors:#?}");
}

/// `notes` is asked there, not the table named below it.
#[test]
fn a_condition_before_the_table_name_stays_reported() {
    let errors = real_blog()
        .write("app/models/note.rb", "class Note < ApplicationRecord\n  validates :title, presence: true if column_names.include?(\"title\")\n  self.table_name = \"articles\"\n\n  def self.column_names_for_export = []\nend\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("validates")), "{errors:#?}");
}

#[test]
fn a_column_an_initializer_ignores_is_not_the_schemas_to_answer() {
    let errors = app("  validates :title, presence: true if column_names.include?(\"title\")\n")
        .write("config/initializers/columns.rb", "Rails.application.config.to_prepare do\n  ApplicationRecord.ignored_columns = [\"title\"]\nend\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("validates")), "{errors:#?}");
}

/// active_hash has a `column_names` of its own; an unrelated class's is not the model's.
#[test]
fn another_classs_own_answer_is_not_the_models() {
    let body = "  validates :title, presence: true if column_names.include?(\"title\")\n";
    let list = "module Fixed\n  class Base\n    def self.column_names = []\n  end\nend\n";
    let errors = app(body).write("app/models/fixed.rb", list).check_errors();
    assert!(errors.is_empty(), "{errors:#?}");
    let errors = app(&format!("  extend Answers\n{body}")).write("app/models/answers.rb", "module Answers\n  def column_names = []\nend\n").check_errors();
    assert!(errors.iter().any(|e| e.contains("validates")), "{errors:#?}");
}
