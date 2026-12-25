//! #1935: a local assigned in an `if` condition. Each line is tagged, and the `*_RENDERS` are what Rails 8.1.4 renders.

use super::emit_and_run::Overlay;

/// A record assigned, which every strict target checks.
pub const RECORD_VIEW: &str = concat!(
    "R0:<% if (got = @article) %><%= got.title %><% end %>|\n",
    "R1:<% if (late = @article) %>y<% end %>|<%= late.title %>\n",
    "R2:<% unless (un = @article) %>x<% else %><%= un.title %><% end %>|<%= un.title %>\n",
    "R3:<% if @article.id == 8 %>a<% elsif (el = @article) %><%= el.title %><% end %>|\n",
    "R4:<% if (ra = rb = @article) %><%= ra.title %><%= rb.title %><% end %>|\n",
    "R5:<% if (tw = @article) %><%= tw.title %><% end %><% if (tw = @other) %><%= tw.title %><% end %>|<%= tw.title %>\n",
    "R6:<% @records.each do |r| %><% if (it = r) %><%= it.title %><% end %>;<% end %>|\n",
);

pub const RECORD_RENDERS: &[&str] = &["R0:t|", "R1:y|t", "R2:t|t", "R3:t|", "R4:tt|", "R5:tu|u", "R6:t;u;|"];

/// A value that may be nil, or that JavaScript and Python take as false. Go has no truthiness for these yet.
pub const NILABLE_VIEW: &str = concat!(
    "S0:<% if (t0 = @article.title) %><%= t0 %><% else %>none<% end %>|\n",
    "S1:<% if (t1 = @blank.title) %><%= t1 %><% else %>none<% end %>|\n",
    "S2:<% unless (t2 = @blank.title) %>none<% else %><%= t2 %><% end %>|\n",
    "S3:<% if @article.id == 8 %>a<% elsif (t3 = @blank.title) %><%= t3 %><% else %>none<% end %>|\n",
    "S4:<% if (z4 = @zero) %><%= z4 %>z<% else %>none<% end %>|\n",
    "S5:<% if (e5 = @empty) %>[<%= e5 %>]<% else %>none<% end %>|\n",
    "S6:<% if @article.id == 7 && (t6 = @blank.title) %><%= t6 %><% else %>none<% end %>|\n",
    "S7:<% if (t7 = @article) && t7.id == 7 %><%= t7.title %><% end %>|\n",
);

pub const NILABLE_RENDERS: &[&str] =
    &["S0:t|", "S1:none|", "S2:none|", "S3:none|", "S4:0z|", "S5:[]|", "S6:none|", "S7:t|"];

/// An assignment Ruby may not reach, one in a loop's condition, and one inside a larger expression.
pub const DYNAMIC_VIEW: &str = concat!(
    "D0:<%= (th = @article.title) ? th : \"none\" %>|\n",
    "D1:<% same = \"o\" %><% if (same = @article.title) %><%= same %><% end %><%= same %>|\n",
    "D2:<% if @article.id == 8 && (tn = @article.title) %>a<% end %>[<%= tn %>]|\n",
    "D3:<% if @article.id == 8 %>a<% elsif (tm = @article.title) %>b<% end %>[<%= tm %>]|\n",
    "D4:<% i = 0 %><% while i < @list.length && (w = @list[i]) %><%= w %><% i += 1 %><% end %>|<%= w %>\n",
    "D5:<% @list.each do |v| %><% if v == \"p\" && (fr = v) %>P<% end %>[<%= fr %>]<% end %>|\n",
    "D6:<%= @list.map { |m| (mm = m) ? mm + \"!\" : \"\" }.join(\",\") %>|\n",
    "D7:<%= @article.lookup(\"t\") %>,<%= @article.lookup(\"zz\") %>|\n",
);

pub const DYNAMIC_RENDERS: &[&str] =
    &["D0:t|", "D1:tt|", "D2:[]|", "D3:b[t]|", "D4:pq|q", "D5:P[p][]|", "D6:p!,q!|", "D7:found!,miss|"];

pub fn app(view: &str, renders: &[&str]) -> Overlay {
    super::content_tag_options::app_rendering(view, renders)
        .write(
            "app/controllers/probes_controller.rb",
            concat!(
                "class ProbesController < ApplicationController\n  def show\n",
                "    @article = Article.new(id: 7, title: \"t\", body: \"a body long enough\")\n",
                "    @other = Article.new(id: 8, title: \"u\", body: \"a body long enough\")\n",
                "    @records = [Article.new(title: \"t\", body: \"a body long enough\", id: 1), Article.new(title: \"u\", body: \"a body long enough\", id: 2)]\n",
                "    @blank = Article.new\n    @zero = 0\n    @empty = \"\"\n    @list = [\"p\", \"q\"]\n  end\nend\n",
            ),
        )
}

/// Every line, for the targets that take an assignment wherever a value is read.
pub fn dynamic_app() -> Overlay {
    let view = [RECORD_VIEW, NILABLE_VIEW, DYNAMIC_VIEW].concat();
    app(&view, &[RECORD_RENDERS, NILABLE_RENDERS, DYNAMIC_RENDERS].concat())
        .edit(
            "app/models/article.rb",
            "  validates :title, presence: true\n",
            concat!(
                "  validates :title, presence: true\n\n  def lookup(key)\n    names = { \"t\" => \"found\" }\n",
                "    if (hit = names[key])\n      hit + \"!\"\n    else\n      \"miss\"\n    end\n  end\n",
            ),
        )
}
