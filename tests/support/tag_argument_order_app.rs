//! #1691. Each line ends with the order Rails 8.1.4 evaluates in.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/probes_controller_test.rb";

const TRACKER: &str = r#"class Tracker
  LOG = []

  def self.note(x)
    LOG << x
    x
  end

  def self.time(year)
    LOG << "time"
    Time.utc(year, 1, 2)
  end

  def self.take
    out = LOG.join(",")
    LOG.clear
    out
  end
end
"#;

const HELPER: &str = r#"module ProbesHelper
  def noted_tag
    tag.p(Tracker.note("a"), class: Tracker.note("b"))
  end

  def noted_content_tag
    content_tag(:p, Tracker.note("a"), class: Tracker.note("b"))
  end

  def noted_nested
    tag.div(tag.span(Tracker.note("a"), class: Tracker.note("b")), class: Tracker.note("c"))
  end

  def noted_block
    tag.div(class: Tracker.note("a")) { Tracker.note("b") }
  end
end
"#;

const LINES: &[(&str, &str)] = &[
    (r#"<%= tag.p(Tracker.note("a"), class: Tracker.note("b")) %>"#, r#"<p class="b">a</p>|a,b"#),
    (r#"<%= content_tag(:p, Tracker.note("a"), class: Tracker.note("b")) %>"#, r#"<p class="b">a</p>|a,b"#),
    (r#"<%= tag.p(class: Tracker.note("a")) do %><%= Tracker.note("b") %><% end %>"#, r#"<p class="a">b</p>|a,b"#),
    (
        r#"<%= tag.div(tag.span(Tracker.note("a"), class: Tracker.note("b")), class: Tracker.note("c")) %>"#,
        r#"<div class="c"><span class="b">a</span></div>|a,b,c"#,
    ),
    (
        r#"<%= tag.i(tag.b(tag.u(Tracker.note("1"), id: Tracker.note("2")), id: Tracker.note("3")), id: Tracker.note("4")) %>"#,
        r#"<i id="4"><b id="3"><u id="2">1</u></b></i>|1,2,3,4"#,
    ),
    (r#"<%= true ? tag.p(Tracker.note("<"), class: Tracker.note("b")) : "" %>"#, r#"<p class="b">&lt;</p>|&lt;,b"#),
    (
        r#"<%= tag.p(Tracker.note("a"), data: { x_y: Tracker.note("b") }, hidden: Tracker.note("c")) %>"#,
        r#"<p data-x-y="b" hidden="hidden">a</p>|a,b,c"#,
    ),
    (r#"<% x = "a" %><%= tag.p(x, class: (x = "b")) %>"#, r#"<p class="b">a</p>|"#),
    (
        r#"<%= time_tag(Tracker.time(2026), Tracker.note("a"), class: Tracker.note("b")) %>"#,
        r#"<time datetime="2026-01-02T00:00:00Z" class="b">a</time>|time,a,b"#,
    ),
    (
        r#"<%= true ? time_tag(Tracker.time(2026), Tracker.note("a"), class: Tracker.note("b")) : "" %>"#,
        r#"<time datetime="2026-01-02T00:00:00Z" class="b">a</time>|time,a,b"#,
    ),
    (
        r#"<%= true ? tag.p(Tracker.note("a"), **{ class: u(Tracker.note("b c")) }) : "" %>"#,
        r#"<p class="b%20c">a</p>|a,b c"#,
    ),
    (
        r#"<%= true ? tag.p(Tracker.note("a"), class: ["base", ["nested"]], id: Tracker.note("b")) : "" %>"#,
        r#"<p class="base nested" id="b">a</p>|a,b"#,
    ),
    ("<%= noted_tag %>", r#"<p class="b">a</p>|a,b"#),
    ("<%= noted_content_tag %>", r#"<p class="b">a</p>|a,b"#),
    ("<%= noted_nested %>", r#"<div class="c"><span class="b">a</span></div>|a,b,c"#),
    ("<%= noted_block %>", r#"<div class="a">b</div>|a,b"#),
];

pub fn app() -> emit_and_run::Overlay {
    let view: String = LINES.iter().enumerate().map(|(i, (markup, _))| format!("L{i}:{markup}|<%= Tracker.take %>\n")).collect();
    let asserts: String =
        LINES.iter().enumerate().map(|(i, (_, want))| format!("    assert_includes response.body, {:?}\n", format!("L{i}:{want}\n"))).collect();
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"probe\", to: \"probes#show\"\n")
        .write("app/models/tracker.rb", TRACKER)
        .write("app/helpers/probes_helper.rb", HELPER)
        .write("app/controllers/probes_controller.rb", "class ProbesController < ApplicationController\n  layout false\n\n  def show\n  end\nend\n")
        .write("app/views/probes/show.html.erb", &view)
        .write(
            TEST,
            &format!("require \"test_helper\"\n\nclass ProbesControllerTest < ActionDispatch::IntegrationTest\n  test \"content runs ahead of attributes\" do\n    get \"/probe\"\n    assert_response :success\n{asserts}  end\nend\n"),
        )
}
