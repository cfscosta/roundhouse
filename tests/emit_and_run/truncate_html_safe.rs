//! #1854, over `support/truncate_html_safe_app.rs`.

use super::truncate_html_safe_app::{app, script};

#[test]
fn an_uncut_html_safe_value_stays_markup() {
    app().run_ruby(&script()).assert_passes();
}

/// A text template writes the value as it is, cut or not.
#[test]
fn a_text_template_does_not_escape_a_cut_value() {
    app()
        .write("app/views/articles/_note.text.erb", "<%= truncate(\"<b>a</b>\".html_safe, length: 5) %>|<%= truncate(\"<b>a</b>\".html_safe, length: 20) %>")
        .run_ruby("got = Views::Articles.note_text(nil)\nraise got unless got == \"<b...|<b>a</b>\"\n")
        .assert_passes();
}

/// Rails' `tag_option` encodes a quote in an html-safe value too: left as it is, it would close the attribute.
#[test]
fn an_option_attribute_encodes_the_quotes_of_an_html_safe_value() {
    app()
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  def quoted\n    \"a\\\" b=\\\"<\".html_safe\n  end\n\n")
        .write(
            "app/views/articles/_pick.html.erb",
            "<%= form_with model: article do |form| %><%= form.select :title, Article.where(title: \"t\").map { |a| [\"x\", \"1\", { title: truncate(a.quoted, length: 20), \"data-raw\" => raw(a.quoted) }] } %><% end %>",
        )
        .write("app/views/articles/show.html.erb", "<%= render \"pick\", article: @article %>")
        .run_ruby(
            "article = Article.create!(title: \"t\", body: \"A body long enough.\")\ngot = Views::Articles.show(article)\nwant = 'title=\"a&quot; b=&quot;<\" data-raw=\"a&quot; b=&quot;<\"'\nraise got unless got.include?(want)\n",
        )
        .assert_passes();
}
