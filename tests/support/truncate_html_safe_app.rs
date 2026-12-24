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

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  def label\n    \"<b>a</b>\".html_safe\n  end\n\n  def plain\n    \"<b>a</b>\"\n  end\n\n  def mixed\n    title == \"t\" ? title + \"<i>\" : \"<b>\".html_safe\n  end\n",
        )
        .write("app/views/articles/show.html.erb", VIEW)
}

pub fn script() -> String {
    format!("want = {WANT:?}\ngot = Views::Articles.show(Article.new(title: \"t\", body: \"A body long enough.\"))\nraise got unless got == want\nputs \"truncate passed\"\n")
}
