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
  def m_local
    value = title
    value = "<b>x</b>".html_safe if body.present?
    value
  end
  def m_bang! = body.blank? ? title : "<b>a</b>".html_safe
  def safe_join(parts) = parts.first
  def m_own_join
    "".html_safe
    safe_join([title])
  end
  def m_block = self.then { body.present? ? "<b>x</b>".html_safe : title }
  def m_next
    self.then do
      next title if body.blank?
      "<b>x</b>".html_safe
    end
  end
  def m_reduce = [title].reduce("".html_safe) { |acc, x| x }
  def m_joined = [title, "z"].inject("".html_safe) { |acc, x| acc + x }
  def m_choose(flag, value)
    "".html_safe
    flag ? value : title
  end
  def m_chosen = m_choose(body.present?, "<b>x</b>".html_safe)
  def m_reassigned = [title].reduce("".html_safe) { |acc, x| acc = x; acc }
  def m_broken = [title].each_with_object("".html_safe) { |x, memo| break x }
  def m_shadowed
    part = "<b>x</b>".html_safe
    title.then { |part| part }
  end
  def m_fetched = { "name" => title }.fetch("name") { "<b>none</b>".html_safe }
  def m_in_block
    out = "<b>x</b>".html_safe
    [1].each { out = title }
    out
  end
  def m_bang_edit
    out = "<b>x</b>".html_safe
    out.sub!("x", title)
    out
  end
  def m_plus_equals
    out = "<b>x</b>".html_safe
    out += title
    out
  end
  def m_empty_text
    "".html_safe
    out = +""
    out << title
    out
  end
  def m_swapped
    a = "<b>a</b>".html_safe
    b = title
    2.times { a, b = b, a }
    a, b = b, a
    a
  end
  def m_write_into(o, t) = o.insert(0, t)
  def m_replaced
    out = "<b>x</b>".html_safe
    out.insert(0, title)
    out
  end
  def m_sent
    out = "<b>x</b>".html_safe
    out.insert(1, title)
    out
  end
  def m_inserted
    out = "<b>x</b>".html_safe
    out.insert(0, title)
    out
  end
  def m_prepended
    out = "<b>x</b>".html_safe
    out.prepend(title)
    out
  end
  def m_handed
    out = "<b>x</b>".html_safe
    m_write_into(out, title)
    out
  end
  def m_listed
    out = "<b>x</b>".html_safe
    list = [out]
    list.each { |o| o.insert(0, title) }
    out
  end
  def m_tapped
    out = "<b>x</b>".html_safe
    out.tap { |o| o.insert(0, title) }
    out
  end
  def m_two
    out = "<b>x</b>".html_safe
    out.concat(title)
    out.concat("z")
    out
  end
  def m_aliased
    out = "<b>x</b>".html_safe
    other = out
    other.insert(0, title)
    out
  end
  def m_held
    out = "<b>x</b>".html_safe
    @held = out
    @held.insert(0, title)
    out
  end
  def m_chained
    out = "<b>x</b>".html_safe
    out.concat("y").insert(0, title)
    out
  end
  def m_branch_alias
    out = "<b>x</b>".html_safe
    (title ? out : nil).insert(0, title)
    out
  end
  def m_either
    out = "<b>x</b>".html_safe
    (out || title).insert(0, title)
    out
  end
  def m_two_steps
    out = "<b>x</b>".html_safe
    a = out
    b = a
    b.insert(0, title)
    out
  end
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

class BasePresenter
  attr_reader :article

  def initialize(article)
    @article = article
  end

  def image_tag = article.title
  def badge = article.title
  def tag = article
end

class FancyPresenter < BasePresenter
  def helper_name
    "".html_safe
    image_tag
  end

  def badge
    return super if article.body.blank?
    "<b>f</b>".html_safe
  end

  def tag_title
    "".html_safe
    tag.title
  end

  def strong = "<b>s</b>".html_safe
  def swapped = article.body.blank? ? "<b>base</b>".html_safe : article.title
end

class PlainPresenter < FancyPresenter
  def swapped = "<plain>"
  def strong = article.title
end

class HelpfulPresenter
  include ActionView::Helpers::TagHelper

  def initialize(article)
    @article = article
  end

  def wrapped = "<i>".html_safe + content_tag(:b, @article.title) + @article.title

  def self.any(article, name)
    case name
    when "reader" then ReaderPresenter.new(article)
    when "loud" then LoudPresenter.new(article)
    else FancyPresenter.new(article)
    end
  end

  def self.pick(article, plain) = plain ? PlainPresenter.new(article) : FancyPresenter.new(article)
end

class ReaderPresenter < FancyPresenter
  attr_reader :strong

  def initialize(article)
    super
    @strong = article.title
  end
end

module Loudly
  def strong = article.title
end

class LoudPresenter < FancyPresenter
  include Loudly
end

class SidedPresenter
  def self.part = "<b>class</b>".html_safe

  def initialize(article)
    @article = article
  end

  def part = @article.title
  def badge = part
  def twice = "<b>1</b>".html_safe
  def twice = @article.title
end

class PartPresenter
  def initialize(article)
    @article = article
  end

  def part = "<b>x</b>".html_safe
  def badge = part
  def written = "<b>w</b>".html_safe
end

class TitlePartPresenter < PartPresenter
  def part = @article.title
  def written = "old"
  def written = @article.title
end

class SuffixPresenter < PartPresenter
  def written(suffix) = super() + suffix
end

class NumberPresenter < BasePresenter
  include ActionView::Helpers::NumberHelper

  def shown
    "".html_safe
    tag.title
  end
end

class IconPresenter
  include ActionView::Helpers::TagHelper

  def initialize(article)
    @article = article
  end

  def icon = @article.title.empty? ? "<b>".html_safe : content_tag(:i, "x")
end

class PlainBadgePresenter
  def initialize(article)
    @article = article
  end

  def badge = @article.title.empty? ? "<b>b</b>".html_safe : @article.title
end

class AccessorPresenter < PlainBadgePresenter
  attr_accessor :rh_markup_badge

  def initialize(article)
    super
    @rh_markup_badge = "<other>"
  end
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
[local]<%= @article.m_local %>
[local_json]<%= raw(@article.m_local.to_json) %>
[bang]<%= @article.m_bang! %>
[helper_name]<%= FancyPresenter.new(@article).helper_name %>
[super]<%= FancyPresenter.new(@article).badge %>
[tag_title]<%= FancyPresenter.new(@article).tag_title %>
[swapped]<%= PlainPresenter.new(@article).swapped %>
[picked]<%= HelpfulPresenter.pick(@article, true).swapped %>
[wrapped]<%= HelpfulPresenter.new(@article).wrapped %>
[strong]<%= FancyPresenter.new(@article).strong %>
[strong_plain]<%= PlainPresenter.new(@article).strong %>
[strong_picked]<%= HelpfulPresenter.pick(@article, true).strong %>
[strong_picked_fancy]<%= HelpfulPresenter.pick(@article, false).strong %>
[swapped_fancy]<%= HelpfulPresenter.pick(@article, false).swapped %>
[any_reader]<%= HelpfulPresenter.any(@article, "reader").strong %>
[any_loud]<%= HelpfulPresenter.any(@article, "loud").strong %>
[any_fancy]<%= HelpfulPresenter.any(@article, "").strong %>
[loud]<%= LoudPresenter.new(@article).strong %>
[sided]<%= SidedPresenter.new(@article).badge %>
[sided_class]<%= SidedPresenter.part %>
[twice]<%= SidedPresenter.new(@article).twice %>
[part]<%= TitlePartPresenter.new(@article).badge %>
[written]<%= TitlePartPresenter.new(@article).written %>
[number]<%= NumberPresenter.new(@article).shown %>
[icon]<%= IconPresenter.new(@article).icon %>
[own_join]<%= @article.m_own_join.length %>
[block]<%= @article.m_block %>
[block_json]<%= raw(@article.m_block.to_json) %>
[next]<%= @article.m_next %>
[next_length]<%= @article.m_next.length %>
[reduce]<%= @article.m_reduce %>
[reduce_length]<%= @article.m_reduce.length %>
[joined_list]<%= @article.m_joined %>
[accessor]<%= AccessorPresenter.new(@article).badge %>
[chosen]<%= @article.m_chosen %>
[reassigned]<%= @article.m_reassigned %>
[broken]<%= @article.m_broken %>
[shadowed]<%= @article.m_shadowed %>
[fetched]<%= @article.m_fetched %>
[in_block]<%= @article.m_in_block %>
[bang_edit]<%= @article.m_bang_edit %>
[plus_equals]<%= @article.m_plus_equals %>
[empty_text]<%= @article.m_empty_text %>
[swapped]<%= @article.m_swapped %>
[reassigned_length]<%= @article.m_reassigned.length %>
[two]<%= @article.m_two %>
"##;

/// Ways to put text into a marked local. Rails escapes what goes in and shows the rest; here the whole is escaped.
const LEAKS: &str = r##"[replaced]<%= @article.m_replaced %>
[sent]<%= @article.m_sent %>
[inserted]<%= @article.m_inserted %>
[prepended]<%= @article.m_prepended %>
[handed]<%= @article.m_handed %>
[listed]<%= @article.m_listed %>
[tapped]<%= @article.m_tapped %>
[aliased]<%= @article.m_aliased %>
[held]<%= @article.m_held %>
[chained]<%= @article.m_chained %>
[branch_alias]<%= @article.m_branch_alias %>
[either]<%= @article.m_either %>
[two_steps]<%= @article.m_two_steps %>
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
[local]&lt;u&gt;t&lt;/u&gt;
[local_json]"\u003cu\u003et\u003c/u\u003e"
[bang]&lt;u&gt;t&lt;/u&gt;
[helper_name]&lt;u&gt;t&lt;/u&gt;
[super]&lt;u&gt;t&lt;/u&gt;
[tag_title]&lt;u&gt;t&lt;/u&gt;
[swapped]&lt;plain&gt;
[picked]&lt;plain&gt;
[wrapped]<i><b>&lt;u&gt;t&lt;/u&gt;</b>&lt;u&gt;t&lt;/u&gt;
[strong]<b>s</b>
[strong_plain]&lt;u&gt;t&lt;/u&gt;
[strong_picked]&lt;u&gt;t&lt;/u&gt;
[strong_picked_fancy]<b>s</b>
[swapped_fancy]<b>base</b>
[any_reader]&lt;u&gt;t&lt;/u&gt;
[any_loud]&lt;u&gt;t&lt;/u&gt;
[any_fancy]<b>s</b>
[loud]&lt;u&gt;t&lt;/u&gt;
[sided]&lt;u&gt;t&lt;/u&gt;
[sided_class]<b>class</b>
[twice]&lt;u&gt;t&lt;/u&gt;
[part]&lt;u&gt;t&lt;/u&gt;
[written]&lt;u&gt;t&lt;/u&gt;
[number]&lt;u&gt;t&lt;/u&gt;
[icon]<i>x</i>
[own_join]8
[block]&lt;u&gt;t&lt;/u&gt;
[block_json]"\u003cu\u003et\u003c/u\u003e"
[next]&lt;u&gt;t&lt;/u&gt;
[next_length]8
[reduce]&lt;u&gt;t&lt;/u&gt;
[reduce_length]8
[joined_list]&lt;u&gt;t&lt;/u&gt;z
[accessor]&lt;u&gt;t&lt;/u&gt;
[chosen]&lt;u&gt;t&lt;/u&gt;
[reassigned]&lt;u&gt;t&lt;/u&gt;
[broken]&lt;u&gt;t&lt;/u&gt;
[shadowed]&lt;u&gt;t&lt;/u&gt;
[fetched]&lt;u&gt;t&lt;/u&gt;
[in_block]&lt;u&gt;t&lt;/u&gt;
[bang_edit]&lt;b&gt;&lt;u&gt;t&lt;/u&gt;&lt;/b&gt;
[plus_equals]<b>x</b>&lt;u&gt;t&lt;/u&gt;
[empty_text]&lt;u&gt;t&lt;/u&gt;
[swapped]&lt;u&gt;t&lt;/u&gt;
[reassigned_length]8
[two]<b>x</b>&lt;u&gt;t&lt;/u&gt;z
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
[local]&lt;a
[local_json]"\u003ca"
[bang]&lt;a
[helper_name]&lt;a
[super]&lt;a
[tag_title]&lt;a
[swapped]&lt;plain&gt;
[picked]&lt;plain&gt;
[wrapped]<i><b>&lt;a</b>&lt;a
[strong]<b>s</b>
[strong_plain]&lt;a
[strong_picked]&lt;a
[strong_picked_fancy]<b>s</b>
[swapped_fancy]<b>base</b>
[any_reader]&lt;a
[any_loud]&lt;a
[any_fancy]<b>s</b>
[loud]&lt;a
[sided]&lt;a
[sided_class]<b>class</b>
[twice]&lt;a
[part]&lt;a
[written]&lt;a
[number]&lt;a
[icon]<i>x</i>
[own_join]2
[block]&lt;a
[block_json]"\u003ca"
[next]&lt;a
[next_length]2
[reduce]&lt;a
[reduce_length]2
[joined_list]&lt;az
[accessor]&lt;a
[chosen]&lt;a
[reassigned]&lt;a
[broken]&lt;a
[shadowed]&lt;a
[fetched]&lt;a
[in_block]&lt;a
[bang_edit]&lt;b&gt;&lt;a&lt;/b&gt;
[plus_equals]<b>x</b>&lt;a
[empty_text]&lt;a
[swapped]&lt;a
[reassigned_length]2
[two]<b>x</b>&lt;az
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord\n{MODEL}"))
        .write("app/models/article_presenter.rb", PRESENTER)
        .write("app/controllers/markups_controller.rb", CONTROLLER)
        .write("app/views/markups/show.html.erb", VIEW)
        .write("app/views/markups/leaks.html.erb", LEAKS)
        .write("app/views/markups/note.text.erb", "<%= @article.m_mixed %>\n")
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  get \"/markups/:id\", to: \"markups#show\"\n")
}

pub fn script() -> String {
    format!(
        "page = [\"<u>t</u>\", \"<a\"].map {{ |title| Views::Markups.show(Article.new(title: title, body: \"\")) }}.join\nwant = {WANT:?}\n\
         page.lines.zip(want.lines).each {{ |got, line| raise \"want #{{line}}got  #{{got}}\" unless got == line }}\n\
         raise \"size\" unless page.lines.size == want.lines.size\n\
         [\"\", \"z\"].each {{ |body| leaks = Views::Markups.leaks(Article.new(title: \"<u>t</u>\", body: body)); raise leaks if leaks.include?(\"<u>\") }}\n\
         shown = Views::Markups.show(Article.new(title: \"<u>t</u>\", body: \"z\")).lines.select {{ |line| line.include?(\"<u>\") }}\n\
         raise shown.inspect unless shown == [\"[interp]<b><u>t</u></b>\\n\"]\n\
         note = Views::Markups.note_text(Article.new(title: \"<a\", body: \"\"))\nraise note unless note == \"<a\\n\"\nputs \"model markup passed\"\n"
    )
}
