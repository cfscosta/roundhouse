//! A class method that `define_method`s a name it computes (a slot macro, as view_component's `__vc_define_slot`
//! defines `_call_#{slot}`) defines an instance method of the class: Ruby's `Class#new` is a singleton method, so a
//! keyword `new` on that class still reaches its own `initialize`. Where `self` may be the singleton class (a block its
//! receiver may `instance_exec`, `singleton_class.define_method`, `define_singleton_method`), or where the computed
//! name may be the `initialize` a subclass without its own runs, the lookup stays unknown.

use super::emit_and_run;

// Not called from the class body: a call there is expanded (or refused) as a class macro, never reaching the lookup.
const PANEL: &str = r##"class Panel
  def self.slot(name)
    setter = :"with_#{name}"
    define_method(setter) do |value|
      @slots[name] = value
      self
    end
    define_method(:"#{name}_slot") { @slots[name] }
  end

  def self.counters(*names)
    names.each do |name|
      define_method(:"#{name}_count") { @slots.fetch(name, []).size }
    end
  end

  def initialize(title:, tone: "plain")
    @title = title
    @tone = tone
    @slots = {}
  end

  def summary
    "#{@title} (#{@tone})"
  end
end
"##;

// Not a model method: the constructor contract is checked where a view's keyword call is lowered.
const PARTIAL: &str = "<%= Panel.new(title: article.title, tone: \"warm\").summary %>\n";

fn panel_app(panel: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/panel.rb", panel).write("app/views/articles/_panel_line.html.erb", PARTIAL)
}

const PROBE: &str = "line = Views::Articles.panel_line(Article.new(title: \"Hi\"))\nraise line.inspect unless line.include?(\"Hi (warm)\")\nputs 'slot macro passed'\n";

const UNKNOWN_LOOKUP: &str = "unmodeled constructor lookup";

#[test]
fn a_keyword_new_on_a_class_with_a_define_method_class_method_runs_on_ruby() {
    panel_app(PANEL).run_ruby(PROBE).assert_passes();
}

fn spinel_errors(panel: &str) -> Vec<String> {
    panel_app(panel).emit(roundhouse::project::BuildTarget::Spinel).1
}

/// Spinel still refuses the computed `define_method`s themselves (no tree defines a name chosen as it runs), but not the
/// keyword `new`.
#[test]
fn a_keyword_new_on_a_class_with_a_define_method_class_method_is_no_lookup_refusal_on_spinel() {
    let errors = spinel_errors(PANEL);
    assert!(!errors.is_empty() && errors.iter().all(|e| e.contains("runtime-defined method not supported")), "{errors:#?}");
}

fn refused(panel: &str) {
    let errors = spinel_errors(panel);
    assert!(errors.iter().any(|e| e.contains(UNKNOWN_LOOKUP)), "{errors:#?}");
}

#[test]
fn a_definition_on_the_singleton_class_keeps_the_lookup_unknown() {
    refused(&PANEL.replace("    define_method(:\"#{name}_slot\") { @slots[name] }", "    singleton_class.define_method(name) { |**kw| allocate }"));
}

#[test]
fn a_singleton_method_definition_keeps_the_lookup_unknown() {
    refused(&PANEL.replace("    define_method(:\"#{name}_slot\") { @slots[name] }", "    define_singleton_method(name) { |**kw| allocate }"));
}

#[test]
fn a_definition_in_a_block_that_may_rebind_self_keeps_the_lookup_unknown() {
    refused(&PANEL.replace("    names.each do |name|", "    names.instance_exec(names) do |name|"));
}

/// A name the caller hands in may be `initialize`, which replaces the class's own `def initialize`.
const ANY_NAME: (&str, &str) = ("    define_method(:\"#{name}_slot\") { @slots[name] }", "    define_method(name) { @slots[name] }");

#[test]
fn a_computed_name_that_may_spell_initialize_keeps_the_lookup_unknown() {
    refused(&PANEL.replace(ANY_NAME.0, ANY_NAME.1));
    // A parameter keeps the caller's name on the path that skips its assignment.
    refused(&PANEL.replace(ANY_NAME.0, &format!("    name = :default_slot if name.nil?\n{}", ANY_NAME.1)));
    refused(&PANEL.replace("    names.each do |name|\n      define_method(:\"#{name}_count\")", "    names.each do |name|\n      define_method(name)"));
    // The block's parameter, not the local assigned before it, is the name.
    refused(&PANEL.replace(
        "    names.each do |name|\n      define_method(:\"#{name}_count\")",
        "    name = :\"count_#{names.size}\"\n    names.each do |name|\n      define_method(name)",
    ));
}

/// A local written other than by plain assignment is not followed: each of these leaves it `:initialize`.
#[test]
fn a_local_rewritten_in_place_keeps_the_lookup_unknown() {
    for rewrite in [
        "label, unused = :initialize, nil",
        "label &&= :initialize",
        "label.replace(\"initialize\")",
        ":initialize => label",
        "begin\n      raise ArgumentError\n    rescue ArgumentError => label\n    end",
    ] {
        refused(&PANEL.replace(
            "    names.each do |name|\n      define_method(:\"#{name}_count\")",
            &format!("    label = +\"other\"\n    {rewrite}\n    define_method(label) {{ 0 }}\n    names.each do |name|\n      define_method(:\"#{{name}}_count\")"),
        ));
    }
    // A parameter default runs before the body, when the caller leaves that argument out.
    refused(&PANEL.replace(
        "  def self.counters(*names)\n",
        "  def self.counters(unused = (label = :initialize), *names)\n    label = :other if unused == 1\n    define_method(label) { 0 }\n",
    ));
}

/// Only a core receiver's `each` is known to yield without rebinding `self`; an app's own may `instance_exec` the block.
#[test]
fn an_iterator_on_a_receiver_handed_in_keeps_the_lookup_unknown() {
    refused(&PANEL.replace("  def self.counters(*names)\n    names.each do |name|", "  def self.counters(runner)\n    runner.each do |name|"));
    // A rest parameter written again holds what it was given.
    refused(&PANEL.replace("  def self.counters(*names)\n    names.each do |name|", "  def self.counters(runner, *names)\n    names = runner\n    names.each do |name|"));
    // A block parameter of the rest parameter's name holds whatever that block is handed.
    refused(&PANEL.replace(
        "  def self.counters(*names)\n    names.each do |name|",
        "  def self.counters(runner, *names)\n    [runner].each do |names|\n    names.each do |name|",
    ).replace("      define_method(:\"#{name}_count\") { @slots.fetch(name, []).size }\n    end\n", "      define_method(:\"#{name}_count\") { @slots.fetch(name, []).size }\n    end\n    end\n"));
}

#[test]
fn a_computed_name_a_subclass_may_run_as_initialize_keeps_the_lookup_unknown() {
    let inherited = PANEL.replace(ANY_NAME.0, ANY_NAME.1).replacen("class Panel\n", "class BasePanel\n", 1) + "class Panel < BasePanel\nend\n";
    refused(&inherited);
}

/// view_component 4's `ViewComponent::Base` includes both: each defines `html_escape` and its aliases, no `new`.
#[test]
fn the_erb_escape_mixins_leave_the_lookup_known() {
    let panel = PANEL.replacen("class Panel\n", "class Panel\n  include ERB::Escape\n  include ActiveSupport::CoreExt::ERBUtil\n", 1);
    let lookup: Vec<_> = spinel_errors(&panel).into_iter().filter(|e| e.contains(UNKNOWN_LOOKUP)).collect();
    assert!(lookup.is_empty(), "{lookup:#?}");
}
