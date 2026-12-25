//! A `fields_for` builder handed to a partial, against what Rails 8.1.4 renders of the same templates
//! (`fields_for_partial/oracle.rb`).

use super::emit_and_run::{Overlay, real_blog};

pub fn app() -> Overlay {
    real_blog()
        .edit("db/schema.rb", "    t.string \"commenter\"\n", "    t.string \"commenter\"\n    t.time \"starts_at\"\n    t.date \"due_on\"\n")
        .edit("app/models/article.rb", "  has_many :comments, dependent: :destroy\n", "  has_many :comments, dependent: :destroy\n  accepts_nested_attributes_for :comments\n")
        .write("app/views/articles/_form.html.erb", include_str!("fields_for_partial/_form.html.erb"))
        .write("app/views/articles/_comment_fields.html.erb", include_str!("fields_for_partial/_comment_fields.html.erb"))
        .write("app/views/articles/_comment_more.html.erb", include_str!("fields_for_partial/_comment_more.html.erb"))
        .write("app/views/articles/_comment_order.html.erb", include_str!("fields_for_partial/_comment_order.html.erb"))
}

pub fn script() -> String {
    format!(
        r##"EXPECTED = {:?}
a = Article.create!(title: "T", body: "A body long enough for validation.")
Comment.create!(article_id: a.id, commenter: "ann", body: "C <1>", starts_at: "2000-01-01 09:15:00", due_on: "2020-02-03")
Comment.create!(article_id: a.id, commenter: "bo", body: "D", starts_at: "2000-01-01 21:05:00")
io = +""
Views::Articles.form_into(io, Article.find(a.id), nil, nil)
got = io.split("</form>").first(3).map {{ |form| form[form.index("<label")..-1] }}.join("=====\n")
# The options' own lines are written without a break here, in every select.
got = got.gsub("</option><option", "</option>\n<option")
# `multiple` stands last in a select here, and first in Rails'.
got = got.gsub(/<select ([^>]*) multiple="multiple">/, "<select multiple=\"multiple\" \\1>")
apart = got.lines.zip(EXPECTED.lines).each_with_index.reject {{ |(line, want), _| line == want }}
raise apart.first(12).map {{ |(line, want), i| "line #{{i + 1}}:\n#{{line}}want:\n#{{want}}" }}.join unless apart.empty?
raise "length #{{got.length}}, want #{{EXPECTED.length}}" unless got == EXPECTED
puts "fields_for partial passed"
"##,
        include_str!("fields_for_partial/rails.html")
            // Rails' date helpers keep a tag's characters in an id, escaped; every id here is of an id's own characters.
            .replace("N&quot;&gt;&lt;b&gt;c_starts_at", "N___b__c_starts_at")
            .replace('#', "\u{1}")
    )
    .replace('\u{1}', "\\#")
}
