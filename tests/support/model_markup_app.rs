//! HTML a model or a plain class marks safe, shown by a view. A method that answered text on one path and markup on
//! another was shown unescaped whole. The expected page is Action View 8.1.4's own, for the two titles in `script`.

use super::emit_and_run;

const MODEL: &str = r##"  def m_plus = "<b>x</b>".html_safe + title
  def m_shovel
    out = "<b>x</b>".html_safe
    out << title
    out
  end
  def m_buffer
    out = "".html_safe
    out << "<i>".html_safe
    out << title
    out << "</i>".html_safe
    out
  end
  def m_format = "<b>%s</b>".html_safe % title
  def m_interp = "<b>#{title}</b>".html_safe
  def m_interp_esc = "<b>#{ERB::Util.html_escape(title)}</b>".html_safe
  def m_plain = "<b>" + title
  def m_part = m_interp_esc + title
  def m_mixed
    return title if body.blank?
    "<b>admin</b>".html_safe
  end
  def m_ternary = body.blank? ? title : "<b>a</b>".html_safe
  def m_ternary_other = body.blank? ? "<b>a</b>".html_safe : title
  def m_early
    return "<b>e</b>".html_safe if body.blank?
    title
  end
  def m_number = body.blank? ? title.length : "<b>a</b>".html_safe
  def m_word = body.blank? ? "~" : "&nbsp;".html_safe
  def m_nil = body.blank? ? nil : "<b>a</b>".html_safe
  def m_or = title.presence || "<b>none</b>".html_safe
  def m_case
    case title.length
    when 0 then "<i>empty</i>".html_safe
    when 1..3 then title
    else "#{title}!"
    end
  end
  def m_with(prefix) = body.blank? ? prefix + title : "<b>a</b>".html_safe
  def label = title
  def m_label = "<b>".html_safe + label
  def m_mixed_length = m_mixed.length
  def m_calls_mixed = m_mixed
  def self.k_plus(t) = "<b>x</b>".html_safe + t
  def self.k_mixed(t) = t.length > 1 ? t : "<b>s</b>".html_safe
  def m_deep = m_part + "<br>"
  def m_deep_len = m_part.length.to_s + title
"##;

const PRESENTER: &str = r##"class ArticlePresenter
  def initialize(article)
    @article = article
  end

  def heading
    return @article.title if @article.body.blank?
    "<h1>h</h1>".html_safe
  end

  def joined = "<h1>".html_safe + @article.title + "</h1>".html_safe
  def self.for(article) = new(article)
end
"##;

const CONTROLLER: &str = r##"class MarkupsController < ApplicationController
  def show
    @article = Article.find(params[:id])
  end
end
"##;

const VIEW: &str = r##"[plus]<%= @article.m_plus %>
[shovel]<%= @article.m_shovel %>
[buffer]<%= @article.m_buffer %>
[format]<%= @article.m_format %>
[interp]<%= @article.m_interp %>
[interp_esc]<%= @article.m_interp_esc %>
[plain]<%= @article.m_plain %>
[part]<%= @article.m_part %>
[mixed]<%= @article.m_mixed %>
[ternary]<%= @article.m_ternary %>
[ternary_other]<%= @article.m_ternary_other %>
[early]<%= @article.m_early %>
[number]<%= @article.m_number %>
[word]<%= @article.m_word %>
[nil]<%= @article.m_nil %>
[or]<%= @article.m_or %>
[case]<%= @article.m_case %>
[with]<%= @article.m_with("<p>") %>
[label]<%= @article.label %>
[m_label]<%= @article.m_label %>
[calls_mixed]<%= @article.m_calls_mixed %>
[length]<%= @article.m_mixed_length %>
[k_plus]<%= Article.k_plus(@article.title) %>
[k_mixed]<%= Article.k_mixed(@article.title) %>
[k_mixed2]<%= Article.k_mixed("a") %>
[heading]<%= ArticlePresenter.new(@article).heading %>
[joined]<%= ArticlePresenter.new(@article).joined %>
[json]<%= raw(@article.m_mixed.to_json) %>
[raw]<%= raw(@article.m_mixed) %>
[tag]<%= content_tag(:p, @article.m_mixed) %>
[tag_markup]<%= content_tag(:p, @article.m_ternary_other) %>
[link]<%= link_to(@article.m_mixed, "/x") %>
[attr]<p title="<%= @article.m_mixed %>">y</p>
[interp_view]<%= "a #{@article.m_mixed}" %>
[cond]<%= @article.m_mixed if @article.title %>
[deep]<%= @article.m_deep %>
[deep_len]<%= @article.m_deep_len %>
"##;

const WANT: &str = r##"[plus]<b>x</b>&lt;u&gt;t&lt;/u&gt;
[shovel]<b>x</b>&lt;u&gt;t&lt;/u&gt;
[buffer]<i>&lt;u&gt;t&lt;/u&gt;</i>
[format]<b>&lt;u&gt;t&lt;/u&gt;</b>
[interp]<b><u>t</u></b>
[interp_esc]<b>&lt;u&gt;t&lt;/u&gt;</b>
[plain]&lt;b&gt;&lt;u&gt;t&lt;/u&gt;
[part]<b>&lt;u&gt;t&lt;/u&gt;</b>&lt;u&gt;t&lt;/u&gt;
[mixed]&lt;u&gt;t&lt;/u&gt;
[ternary]&lt;u&gt;t&lt;/u&gt;
[ternary_other]<b>a</b>
[early]<b>e</b>
[number]8
[word]~
[nil]
[or]&lt;u&gt;t&lt;/u&gt;
[case]&lt;u&gt;t&lt;/u&gt;!
[with]&lt;p&gt;&lt;u&gt;t&lt;/u&gt;
[label]&lt;u&gt;t&lt;/u&gt;
[m_label]<b>&lt;u&gt;t&lt;/u&gt;
[calls_mixed]&lt;u&gt;t&lt;/u&gt;
[length]8
[k_plus]<b>x</b>&lt;u&gt;t&lt;/u&gt;
[k_mixed]&lt;u&gt;t&lt;/u&gt;
[k_mixed2]<b>s</b>
[heading]&lt;u&gt;t&lt;/u&gt;
[joined]<h1>&lt;u&gt;t&lt;/u&gt;</h1>
[json]"\u003cu\u003et\u003c/u\u003e"
[raw]<u>t</u>
[tag]<p>&lt;u&gt;t&lt;/u&gt;</p>
[tag_markup]<p><b>a</b></p>
[link]<a href="/x">&lt;u&gt;t&lt;/u&gt;</a>
[attr]<p title="&lt;u&gt;t&lt;/u&gt;">y</p>
[interp_view]a &lt;u&gt;t&lt;/u&gt;
[cond]&lt;u&gt;t&lt;/u&gt;
[deep]<b>&lt;u&gt;t&lt;/u&gt;</b>&lt;u&gt;t&lt;/u&gt;&lt;br&gt;
[deep_len]47&lt;u&gt;t&lt;/u&gt;
[plus]<b>x</b>&lt;a
[shovel]<b>x</b>&lt;a
[buffer]<i>&lt;a</i>
[format]<b>&lt;a</b>
[interp]<b><a</b>
[interp_esc]<b>&lt;a</b>
[plain]&lt;b&gt;&lt;a
[part]<b>&lt;a</b>&lt;a
[mixed]&lt;a
[ternary]&lt;a
[ternary_other]<b>a</b>
[early]<b>e</b>
[number]2
[word]~
[nil]
[or]&lt;a
[case]&lt;a
[with]&lt;p&gt;&lt;a
[label]&lt;a
[m_label]<b>&lt;a
[calls_mixed]&lt;a
[length]2
[k_plus]<b>x</b>&lt;a
[k_mixed]&lt;a
[k_mixed2]<b>s</b>
[heading]&lt;a
[joined]<h1>&lt;a</h1>
[json]"\u003ca"
[raw]<a
[tag]<p>&lt;a</p>
[tag_markup]<p><b>a</b></p>
[link]<a href="/x">&lt;a</a>
[attr]<p title="&lt;a">y</p>
[interp_view]a &lt;a
[cond]&lt;a
[deep]<b>&lt;a</b>&lt;a&lt;br&gt;
[deep_len]17&lt;a
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord\n{MODEL}"))
        .write("app/models/article_presenter.rb", PRESENTER)
        .write("app/controllers/markups_controller.rb", CONTROLLER)
        .write("app/views/markups/show.html.erb", VIEW)
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  get \"/markups/:id\", to: \"markups#show\"\n")
}

pub fn script() -> String {
    format!(
        "page = [\"<u>t</u>\", \"<a\"].map {{ |title| Views::Markups.show(Article.new(title: title, body: \"\")) }}.join\nwant = {WANT:?}\n\
         page.lines.zip(want.lines).each {{ |got, line| raise \"want #{{line}}got  #{{got}}\" unless got == line }}\n\
         raise \"size\" unless page.lines.size == want.lines.size\nputs \"model markup passed\"\n"
    )
}
