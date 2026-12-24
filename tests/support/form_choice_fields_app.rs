//! A form builder's check boxes, radio buttons, selects, labels and submits in the shapes that lost or misnamed what they
//! send. The expected lines are Action View 8.1.4's own, but for where a select's `multiple` stands among its attributes.

use super::emit_and_run;

const CONTROLLER: &str = r##"class ChoiceFieldsController < ApplicationController
  def show
    @article = Article.find(params[:id])
  end
end
"##;

const VIEW: &str = r##"<%= form_with(model: @article, url: "/x") do |f| %>
[1]<%= f.check_box :comment_ids, { multiple: true }, 2, nil %>
[2]<%= f.check_box :comment_ids, { multiple: true, id: "z" }, 4 %>
[3]<%= f.check_box :title, { multiple: true, disabled: true, class: "k" }, "A b.c!", "no" %>
[4]<%= f.check_box :title, { name: "q" }, "2", "no" %>
[5]<%= f.radio_button :title, "A b.c!" %>
[6]<%= f.radio_button :title, "É b" %>
[7]<%= f.radio_button :title, @article.title, id: "mine" %>
[8]<%= f.radio_button :title, "x", name: "n" %>
[9]<%= f.label :title, value: "in_draft" %>
[10]<%= f.label :title, value: 3 %>
[11]<%= f.label :title, "T", value: @article.title %>
[12]<%= f.select :title, { "One" => 1, "Two" => 2 } %>
[13]<%= f.select :title, { "G" => [["A", 1], ["B", 2]], "H&" => ["x"] }, prompt: "P" %>
[14]<%= f.select :title, [["G", [1, 2]], ["H", [3]]] %>
[15]<%= f.select :comment_ids, [1, 2, 9], {}, multiple: true %>
[16]<%= f.number_field :title, in: 1...10, min: 4 %>
[17]<%= f.range_field :title, within: 0.5..1.5, step: 0.1 %>
[18]<%= f.submit data: { disable_with: false } %>
[19]<%= f.submit "Go", data: { "disable-with": "w", x: 1 } %>
[20]<%= f.submit "Go", data: { disable_with: "w" } %>
[21]<%= f.submit "Go", "data-disable-with": "w" %>
[22]<%= number_field_tag :n, 5, in: 1...4, class: "c" %>
<% end %>
<%= form_with(url: "/x") do |f| %>
[23]<%= f.check_box :ok, { class: "a" }, "yes", "no" %>
[24]<%= f.check_box :ids, { multiple: true }, 3, nil %>
[25]<%= f.radio_button :r, "a b", checked: true %>
[26]<%= f.label :st, value: "in_draft" %>
[27]<%= f.select :s, [1, 2], {}, multiple: true %>
[28]<%= f.select :s, { "G" => [1], "H" => [2] } %>
[29]<%= f.submit %>
<% end %>
"##;

const WANT: &str = r##"[1]<input type="checkbox" value="2" checked="checked" name="article[comment_ids][]" id="article_comment_ids_2" />
[2]<input name="article[comment_ids][]" type="hidden" value="0" /><input id="z" type="checkbox" value="4" name="article[comment_ids][]" />
[3]<input name="article[title][]" disabled="disabled" type="hidden" value="no" /><input disabled="disabled" class="k" type="checkbox" value="A b.c!" name="article[title][]" id="article_title_a_b_c" />
[4]<input name="q" type="hidden" value="no" /><input name="q" type="checkbox" value="2" checked="checked" id="article_title" />
[5]<input type="radio" value="A b.c!" name="article[title]" id="article_title_a_b_c" />
[6]<input type="radio" value="É b" name="article[title]" id="article_title_é_b" />
[7]<input id="mine" type="radio" value="2" checked="checked" name="article[title]" />
[8]<input name="n" type="radio" value="x" id="article_title_x" />
[9]<label for="article_title_in_draft">In draft</label>
[10]<label for="article_title_3">3</label>
[11]<label for="article_title_2">T</label>
[12]<select name="article[title]" id="article_title"><option value="1">One</option><option selected="selected" value="2">Two</option></select>
[13]<select name="article[title]" id="article_title"><optgroup label="G"><option value="1">A</option><option selected="selected" value="2">B</option></optgroup><optgroup label="H&amp;"><option value="x">x</option></optgroup></select>
[14]<select name="article[title]" id="article_title"><optgroup label="G"><option value="1">1</option><option selected="selected" value="2">2</option></optgroup><optgroup label="H"><option value="3">3</option></optgroup></select>
[15]<input name="article[comment_ids][]" type="hidden" value="" /><select name="article[comment_ids][]" id="article_comment_ids" multiple="multiple"><option selected="selected" value="1">1</option><option selected="selected" value="2">2</option><option value="9">9</option></select>
[16]<input min="1" max="9" type="number" value="2" name="article[title]" id="article_title" />
[17]<input step="0.1" min="0.5" max="1.5" type="range" value="2" name="article[title]" id="article_title" />
[18]<input type="submit" name="commit" value="Update Article" />
[19]<input type="submit" name="commit" value="Go" data-disable-with="w" data-x="1" data-disable-with="Go" />
[20]<input type="submit" name="commit" value="Go" data-disable-with="w" />
[21]<input type="submit" name="commit" value="Go" data-disable-with="w" />
[22]<input type="number" name="n" id="n" value="5" class="c" min="1" max="3" />
[23]<input name="ok" type="hidden" value="no" /><input class="a" type="checkbox" value="yes" name="ok" id="ok" />
[24]<input type="checkbox" value="3" name="ids[]" id="ids_3" />
[25]<input type="radio" value="a b" checked="checked" name="r" id="r_a_b" />
[26]<label for="st_in_draft">St</label>
[27]<input name="s[]" type="hidden" value="" /><select name="s[]" id="s" multiple="multiple"><option value="1">1</option><option value="2">2</option></select>
[28]<select name="s" id="s"><optgroup label="G"><option value="1">1</option></optgroup><optgroup label="H"><option value="2">2</option></optgroup></select>
[29]<input type="submit" name="commit" value="Save " data-disable-with="Save " />
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/controllers/choice_fields_controller.rb", CONTROLLER)
        .write("app/views/choice_fields/show.html.erb", VIEW)
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  get \"/choice_fields/:id\", to: \"choice_fields#show\"\n")
}

pub fn script() -> String {
    format!(
        "article = Article.new(title: \"2\", body: \"A body long enough.\")\narticle.save!\n\
         2.times {{ |i| Comment.new(article_id: article.id, commenter: \"c#{{i}}\", body: \"b\").save! }}\n\
         page = Views::ChoiceFields.show(Article.find(article.id))\nwant = {WANT:?}\n\
         got = page.lines.select {{ |line| line.start_with?(\"[\") }}\n\
         got.zip(want.lines).each {{ |line, other| raise \"want #{{other}}got  #{{line}}\" unless line == other }}\n\
         raise \"size\" unless got.size == want.lines.size\nputs \"form choices passed\"\n"
    )
}
