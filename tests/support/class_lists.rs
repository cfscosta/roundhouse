//! #1792: a `class:` Array that isn't all literals. `RENDERS` is what Rails 8.1.4 renders for each line of `VIEW`.

use super::emit_and_run::Overlay;

pub const VIEW: &str = concat!(
    "C0:<%= content_tag :div, class: @cs do %>b<% end %>\n",
    "<% cs = [\"btn\", \"primary\"] %>C1:<%= content_tag :div, \"b\", class: cs %>\n",
    "<% x = \"a\" %>C2:<%= content_tag :div, class: [\"btn\", x] do %>b<% end %>\n",
    "C3:<%= content_tag :div, \"b\", class: [\"btn\", @empty] %>\n",
    "C4:<%= content_tag :div, \"b\", class: [\"btn\", @blank.title] %>\n",
    "C5:<%= content_tag :div, \"b\", class: [\"btn\", @two] %>\n",
    "C6:<%= content_tag :div, \"b\", class: [\"btn\", @btn] %>\n",
    "C7:<%= content_tag :div, \"b\", class: [@empty, @x, { active: @on, off: @off }] %>\n",
    "C8:<%= content_tag :div, \"b\", class: [\"btn\", (\"yes\" if @off), @cs] %>\n",
    "C9:<%= content_tag :div, \"b\", class: @blanks %>\n",
    "CA:<%= link_to \"l\", \"/x\", class: [\"btn\", @x] %>\n",
    "CB:<%= link_to \"l\", \"/x\", class: @cs %>\n",
    "<%= form_with(model: @article, url: \"/x\", class: [\"f\", @x]) do |f| %><%= f.text_field :title, class: [\"i\", @x] %><% end %>\n",
    "CC:<%= content_tag :div, \"b\", class: [\"btn\", @n] %>\n",
    "CD:<%= tag.div \"b\", class: [\"btn\", @x] %>\n",
    "CE:<%= content_tag :div, \"b\", class: (@on ? [\"btn\", @x] : [\"off\"]) %>\n",
    "CF:<%= content_tag :div, \"b\", class: (@off ? [\"btn\", @x] : [\"off\"]) %>\n",
);

pub const RENDERS: &[&str] = &[
    "C0:<div class=\"btn primary\">b</div>",
    "C1:<div class=\"btn primary\">b</div>",
    "C2:<div class=\"btn a\">b</div>",
    "C3:<div class=\"btn\">b</div>",
    "C4:<div class=\"btn\">b</div>",
    "C5:<div class=\"btn a b\">b</div>",
    "C6:<div class=\"btn btn\">b</div>",
    "C7:<div class=\"a active\">b</div>",
    "C8:<div class=\"btn btn primary\">b</div>",
    "C9:<div class=\"btn a b\">b</div>",
    "CA:<a class=\"btn a\" href=\"/x\">l</a>",
    "CB:<a class=\"btn primary\" href=\"/x\">l</a>",
    "<form class=\"f a\" action=\"/x\"",
    "<input class=\"i a\" type=\"text\"",
    "CC:<div class=\"btn 3\">b</div>",
    "CD:<div class=\"btn a\">b</div>",
    "CE:<div class=\"btn a\">b</div>",
    "CF:<div class=\"off\">b</div>",
];

pub fn app() -> Overlay {
    super::content_tag_options::app_rendering(VIEW, RENDERS).write(
        "app/controllers/probes_controller.rb",
        concat!(
            "class ProbesController < ApplicationController\n  def show\n",
            "    @article = Article.new(id: 7, title: \"t\", body: \"a body long enough\")\n    @blank = Article.new\n",
            "    @cs = [\"btn\", \"primary\"]\n    @blanks = [\"btn\", \"\", \"a b\"]\n    @x = \"a\"\n    @empty = \"\"\n    @two = \"a b\"\n",
            "    @btn = \"btn\"\n    @on = true\n    @off = false\n    @n = 3\n  end\nend\n",
        ),
    )
}
