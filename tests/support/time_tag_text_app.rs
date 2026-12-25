//! #1692: Rails' text for a `time_tag` is `args.first || I18n.l(t, format: …)`. `MISSING_TEXT_PAGE` is what Rails 8.1.4 renders.

use super::emit_and_run;

pub const MISSING_TEXT: &str = r#"nil:<%= time_tag @article.created_at, Article.subtitle_for("none") %>
given:<%= time_tag @article.created_at, Article.subtitle_for("x") %>
empty:<%= time_tag @article.created_at, "" %>
false:<%= time_tag @article.created_at, Article.flag_for("none") %>
short:<%= time_tag @article.created_at, Article.subtitle_for("none"), format: :short %>
default:<%= time_tag @article.created_at, Article.subtitle_for("none"), format: :default %>
strftime:<%= time_tag @article.created_at, Article.subtitle_for("none"), class: "x", format: "%Y" %>
marked:<%= time_tag @article.created_at, Article.marked_for("x") %><%= time_tag @article.created_at, Article.marked_for("none") %>
once:<%= time_tag Article.tick, Article.subtitle_for("none") %><%= time_tag Article.tick, Article.subtitle_for("none") %>
nested:<%= content_tag(:p, time_tag(Article.tick, Article.subtitle_for("none"))) %>
helper:<%= stamp(@article.created_at, nil) %><%= stamp(@article.created_at, "<") %>
date:<%= time_tag @article.created_at.to_date, Article.subtitle_for("none") %>
l:<%= l(@article.created_at, format: :long) %>
last_format:<%= time_tag @article.created_at, Article.subtitle_for("none"), format: :short, format: nil %>
nil_format:<%= time_tag @article.created_at, Article.subtitle_for("none"), format: nil %>
stepping:<%= time_tag @article.next_at, Article.subtitle_for("none") %>
"#;

pub const MISSING_TEXT_PAGE: &str = r#"nil:<time datetime="2026-11-01T09:30:15Z">November 01, 2026 09:30</time>
given:<time datetime="2026-11-01T09:30:15Z">Posted</time>
empty:<time datetime="2026-11-01T09:30:15Z"></time>
false:<time datetime="2026-11-01T09:30:15Z">November 01, 2026 09:30</time>
short:<time datetime="2026-11-01T09:30:15Z">01 Nov 09:30</time>
default:<time datetime="2026-11-01T09:30:15Z">Sun, 01 Nov 2026 09:30:15 +0000</time>
strftime:<time datetime="2026-11-01T09:30:15Z" class="x">2026</time>
marked:<time datetime="2026-11-01T09:30:15Z"><b>P</b></time><time datetime="2026-11-01T09:30:15Z">November 01, 2026 09:30</time>
once:<time datetime="2026-11-01T00:00:00Z">November 01, 2026 00:00</time><time datetime="2026-11-02T00:00:00Z">November 02, 2026 00:00</time>
nested:<p><time datetime="2026-11-03T00:00:00Z">November 03, 2026 00:00</time></p>
helper:<time datetime="2026-11-01T09:30:15Z">November 01, 2026 09:30</time><time datetime="2026-11-01T09:30:15Z">&lt;</time>
date:<time datetime="2026-11-01">November 01, 2026</time>
l:November 01, 2026 09:30
last_format:<time datetime="2026-11-01T09:30:15Z">November 01, 2026 09:30</time>
nil_format:<time datetime="2026-11-01T09:30:15Z">November 01, 2026 09:30</time>
stepping:<time datetime="2026-12-01T00:00:00Z">December 01, 2026 00:00</time>
"#;

pub const MISSING_TEXT_MODEL: &str = r#"class Article < ApplicationRecord
  def self.subtitle_for(title)
    title == "none" ? nil : "Posted"
  end

  def self.marked_for(title)
    title == "none" ? nil : "<b>P</b>".html_safe
  end

  def self.flag_for(title)
    title == "none" ? false : "Posted"
  end

  def next_at
    @steps = (@steps || 0) + 1
    Time.utc(2026, 12, @steps)
  end

  def self.tick
    @ticks = (@ticks || 0) + 1
    Time.utc(2026, 11, @ticks)
  end
"#;

pub fn missing_text_app(view: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", MISSING_TEXT_MODEL)
        .write("app/helpers/articles_helper.rb", "module ArticlesHelper\n  def stamp(time, text) = time_tag(time, text)\nend\n")
        .write("app/views/articles/show.html.erb", view)
}

pub fn missing_text_script(want: &str) -> String {
    format!("article = Article.new(title: \"t\", body: \"A body long enough.\")\narticle.created_at = Time.utc(2026, 11, 1, 9, 30, 15)\nwant = {want:?}\ngot = Views::Articles.show(article)\nraise got unless got == want\nputs \"time_tag passed\"\n")
}
