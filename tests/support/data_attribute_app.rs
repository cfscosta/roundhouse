//! What a tag's `data:` and `aria:` values are written as, and a tag helper's block that answers its content. The expected
//! page is Action View 8.1.4's own.

use super::emit_and_run;

const CONTROLLER: &str = r##"class DataAttributesController < ApplicationController
  def show
    @article = Article.find(params[:id])
  end
end
"##;

const VIEW: &str = r##"[0]<%= tag.div data: { c: [1, 2] } %>
[1]<%= tag.div data: { d: { e: 1 } } %>
[2]<%= tag.div data: { c: ["a", "<b>"] } %>
[3]<%= content_tag :div, "x", data: { c: [1, 2], d: { e: 1, f: [1] } } %>
[4]<%= link_to "x", "/", data: { c: [1, 2], d: { e: 1 } } %>
[5]<%= text_field_tag :q, nil, data: { c: [1, 2] } %>
[6]<%= button_tag "x", data: { c: [1] } %>
[7]<%= tag.div aria: { a: ["x", "y"], b: { c: true, d: false } } %>
[8]<%= tag.div data: { "c-d" => [1], x_y: 1.5, z: :sym, n: nil } %>
[9]<%= tag.div class: ["a", ["b", nil]], style: "x" %>
[10]<%= content_tag(:div, class: "o") { "in" } %>
[11]<%= content_tag(:div) { "<b>" } %>
[12]<%= content_tag(:ul, id: "u") { safe_join([content_tag(:li, "1"), content_tag(:li, "2")]) } %>
[13]<%= tag.section(id: "s") { "t" } %>
[14]<%= tag.section { tag.b("x") } %>
[15]<%= tag.section { @article.title } %>
[16]<%= link_to("/") { tag.b("x") } %>
[17]<%= link_to("/", class: "c") { @article.title } %>
[18]<%= content_tag(:div, content_tag(:b, "x"), class: "o") %>
[19]<%= button_tag(type: "button") { tag.b("x") } %>
[20]<%= label_tag(:a) { "lbl" } %>
[21]<%= link_to "x", "/", data: { c: [@article.title, nil, 1.5, true], d: { "t" => @article.title } } %>
[22]<%= link_to "x", "/", data: { c: @article.title, d: nil, e: false } %>
[23]<%= link_to "x", "/", aria: { a: [@article.title, nil], b: "" } %>
[24]<%= text_field_tag :q, nil, data: { c: { a: [1, { b: nil }] } }, aria: { describedby: ["a", "b"] } %>
[25]<%= text_area_tag :t, "x", data: { c: [] } %>
[26]<%= tag.div(**{ data: { c: [1, 2] } }) %>
[27]<%= content_tag(:p, class: "a") { x = @article.title; x + "!" } %>
[28]<%= content_tag(:p) { nil } %>
[29]<%= content_tag(:p) { @article.title.html_safe } %>
[30]<%= content_tag(:p) { @article.title == "z" ? "<z>" : tag.i("n") } %>
[31]<%= tag.p { [1, 2].map { |n| tag.i(n) }.join } %>
[32]<%= tag.p { safe_join([1, 2].map { |n| tag.i(n) }) } %>
[33]<%= tag.p { link_to(@article.title, "/") } %>
[34]<%= tag.div(class: "x") { tag.p { tag.b("x") } } %>
[35]<%= tag.div { "a" "b" } %>
[36]<%= tag.div { "#{@article.title}?" } %>
[37]<%= tag.div(data: { a: [1] }) { @article.title.upcase } %>
[38]<%= tag.div "data-items": [1, 2], "aria-x": ["a", "b"] %>
[39]<%= link_to "x", "/", "data-items": [1, 2] %>
[40]<%= tag.p { 5 } %>
[41]<%= content_tag(:p) { false } %>
[42]<%= tag.p { @article.title.length } %>
[43]<%= tag.p { "5" } %>
[44]<%= link_to("/", { class: "c" }) { "<i>" } %>
[45]<%= tag.p(data: { q: "\" onclick=\"x".html_safe }) { "q" } %>
[46]<%= @article.title == "q" ? "<z>" : link_to("a", "/") %>
[47]<%= @article.title.presence || tag.i("none") %>
[48]<%= @article.title && tag.i("n") %>
[49]<%= @article.title == "q" ? "<z>" : "<b>".html_safe %>
[50]<%= link_to("/") { nil } %>
[51]<%= tag.p { @article.title.present? && true } %>
[52]<%= tag.p { @article.title.presence || tag.i("x") } %>
[53]<%= tag.div data: { on: Date.new(2020, 1, 2), at: Time.utc(2020, 1, 2, 3, 4, 5), span: 1..3, text: ("a\\b".."z<"), n: 1.5, y: true } %>
[54]<%= tag.div "data-on": Date.new(2020, 1, 2) %>
[55]<%= tag.div data: { "foo bar" => @article.title, "a<b" => "x" } %>
[56]<%= tag.div data: { "caf\u00e9" => "ok" } %>
[57]<%= @article.body.presence || (@article.body.presence || tag.i("none")) %>
[58]<%= @article.title && (@article.body.presence || tag.i("none")) %>
[59]<%= @article.title != "q" ? (@article.title.presence || tag.b("none")) : "x" %>
[60]<%= @article.title != "q" ? (@article.body.presence || tag.b("none")) : "x" %>
[61]<%= tag.p { (@article.title = "z").size } %>
[62]<%= tag.p { @article.title } %>
[63]<%= tag.p { (@article.title = "y").present? && true } %>
[64]<%= tag.p { @article.title } %>
<%= form_with(url: "/x") do |f| %>
[65]<%= f.button(type: "button") { "<x>" } %>
[66]<%= f.label(:title, class: "k") { "<L>" } %>
[67]<%= f.text_field :q, data: { a: [1], b: { c: 1 } } %>
[68]<%= f.text_field :q, data: { optional: nil, off: false }, aria: { label: nil } %>
<% end %>
"##;

const WANT: &str = r##"[0]<div data-c="[1,2]"></div>
[1]<div data-d="{&quot;e&quot;:1}"></div>
[2]<div data-c="[&quot;a&quot;,&quot;\u003cb\u003e&quot;]"></div>
[3]<div data-c="[1,2]" data-d="{&quot;e&quot;:1,&quot;f&quot;:[1]}">x</div>
[4]<a data-c="[1,2]" data-d="{&quot;e&quot;:1}" href="/">x</a>
[5]<input type="text" name="q" id="q" data-c="[1,2]" />
[6]<button name="button" type="submit" data-c="[1]">x</button>
[7]<div aria-a="x y" aria-b="c"></div>
[8]<div data-c-d="[1]" data-x-y="1.5" data-z="sym"></div>
[9]<div class="a b" style="x"></div>
[10]<div class="o">in</div>
[11]<div>&lt;b&gt;</div>
[12]<ul id="u"><li>1</li><li>2</li></ul>
[13]<section id="s">t</section>
[14]<section><b>x</b></section>
[15]<section>&lt;i&gt;abc&lt;/i&gt;</section>
[16]<a href="/"><b>x</b></a>
[17]<a class="c" href="/">&lt;i&gt;abc&lt;/i&gt;</a>
[18]<div class="o"><b>x</b></div>
[19]<button name="button" type="button"><b>x</b></button>
[20]<label for="a">lbl</label>
[21]<a data-c="[&quot;\u003ci\u003eabc\u003c/i\u003e&quot;,null,1.5,true]" data-d="{&quot;t&quot;:&quot;\u003ci\u003eabc\u003c/i\u003e&quot;}" href="/">x</a>
[22]<a data-c="&lt;i&gt;abc&lt;/i&gt;" data-e="false" href="/">x</a>
[23]<a aria-a="&lt;i&gt;abc&lt;/i&gt;" aria-b="" href="/">x</a>
[24]<input type="text" name="q" id="q" data-c="{&quot;a&quot;:[1,{&quot;b&quot;:null}]}" aria-describedby="a b" />
[25]<textarea name="t" id="t" data-c="[]">
x</textarea>
[26]<div data-c="[1,2]"></div>
[27]<p class="a">&lt;i&gt;abc&lt;/i&gt;!</p>
[28]<p></p>
[29]<p><i>abc</i></p>
[30]<p><i>n</i></p>
[31]<p>&lt;i&gt;1&lt;/i&gt;&lt;i&gt;2&lt;/i&gt;</p>
[32]<p><i>1</i><i>2</i></p>
[33]<p><a href="/">&lt;i&gt;abc&lt;/i&gt;</a></p>
[34]<div class="x"><p><b>x</b></p></div>
[35]<div>ab</div>
[36]<div>&lt;i&gt;abc&lt;/i&gt;?</div>
[37]<div data-a="[1]">&lt;I&gt;ABC&lt;/I&gt;</div>
[38]<div data-items="1 2" aria-x="a b"></div>
[39]<a data-items="1 2" href="/">x</a>
[40]<p></p>
[41]<p></p>
[42]<p></p>
[43]<p>5</p>
[44]<a class="c" href="/">&lt;i&gt;</a>
[45]<p data-q="&quot; onclick=&quot;x">q</p>
[46]<a href="/">a</a>
[47]&lt;i&gt;abc&lt;/i&gt;
[48]<i>n</i>
[49]<b>
[50]<a href="/"></a>
[51]<p></p>
[52]<p>&lt;i&gt;abc&lt;/i&gt;</p>
[53]<div data-on="&quot;2020-01-02&quot;" data-at="&quot;2020-01-02T03:04:05.000Z&quot;" data-span="&quot;1..3&quot;" data-text="&quot;a\\b..z\u003c&quot;" data-n="1.5" data-y="true"></div>
[54]<div data-on="2020-01-02"></div>
[55]<div data-foo_bar="&lt;i&gt;abc&lt;/i&gt;" data-a_b="x"></div>
[56]<div data-café="ok"></div>
[57]<i>none</i>
[58]<i>none</i>
[59]&lt;i&gt;abc&lt;/i&gt;
[60]<b>none</b>
[61]<p></p>
[62]<p>z</p>
[63]<p></p>
[64]<p>y</p>
[65]<button name="button" type="button">&lt;x&gt;</button>
[66]<label class="k" for="title">&lt;L&gt;</label>
[67]<input data-a="[1]" data-b="{&quot;c&quot;:1}" type="text" name="q" id="q" />
[68]<input data-off="false" type="text" name="q" id="q" />
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/controllers/data_attributes_controller.rb", CONTROLLER)
        .write("app/views/data_attributes/show.html.erb", VIEW)
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  get \"/data_attributes/:id\", to: \"data_attributes#show\"\n")
}

pub fn script() -> String {
    format!(
        "page = Views::DataAttributes.show(Article.new(title: \"<i>abc</i>\", body: \"\"))\nwant = {WANT:?}\n\
         page = page[0...page.index(\"<form\")] + page[page.index(\"[65]\")...page.index(\"</form>\")]\n\
         page.lines.zip(want.lines).each {{ |got, line| raise \"want #{{line}}got  #{{got}}\" unless got == line }}\n\
         raise \"size\" unless page.lines.size == want.lines.size\nputs \"data attributes passed\"\n"
    )
}
