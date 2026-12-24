//! Behavioral pins for four silent lowerings.
//!
//! Each one can be deleted or simplified and leave `check` quiet while
//! the emitted program sums the wrong column, renders the wrong
//! partial, captures in the wrong order, or drops a password that a
//! later `valid?` still accepts. A one-hop `render partial:` through
//! the parent controller is already pinned in `emit_and_run.rs`; the
//! partial test here is the hop the one-level walk misses, and the
//! keyword form that must stay in its own directory.

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\n  layout false\nend\n",
        )
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
}

fn schema(tables: &str) -> String {
    format!("ActiveRecord::Schema.define do\n{tables}end\n")
}

/// `sum(:col)` on a has_many is SQL whatever the list holds, as in Rails:
/// the records of an unsaved owner count for nothing, and one built on a
/// saved owner is not among the rows.
#[test]
fn symbol_sum_of_a_has_many_is_the_tables() {
    let run = app()
        .write(
            "db/schema.rb",
            &schema(
                "  create_table \"articles\", force: :cascade do |t|\n    t.integer \"score\", default: 0, null: false\n  end\n  create_table \"comments\", force: :cascade do |t|\n    t.integer \"article_id\"\n    t.integer \"score\", default: 0, null: false\n  end\n  create_table \"notes\", force: :cascade do |t|\n    t.string \"subject_type\"\n    t.integer \"subject_id\"\n    t.integer \"score\", default: 0, null: false\n  end\n",
            ),
        )
        .write(
            "app/models/article.rb",
            r#"class Article < ApplicationRecord
  has_many :comments
  has_many :notes, as: :subject

  def stage_pair
    self.comments = [Comment.new(score: 2), Comment.new(score: 3)]
  end

  def scored_total
    comments.sum(:score)
  end

  def other_totals
    [self.comments.sum(:score), comments.sum("score"), notes.sum(:score)]
  end
end
"#,
        )
        .write("app/models/note.rb", "class Note < ApplicationRecord\n  belongs_to :subject, polymorphic: true\nend\n")
        .write("app/models/comment.rb", "class Comment < ApplicationRecord\n  belongs_to :article\nend\n")
        .run_ruby(
            r#"
article = Article.new(score: 0)
article.stage_pair
total = article.scored_total
raise "staged sum #{total.inspect}" unless total.eql?(0)
raise "staged sums #{article.other_totals.inspect}" unless article.other_totals.eql?([0, 0, 0])
saved = Article.create!(score: 0)
Comment.create!(article_id: saved.id, score: 10)
Comment.create!(article_id: Article.create!(score: 0).id, score: 100)
saved.comments.build(score: 7)
total = saved.scored_total
raise "sum beside a built record #{total.inspect}" unless total.eql?(10)
Note.create!(subject: saved, score: 20)
loaded = Article.includes(:comments, :notes).find(saved.id)
Note.create!(subject: saved, score: 1)
Comment.create!(article_id: saved.id, score: 1)
total = loaded.scored_total
raise "sum of a loaded list #{total.inspect}" unless total.eql?(11)
raise "sums of loaded lists #{loaded.other_totals.inspect}" unless loaded.other_totals.eql?([11, 11, 21])
puts "symbol sum passed"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("symbol sum passed"), "{}", run.stdout);
}

/// A reader a concern defines over the association's is the one summed.
#[test]
fn a_symbol_sum_asks_the_reader_the_app_defines() {
    let run = app()
        .write(
            "db/schema.rb",
            &schema(
                r#"  create_table "stands", force: :cascade do |t|
    t.string "label"
  end
  create_table "books", force: :cascade do |t|
    t.integer "stand_id"
    t.integer "pages", default: 0, null: false
    t.boolean "hidden", default: false, null: false
  end
"#,
            ),
        )
        .write(
            "app/models/visible_books.rb",
            "module VisibleBooks
  def books
    super.where(hidden: false)
  end
end
",
        )
        .write(
            "app/models/stand.rb",
            r#"class Stand < ApplicationRecord
  has_many :books
  include VisibleBooks

  def pages
    books.sum(:pages)
  end
end
"#,
        )
        .write("app/models/book.rb", "class Book < ApplicationRecord
  belongs_to :stand
end
")
        .run_ruby(
            r#"
stand = Stand.create!(label: "s")
Book.create!(stand_id: stand.id, pages: 2)
Book.create!(stand_id: stand.id, pages: 30, hidden: true)
raise "pages #{stand.pages.inspect}, Rails 2" unless stand.pages.eql?(2)
puts "own reader passed"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("own reader passed"), "{}", run.stdout);
}

#[test]
fn a_bare_partial_climbs_to_the_grandparent_and_an_own_partial_stays() {
    let run = app()
        .write("db/schema.rb", &schema(""))
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  get \"/notes\", to: \"mod_notes#index\"\nend\n",
        )
        .write("app/controllers/mod_controller.rb", "class ModController < ApplicationController\nend\n")
        .write(
            "app/controllers/mod_notes_controller.rb",
            "class ModNotesController < ModController\n  def index\n  end\nend\n",
        )
        .write(
            "app/views/mod_notes/index.html.erb",
            "<%= render partial: \"subnav\", locals: { label: \"grandparent\" } %>\n<%= render partial: \"kept\", locals: { label: \"stay\" } %>\n",
        )
        .write(
            "app/views/application/_subnav.html.erb",
            "<%# locals: (label:) %>\n<p id=\"chain-subnav\"><%= label %></p>\n",
        )
        .write(
            "app/views/mod_notes/_kept.html.erb",
            "<%# locals: (label:) %>\n<p id=\"own-kept\"><%= label %></p>\n",
        )
        .write(
            "app/views/mod/_kept.html.erb",
            "<%# locals: (label:) %>\n<p id=\"parent-kept\"><%= label %></p>\n",
        )
        .run_ruby(
            r#"
status, _headers, body = Main.run_rack(
  "REQUEST_METHOD" => "GET", "PATH_INFO" => "/notes", "QUERY_STRING" => "",
  "HTTP_HOST" => "localhost", "rack.input" => StringIO.new("")
)
text = +""
body.each { |part| text << part }
raise "GET /notes answered #{status}: #{text}" unless status == 200
raise "bare subnav did not climb to application: #{text}" unless text.include?("<p id=\"chain-subnav\">grandparent</p>")
raise "own-dir kept partial was rewritten: #{text}" unless text.include?("<p id=\"own-kept\">stay</p>")
raise "parent kept partial rendered: #{text}" if text.include?("parent-kept")
puts "partial qualify passed"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("partial qualify passed"), "{}", run.stdout);
}

#[test]
fn capture_concats_in_order_without_evaluating_twice() {
    let run = app()
        .write("db/schema.rb", &schema(""))
        .write(
            "app/helpers/stories_helper.rb",
            r#"module StoriesHelper
  def line(left, right, include_right)
    seen = ""
    body = capture do
      concat(begin
        seen = seen + left.to_s
        left
      end)
      concat(begin
        seen = seen + right.to_s
        right
      end) if include_right
    end
    body.to_s + "|" + seen
  end

  def returned(value)
    capture { value }
  end
end
"#,
        )
        .run_ruby(
            r#"
both = StoriesHelper.line("A", "B", true)
raise "order or double evaluation: #{both.inspect}" unless both == "AB|AB"
skipped = StoriesHelper.line("A", "B", false)
raise "condition evaluated the skipped concat: #{skipped.inspect}" unless skipped == "A|A"
returned = StoriesHelper.returned("icon")
raise "capture dropped the block value: #{returned.inspect}" unless returned == "icon"
puts "capture passed"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("capture passed"), "{}", run.stdout);
}

#[test]
fn update_password_persists_while_valid_stays_true() {
    let run = app()
        .write(
            "db/schema.rb",
            &schema(
                "  create_table \"users\", force: :cascade do |t|\n    t.string \"password_digest\"\n  end\n",
            ),
        )
        .write(
            "app/models/user.rb",
            r#"class User < ApplicationRecord
  has_secure_password

  def replace_password(secret)
    update(password: secret)
  end
end
"#,
        )
        .run_ruby(
            r#"
user = User.create!(password: "old-secret", password_confirmation: "old-secret")
user = User.find(user.id)
raise "setup invalid" unless user.valid? && user.authenticate("old-secret")
ok = user.replace_password("new-secret")
raise "update returned #{ok.inspect} valid=#{user.valid?}" unless ok && user.valid?
saved = User.find(user.id)
raise "valid? went red after reload" unless saved.valid?
raise "password dropped while valid? stayed true" unless saved.authenticate("new-secret")
raise "old password still authenticates" if saved.authenticate("old-secret")
puts "password update passed"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("password update passed"), "{}", run.stdout);
}
