//! Phlex components (`ingest::phlex`): rewritten at ingest into appends
//! to an output buffer, and the gem never compiled from its source. The
//! expected HTML is what Phlex 2.4.1 and 3.0.0.beta2 themselves render
//! for the same components and calls.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::gems::{fate_of, GemFate};
use roundhouse::ingest::{ingest_app_from_tree, survey, IngestError};

const COMPONENTS: &str = r##"class ApplicationComponent < Phlex::HTML
  def before_template
    comment { "start" }
  end
end

class Badge < ApplicationComponent
  def initialize(label:, count:)
    @label = label
    @count = count
  end

  def view_template
    span(class: [:badge, nil, "badge_new"], data: { _: "root", count: 3, kind: :new_one }) { @label }
    whitespace
    span { @count }
    b { nil }
    i { :a_b }
    em { 2 }
    span(class: [nil, "lead"]) { "a" }
    span(class: ["x", [nil, "y"], [], "z"]) { "b" }
  end
end

class Page < Phlex::HTML
  def initialize(title:, items:)
    @title = title
    @items = items
  end

  def view_template
    doctype
    html(lang: "en") do
      head { title { @title } }
      body do
        h1(id: "top", hidden: true, translate: false, title: nil, tabindex: -1) { "A <b> & 'q'" }
        input(type: "checkbox", checked: true, value: "a\"<b>")
        ul do
          @items.each do |item|
            li(class: "item") { item }
          end
        end
        p do
          plain "Written: "
          strong { "yes" }
          "not written"
        end
        p { heading }
        render Badge.new(label: "<new>", count: @items.length)
        raw(safe("<hr>"))
      end
    end
  end

  def heading
    "Heading & more"
  end
end

class Links < Phlex::HTML
  def view_template
    a(href: "/x?a=1&b=2&amp;c=3") { "query" }
    a(href: "javascript:alert(1)") { "script" }
    a(href: "&#106;avascript:x") { "decimal" }
    a(href: "java&#x0A;script&colon;x") { "hex and named" }
    a(href: "jav&amp;ascript:x") { "unknown named" }
    a(href: "https://x/?q=\"y\"") { "quote" }
    a(href: :some_path) { "symbol" }
    img(src: "javascript:x", alt: "no src")
    object(data: "javascript:x") { "data" }
    a(to: "javascript:x", from: "/ok", values: "a;javascript:x") { "svg animation" }
    a("x:href" => "javascript:x") { "prefixed" }
    a(data: { href: "javascript:x" }) { "nested" }
  end
end

class Dynamic < Phlex::HTML
  def initialize(values)
    @values = values
  end

  def view_template
    div(class: @values[:klass], id: @values[:id], title: @values[:title], hidden: @values[:hidden], data: @values[:data]) { "d" }
    div(aria: { label: @values[:title], hidden: @values[:hidden] }) { "aria" }
    a(href: @values[:href]) { "link" }
    span(class: ["btn", @values[:extra]]) { "tokens" }
    input(value: @values[:number], disabled: @values[:off])
  end
end
"##;

const CALLS: &str = r##"puts Page.new(title: "T & t", items: ["one", "<two>"]).call
puts Page.new(title: "Empty", items: []).call
puts Badge.new(label: :sym_bol, count: 0).call
puts Links.new.call
[
  { klass: "a \"b\" <c>", id: "x", title: "T", hidden: true, data: { _: "root", user_id: 7, nested: { deep: :a_b } }, href: "/x?a=1&b=2", extra: :is_active, number: 1.5, off: false },
  { klass: [:one, nil, ["two", nil]], id: :sym_id, title: nil, hidden: false, data: { "raw-key" => "v", flag: true, off: nil }, href: "&#106;avascript:alert(1)", extra: nil, number: 0, off: nil },
  { klass: nil, id: nil, title: 3, hidden: nil, data: nil, href: "java\tscript:x", extra: ["x", [nil]], number: -2, off: true },
  { klass: [], id: "y", title: "", hidden: true, data: { list: ["a", :b_c] }, href: :some_path, extra: 4, number: nil, off: nil },
].each { |values| puts Dynamic.new(values).call }
"##;

/// Phlex 2.4.1's output for `CALLS`.
const PHLEX_2: &str = r##"<!doctype html><html lang="en"><head><title>T &amp; t</title></head><body><h1 id="top" hidden tabindex="-1">A &lt;b&gt; &amp; &#39;q&#39;</h1><input type="checkbox" checked value="a&quot;<b>"><ul><li class="item">one</li><li class="item">&lt;two&gt;</li></ul><p>Written: <strong>yes</strong></p><p>Heading &amp; more</p><!-- start --><span class="badge badge_new" data="root" data-count="3" data-kind="new-one">&lt;new&gt;</span> <span>2</span><b></b><i>a_b</i><em>2</em><span class=" lead">a</span><span class="x  y z">b</span><hr></body></html>
<!doctype html><html lang="en"><head><title>Empty</title></head><body><h1 id="top" hidden tabindex="-1">A &lt;b&gt; &amp; &#39;q&#39;</h1><input type="checkbox" checked value="a&quot;<b>"><ul></ul><p>Written: <strong>yes</strong></p><p>Heading &amp; more</p><!-- start --><span class="badge badge_new" data="root" data-count="3" data-kind="new-one">&lt;new&gt;</span> <span>0</span><b></b><i>a_b</i><em>2</em><span class=" lead">a</span><span class="x  y z">b</span><hr></body></html>
<!-- start --><span class="badge badge_new" data="root" data-count="3" data-kind="new-one">sym_bol</span> <span>0</span><b></b><i>a_b</i><em>2</em><span class=" lead">a</span><span class="x  y z">b</span>
<a href="/x?a=1&b=2&amp;c=3">query</a><a>script</a><a>decimal</a><a>hex and named</a><a>unknown named</a><a href="https://x/?q=&quot;y&quot;">quote</a><a href="some-path">symbol</a><img alt="no src"><object data="javascript:x">data</object><a to="javascript:x" from="/ok" values="a;javascript:x">svg animation</a><a x:href="javascript:x">prefixed</a><a data-href="javascript:x">nested</a>
<div class="a &quot;b&quot; <c>" id="x" title="T" hidden data="root" data-user-id="7" data-nested-deep="a-b">d</div><div aria-label="T" aria-hidden>aria</div><a href="/x?a=1&b=2">link</a><span class="btn is-active">tokens</span><input value="1.5">
<div class="one two" id="sym-id" data-raw-key="v" data-flag>d</div><div>aria</div><a>link</a><span class="btn">tokens</span><input value="0">
<div title="3">d</div><div aria-label="3">aria</div><a>link</a><span class="btn x">tokens</span><input value="-2" disabled>
<div id="y" title="" hidden data-list="a b-c">d</div><div aria-label="" aria-hidden>aria</div><a href="some-path">link</a><span class="btn 4">tokens</span><input>
"##;

/// Phlex 3.0.0.beta2's: an attribute value escapes `<` and `>` too.
const PHLEX_3: &str = r##"<!doctype html><html lang="en"><head><title>T &amp; t</title></head><body><h1 id="top" hidden tabindex="-1">A &lt;b&gt; &amp; &#39;q&#39;</h1><input type="checkbox" checked value="a&quot;&lt;b&gt;"><ul><li class="item">one</li><li class="item">&lt;two&gt;</li></ul><p>Written: <strong>yes</strong></p><p>Heading &amp; more</p><!-- start --><span class="badge badge_new" data="root" data-count="3" data-kind="new-one">&lt;new&gt;</span> <span>2</span><b></b><i>a_b</i><em>2</em><span class="lead">a</span><span class="x y z">b</span><hr></body></html>
<!doctype html><html lang="en"><head><title>Empty</title></head><body><h1 id="top" hidden tabindex="-1">A &lt;b&gt; &amp; &#39;q&#39;</h1><input type="checkbox" checked value="a&quot;&lt;b&gt;"><ul></ul><p>Written: <strong>yes</strong></p><p>Heading &amp; more</p><!-- start --><span class="badge badge_new" data="root" data-count="3" data-kind="new-one">&lt;new&gt;</span> <span>0</span><b></b><i>a_b</i><em>2</em><span class="lead">a</span><span class="x y z">b</span><hr></body></html>
<!-- start --><span class="badge badge_new" data="root" data-count="3" data-kind="new-one">sym_bol</span> <span>0</span><b></b><i>a_b</i><em>2</em><span class="lead">a</span><span class="x y z">b</span>
<a href="/x?a=1&b=2&amp;c=3">query</a><a>script</a><a>decimal</a><a>hex and named</a><a>unknown named</a><a href="https://x/?q=&quot;y&quot;">quote</a><a href="some-path">symbol</a><img alt="no src"><object>data</object><a from="/ok">svg animation</a><a>prefixed</a><a data-href="javascript:x">nested</a>
<div class="a &quot;b&quot; &lt;c&gt;" id="x" title="T" hidden data="root" data-user-id="7" data-nested-deep="a-b">d</div><div aria-label="T" aria-hidden>aria</div><a href="/x?a=1&b=2">link</a><span class="btn is-active">tokens</span><input value="1.5">
<div class="one two" id="sym-id" data-raw-key="v" data-flag>d</div><div>aria</div><a>link</a><span class="btn">tokens</span><input value="0">
<div title="3">d</div><div aria-label="3">aria</div><a>link</a><span class="btn x">tokens</span><input value="-2" disabled>
<div id="y" title="" hidden data-list="a b-c">d</div><div aria-label="" aria-hidden>aria</div><a href="some-path">link</a><span class="btn 4">tokens</span><input>
"##;

fn lock(version: &str) -> String {
    format!("GEM\n  remote: https://rubygems.org/\n  specs:\n    phlex ({version})\n\nDEPENDENCIES\n  phlex\n")
}

fn rendered(lock: Option<&str>) -> emit_and_run::Run {
    let mut app = emit_and_run::empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\nend\n")
        .write("app/components/components.rb", COMPONENTS);
    if let Some(lock) = lock {
        app = app.write("Gemfile.lock", lock);
    }
    app.run_ruby(CALLS)
}

/// The rewritten components render what Phlex 2 renders.
#[test]
fn components_render_as_phlex_2_does() {
    let run = rendered(Some(&lock("2.4.1")));
    run.assert_passes();
    assert_eq!(run.stdout, PHLEX_2);
}

/// With Phlex 3 locked, as Phlex 3 renders.
#[test]
fn components_render_as_phlex_3_does() {
    let run = rendered(Some(&lock("3.0.0.beta2")));
    run.assert_passes();
    assert_eq!(run.stdout, PHLEX_3);
}

const SCHEMA: &str = "ActiveRecord::Schema.define(version: 1) do\n  \
    create_table :articles do |t|\n    t.string :title\n  end\nend\n";

fn tree(files: &[(&str, &str)]) -> HashMap<PathBuf, Vec<u8>> {
    let mut tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    tree.insert(PathBuf::from("db/schema.rb"), SCHEMA.as_bytes().to_vec());
    tree.insert(PathBuf::from("app/models/article.rb"), b"class Article < ApplicationRecord\nend\n".to_vec());
    tree.insert(
        PathBuf::from("config/routes.rb"),
        b"Rails.application.routes.draw do\n  resources :articles, only: :index\nend\n".to_vec(),
    );
    for (path, text) in files {
        tree.insert(PathBuf::from(path), text.as_bytes().to_vec());
    }
    tree
}

fn unsupported(gaps: &[IngestError]) -> Vec<String> {
    gaps.iter()
        .filter_map(|g| match g {
            IngestError::Unsupported { file, message } => Some(format!("{file}: {message}")),
            _ => None,
        })
        .collect()
}

fn component(body: &str) -> String {
    format!("class Card < Phlex::HTML\n  def view_template\n{body}\n  end\nend\n")
}

/// Strict ingest refuses the component at the construct it cannot rewrite.
fn refusal(body: &str) -> String {
    refusal_of(&component(body))
}

fn refusal_of(source: &str) -> String {
    let err = ingest_app_from_tree(tree(&[("app/components/card.rb", source)])).expect_err("refused");
    let text = err.to_string();
    assert!(text.contains("app/components/card.rb"), "{text}");
    text
}

#[test]
fn a_construct_outside_the_subset_is_refused() {
    for (body, wanted) in [
        ("    yield", "`yield`"),
        ("    div(style: @style)", "`style:` value known only at run time"),
        ("    div(**@attributes)", "splat"),
        ("    x = div { \"a\" }", "`div` used as a value"),
        ("    svg { }", "`svg` is not lowered yet"),
        ("    div(onclick: \"x\")", "unsafe attribute name `onclick`"),
        ("    a(href: \"&#xD800;x\")", "invalid code point"),
        ("    div(http: { equiv: \"refresh\" })", "unsafe attribute name `http-equiv`"),
        ("    render Card.new { }", "content block"),
        ("    p { |x| x }", "parameters"),
        ("    [1].each { |i| div { next } }", "`next`"),
        ("    plain(<<~T.strip)\n      x\n    T", "heredoc"),
        ("    a(href: [])", "no tokens given to the reference attribute `href`"),
        ("    img(srcset: [\"a.png 1x\"])", "joins with commas"),
        ("    img(srcset: @srcset)", "`srcset:` value known only at run time on `img`"),
        ("    div(title: \"old\", title: nil)", "the attribute `title` given twice"),
        ("    __phlex_attr_1 = 1\n    div { __phlex_attr_1 }", "`__phlex_`"),
        ("    plain <<~T\n      x\n    T", "heredoc"),
        ("    div { <<~T }\n      x\n    T", "heredoc"),
        ("    div(title: <<~T)\n      x\n    T", "heredoc"),
        ("    render String.new(\"x\")", "only `render SomeComponent.new(...)`"),
        ("    span(title:)", "`title` used as a value"),
        ("    div(data: { label: \"old\", label: nil })", "the key `label` given twice in a nested Hash"),
        ("    self.div { \"x\" }", "`self.div` is not lowered yet"),
    ] {
        let text = refusal(body);
        assert!(text.contains("Phlex component: ") && text.contains(wanted), "{body}: {text}");
    }
}

/// Refused at the class: an `around_template` the synthesized render
/// would not call, a heredoc default whose body a copied parameter list
/// drops, a `def` inside a call other than a visibility, a `format_object`
/// the synthesized text writer would not call, and an app that opens
/// `Phlex::HTML` itself, with or without a component.
#[test]
fn a_component_outside_the_subset_is_refused_at_its_class() {
    for (source, wanted) in [
        (
            "class Card < Phlex::HTML\n  def around_template\n    plain \"a\"\n    yield\n  end\n\n  def view_template\n    div { \"x\" }\n  end\nend\n",
            "overrides `around_template`",
        ),
        (
            "class Card < Phlex::HTML\n  def view_template(text = <<~TXT)\n    hello\n  TXT\n    plain text\n  end\nend\n",
            "heredoc",
        ),
        (
            "class Card < Phlex::HTML\n  memoize def view_template\n    div { \"x\" }\n  end\nend\n",
            "`memoize def view_template` is not lowered yet",
        ),
        (
            "module Phlex\n  class HTML\n    def helper\n      1\n    end\n  end\nend\n\nclass Card < Phlex::HTML\n  def view_template\n    div { \"x\" }\n  end\nend\n",
            "the app opens `Phlex::HTML` itself",
        ),
        (
            "class Card < Phlex::HTML\n  def view_template\n    raw(safe(@html))\n  end\n\n  def safe(html)\n    html.to_s\n  end\nend\n",
            "the component's own `safe`",
        ),
        (
            "class Card < Phlex::HTML\n  def view_template\n    div { \"a\" }\n  end\n\n  def view_template\n    div { \"b\" }\n  end\nend\n",
            "`view_template` defined twice",
        ),
        (
            "class Card < Phlex::HTML\n  def view_template\n    div { 1.5 }\n  end\n\n  def format_object(value)\n    value.round.to_s\n  end\nend\n",
            "overrides `format_object`",
        ),
        (
            "module Phlex\n  class HTML < Phlex::SGML\n    def view_template\n      div { \"x\" }\n    end\n  end\nend\n",
            "the app opens `Phlex::HTML` itself, which is not lowered yet",
        ),
    ] {
        let text = refusal_of(source);
        assert!(text.contains("Phlex component: ") && text.contains(wanted), "{source}: {text}");
    }
}

/// Refused where what a call is depends on code elsewhere: a Phlex name
/// a class-body branch defines or a subclass overrides, and a constructor
/// whose constant resolves to a plain class that shadows a component.
#[test]
fn a_call_that_depends_on_code_elsewhere_is_refused() {
    for (source, wanted) in [
        (
            "class Card < Phlex::HTML\n  if ENV[\"X\"]\n    def title\n      \"custom\"\n    end\n  end\n\n  def view_template\n    title { \"Heading\" }\n  end\nend\n",
            "`title` is defined in a branch of a class-body `if`",
        ),
        (
            "class Base < Phlex::HTML\n  def view_template\n    title { \"base\" }\n  end\nend\n\nclass Child < Base\n  def title\n    plain \"child\"\n  end\nend\n",
            "`title` is defined in `Child`, which inherits this method",
        ),
        (
            "class Panel < Phlex::HTML\nend\n\nmodule Views\n  class Panel < String\n  end\n\n  class Card < Phlex::HTML\n    def view_template\n      render Panel.new(\"x\")\n    end\n  end\nend\n",
            "only `render SomeComponent.new(...)`",
        ),
    ] {
        let text = refusal_of(source);
        assert!(text.contains("Phlex component: ") && text.contains(wanted), "{source}: {text}");
    }
}

/// A component through `Phlex::SVG` is not lowered yet, nor one through
/// an app base class of it; survey mode records each and keeps going,
/// and leaves out what builds on a refused one: a subclass, whose
/// inherited hook keeps its Phlex calls, and a component that renders it.
#[test]
fn survey_records_each_refused_component() {
    survey::activate();
    let result = ingest_app_from_tree(tree(&[
        ("app/components/icon_base.rb", "class IconBase < Phlex::SVG\nend\n"),
        ("app/components/icon.rb", "class Icon < IconBase\n  def view_template\n    path(d: \"M0\")\n  end\nend\n"),
        ("app/components/card.rb", &component("    yield")),
        ("app/components/badge.rb", "class Badge < Phlex::HTML\n  def view_template\n    span { \"x\" }\n  end\nend\n"),
        ("app/components/bad_base.rb", "class BadBase < Phlex::HTML\n  def before_template\n    svg { }\n  end\nend\n"),
        ("app/components/child.rb", "class Child < BadBase\n  def view_template\n    div { \"x\" }\n  end\nend\n"),
        ("app/components/shows.rb", "class Shows < Phlex::HTML\n  def view_template\n    render Icon.new\n  end\nend\n"),
    ]));
    let gaps: Vec<String> = survey::drain()
        .iter()
        .filter_map(|g| match g {
            IngestError::Unsupported { file, message } => Some(format!("{file}: {message}")),
            _ => None,
        })
        .collect();
    let app = result.expect("survey ingest recovers");
    // The one left is lowered: its template appends to the output buffer.
    let badge = app.library_classes.iter().find(|c| c.name.0.as_str() == "Badge").expect("Badge");
    let template = badge.methods.iter().find(|m| m.name.as_str() == "view_template").expect("view_template");
    assert!(format!("{:?}", template.body).contains("__phlex_out"), "{:?}", template.body);
    assert!(app.library_classes.iter().any(|c| c.name.0.as_str() == "Phlex::HTML"), "the synthesized base");
    for (file, wanted) in [
        ("icon_base.rb", "renders through `Phlex::SVG`"),
        ("icon.rb", "renders through `Phlex::SVG`"),
        ("card.rb", "`yield`"),
        ("bad_base.rb", "`svg` is not lowered yet"),
        ("child.rb", "its base class `BadBase` is not lowered"),
        ("shows.rb", "it renders `Icon`, which is not lowered"),
    ] {
        assert!(gaps.iter().any(|g| g.contains(file) && g.contains(wanted)), "{wanted} in {gaps:#?}");
    }
    assert_eq!(gaps.len(), 6, "{gaps:#?}");
}

/// A component reopened in another file is refused at its declaration,
/// not passed through with the reopening's element calls unrewritten.
#[test]
fn a_reopened_component_is_refused_at_its_superclass() {
    let reopening = "class Card\n  def extra\n    div { \"x\" }\n  end\nend\n";
    let err = ingest_app_from_tree(tree(&[("app/components/a_card_ext.rb", reopening), ("app/components/card.rb", &component("    h2 { extra }"))]))
        .expect_err("refused");
    let text = err.to_string();
    assert!(text.contains("app/components/card.rb"), "{text}");
    assert!(text.contains("1:14: Phlex component: `Card` is opened in more than one place"), "{text}");
}

/// A component declared in a test file is refused too: test-file classes
/// join the library classes only later, for analysis.
#[test]
fn a_component_in_a_test_file_is_refused() {
    let test = format!("{}\nclass CardTest < ActiveSupport::TestCase\n  test \"renders\" do\n    assert true\n  end\nend\n", component("    h2 { \"x\" }"));
    let err = ingest_app_from_tree(tree(&[("test/components/card_test.rb", &test)])).expect_err("refused");
    let text = err.to_string();
    assert!(text.contains("test/components/card_test.rb"), "{text}");
    assert!(text.contains("Phlex component: `Card` is declared in a test file"), "{text}");
}

/// A test file's classes keep their superclass as written (`Base`, not
/// `Views::Base`), so it is looked up from the class's namespace: survey
/// mode refuses the component through the base class as well.
#[test]
fn survey_records_a_test_file_component_through_a_relative_base_class() {
    let test = "module Views\n  class Base < Phlex::HTML\n  end\n\n  class Card < Base\n    def view_template\n      h2 { \"x\" }\n    end\n  end\nend\n\nclass CardTest < ActiveSupport::TestCase\n  test \"renders\" do\n    assert true\n  end\nend\n";
    survey::activate();
    let result = ingest_app_from_tree(tree(&[("test/components/card_test.rb", test)]));
    let gaps = unsupported(&survey::drain());
    result.expect("survey ingest recovers");
    for name in ["Views::Base", "Views::Card"] {
        let wanted = format!("Phlex component: `{name}` is declared in a test file");
        assert!(gaps.iter().any(|g| g.contains("card_test.rb") && g.contains(&wanted)), "{wanted} in {gaps:#?}");
    }
    assert_eq!(gaps.len(), 2, "{gaps:#?}");
}

/// A library class's parent is already resolved, so an unrelated class of the same name in its namespace is not taken.
#[test]
fn survey_keeps_a_library_components_resolved_parent() {
    let base = "module A\n  class B < Phlex::HTML\n  end\nend\n";
    let unrelated = "module Ns\n  module A\n    class B\n    end\n  end\nend\n";
    // A construct the rewrite refuses, so the survey shows `Ns::Card` was taken for a component.
    let card = "module Ns\n  class Card < ::A::B\n    def view_template\n      svg { }\n    end\n  end\nend\n";
    survey::activate();
    let result = ingest_app_from_tree(tree(&[
        ("app/components/a/b.rb", base),
        ("app/models/ns/a/b.rb", unrelated),
        ("app/components/ns/card.rb", card),
    ]));
    let gaps = unsupported(&survey::drain());
    result.expect("survey ingest recovers");
    assert!(gaps.iter().any(|g| g.contains("ns/card.rb") && g.contains("Phlex component: ") && g.contains("`svg`")), "{gaps:#?}");
    assert!(!gaps.iter().any(|g| g.contains("`Ns::A::B`")), "{gaps:#?}");
}

/// However long the chain of app base classes, a component is found and
/// lowered through the same walk.
#[test]
fn a_long_chain_of_base_classes_is_lowered() {
    let mut source = String::from("class Base0 < Phlex::HTML\nend\n");
    for i in 1..=70 {
        source.push_str(&format!("class Base{i} < Base{}\nend\n", i - 1));
    }
    source.push_str("class Card < Base70\n  def view_template\n    div { \"x\" }\n  end\nend\n");
    ingest_app_from_tree(tree(&[("app/components/card.rb", &source)])).expect("lowered");
}

/// A class that does not render through Phlex is left alone.
#[test]
fn an_unrelated_class_is_not_a_component() {
    let presenter = "class ArticlePresenter\n  def html\n    \"<p>x</p>\"\n  end\nend\n";
    ingest_app_from_tree(tree(&[("app/presenters/article_presenter.rb", presenter)])).expect("ingest");
}

/// Modeled, so `ingest::auto_source_gems` never compiles them from source:
/// that is what used to bring in refract's run-time compiler.
#[test]
fn phlex_and_phlex_rails_are_modeled() {
    assert_eq!(fate_of("phlex"), GemFate::Modeled);
    assert_eq!(fate_of("phlex-rails"), GemFate::Modeled);
}
