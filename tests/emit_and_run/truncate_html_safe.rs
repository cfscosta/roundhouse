//! #1854: `truncate` of an html-safe value writes it as markup when it isn't cut, and escaped when it is. The expected
//! page is Action View 8.1.4's own.

use super::emit_and_run;

const VIEW: &str = r#"whole:<%= truncate(@article.label, length: 20) %>
cut:<%= truncate(@article.label, length: 5) %>
edge:<%= truncate(@article.label, length: 8) %>|<%= truncate(@article.label, length: 7) %>
default:<%= truncate("<b>a</b>".html_safe) %>
raw:<%= truncate(raw("<b>a</b>"), length: 20) %>
short:<%= truncate("".html_safe, length: 20) %>|<%= truncate("é&<".html_safe, length: 3) %>
content:<%= content_tag(:p, truncate(@article.label, length: 20)) %><%= content_tag(:p, truncate(@article.label, length: 5)) %>
builder:<%= tag.p(truncate(@article.label, length: 20)) %><%= tag.p(truncate(@article.label, length: 5)) %>
link:<%= link_to truncate(@article.label, length: 20), "/x" %><%= link_to truncate(@article.label, length: 5), "/x" %>
joined:<%= truncate(@article.label, length: 20) + "<" %>
omission:<%= truncate(@article.label, length: 7, omission: "<i>") %>
plain:<%= truncate(@article.plain, length: 20) %>
mixed:<%= truncate(@article.mixed, length: 20) %>
"#;

const WANT: &str = r#"whole:<b>a</b>
cut:&lt;b...
edge:<b>a</b>|&lt;b&gt;a...
default:<b>a</b>
raw:<b>a</b>
short:|é&<
content:<p><b>a</b></p><p>&lt;b...</p>
builder:<p><b>a</b></p><p>&lt;b...</p>
link:<a href="/x"><b>a</b></a><a href="/x">&lt;b...</a>
joined:<b>a</b>&lt;
omission:&lt;b&gt;a&lt;i&gt;
plain:&lt;b&gt;a&lt;/b&gt;
mixed:t&lt;i&gt;
"#;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  def label\n    \"<b>a</b>\".html_safe\n  end\n\n  def plain\n    \"<b>a</b>\"\n  end\n\n  def mixed\n    title == \"t\" ? title + \"<i>\" : \"<b>\".html_safe\n  end\n",
        )
        .write("app/views/articles/show.html.erb", VIEW)
}

fn script() -> String {
    format!("want = {WANT:?}\ngot = Views::Articles.show(Article.new(title: \"t\", body: \"A body long enough.\"))\nraise got unless got == want\nputs \"truncate passed\"\n")
}

#[test]
fn an_uncut_html_safe_value_stays_markup() {
    app().run_ruby(&script()).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn an_uncut_html_safe_value_stays_markup_on_spinel() {
    app().run_spinel(&script()).assert_passes();
}

/// A text template writes the value as it is, cut or not.
#[test]
fn a_text_template_does_not_escape_a_cut_value() {
    app()
        .write("app/views/articles/_note.text.erb", "<%= truncate(\"<b>a</b>\".html_safe, length: 5) %>|<%= truncate(\"<b>a</b>\".html_safe, length: 20) %>")
        .run_ruby("got = Views::Articles.note_text(nil)\nraise got unless got == \"<b...|<b>a</b>\"\n")
        .assert_passes();
}
