//! A hand-rolled component base class's slot macros declare an accessor
//! for the name they are given (`attr_accessor name`) and bind a local
//! from it (`ivar = :"@#{name}"`) before the `define_method`s that read
//! it. On a plain class, each call expands into the accessors and the
//! methods it defines, with the local computed where the call is. The
//! expected values are Ruby 4.0.9 with ActiveSupport 8.1's answers.

use super::emit_and_run;

const BASE: &str = r##"class BaseComponent
  attr_accessor :content

  def self.renders_one(name)
    attr_accessor name
    ivar = :"@#{name}"
    define_method(:"#{name}?") { instance_variable_get(ivar).present? }
  end

  def self.renders_many(name)
    attr_writer name
    ivar = :"@#{name}"
    define_method(name) { instance_variable_get(ivar) || [] }
    define_method(:"#{name}?") { instance_variable_get(ivar).present? }
  end
end
"##;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/components/base_component.rb", BASE)
        .write("app/components/modal_component.rb", "class ModalComponent < BaseComponent\n  renders_one :header\n  renders_one :body\nend\n")
        .write("app/components/tabs_component.rb", "class TabsComponent < BaseComponent\n  renders_many :tabs\nend\n")
        .write("app/components/slot_probe.rb", PROBE)
}

// In the tree, not the script: the Ruby tree's shake keeps a model-shaped predicate (`body?`) only where the tree calls it.
const PROBE: &str = r##"module SlotProbe
  def self.run
    modal = ModalComponent.new
    got = [modal.header?, modal.body?, modal.header.inspect]
    modal.header = "Title"
    modal.body = ""
    modal.content = "x"
    got = got + [modal.header?, modal.header, modal.body?, modal.content]
    tabs = TabsComponent.new
    got = got + [tabs.tabs, tabs.tabs?]
    tabs.tabs = ["a", "b"]
    got + [tabs.tabs, tabs.tabs?]
  end
end
"##;

const SCRIPT: &str = r##"got = SlotProbe.run
# Ruby 4.0.9 + ActiveSupport 8.1:
raise got.inspect unless got == [false, false, "nil", true, "Title", false, "x", [], false, ["a", "b"], true]
puts "slot macros passed"
"##;

#[test]
fn a_macro_local_computed_from_its_argument_is_captured() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("slot macros passed"), "{}", run.stdout);
}

/// A local the expansion cannot fold (a call of the class's own method) is
/// computed once, where the call is, as Ruby runs the macro there.
#[test]
fn a_macro_local_from_a_class_method_is_computed_where_the_call_is() {
    let run = app()
        .edit("app/components/base_component.rb", "    ivar = :\"@#{name}\"\n    define_method(:\"#{name}?\")", "    ivar = slot_ivar(name)\n    define_method(:\"#{name}?\")")
        .edit("app/components/base_component.rb", "  def self.renders_many", "  def self.slot_ivar(name)\n    puts \"slot #{name}\"\n    :\"@#{name}\"\n  end\n\n  def self.renders_many")
        .run_ruby(SCRIPT);
    run.assert_passes();
    // Ruby 4.0.9: once per call, as the class loads.
    assert!(run.stdout.contains("slot header\nslot body\n"), "{}", run.stdout);
}

/// A local the expansion cannot fold that names a method leaves the call
/// as it was, reported, rather than guessing the name.
#[test]
fn a_method_named_by_a_local_it_cannot_fold_is_reported() {
    let errors = app()
        .edit("app/components/base_component.rb", "    define_method(:\"#{name}?\") { instance_variable_get(ivar).present? }\n  end\n\n  def self.renders_many", "    predicate = predicate_name(name)\n    define_method(predicate) { instance_variable_get(ivar).present? }\n  end\n\n  def self.predicate_name(name)\n    puts name\n    :\"#{name}?\"\n  end\n\n  def self.renders_many")
        .check_errors();
    let refused = errors.iter().filter(|e| e.contains("`renders_one` defines methods this call does not expand (a defined name is known only when it runs)")).count();
    assert_eq!(refused, 2, "{errors:#?}");
}

/// A reader the macro's `attr_accessor` and its `define_method` both
/// define is refused rather than ordered by guess.
#[test]
fn an_accessor_the_macro_also_defines_is_reported() {
    let errors = app().edit("app/components/base_component.rb", "    attr_writer name\n", "    attr_accessor name\n").check_errors();
    assert!(errors.iter().any(|e| e.contains("`renders_many` defines methods this call does not expand (`tabs` is defined twice)")), "{errors:#?}");
}

/// A local reassigned after a defined method captured it is the later
/// value when the method runs (Ruby 4.0.9: `header?` is `true` here, from
/// `@content`): the expansion would read the earlier one, so it is reported.
#[test]
fn a_captured_local_reassigned_after_is_reported() {
    let errors = app()
        .edit("app/components/base_component.rb", "  end\n\n  def self.renders_many", "    ivar = :@content\n  end\n\n  def self.renders_many")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("`renders_one` defines methods this call does not expand (it reassigns `ivar` after a defined method captured it)")), "{errors:#?}");
}

const TOAST: &str = r##"class ToastComponent < BaseComponent
  renders_one :icon
  renders_one :link

  def initialize(opts = {})
    @icon = opts[:icon]
    @icon_name = opts[:icon_name]
    @link = opts[:link]
  end

  def icon
    if @icon then @icon elsif @icon_name then "named:#{@icon_name}" end
  end

  def link = @link || "#"
end
"##;

const TOAST_PROBE: &str = r##"module ToastProbe
  def self.run
    a = ToastComponent.new(icon: "bell")
    b = ToastComponent.new(icon_name: "star")
    c = ToastComponent.new
    got = [a.icon, a.icon?, b.icon, b.icon?, c.icon.inspect, c.icon?, c.link, c.link?]
    c.icon = "x"
    c.link = "/home"
    got = got + [c.icon, c.icon?, c.link, c.link?]
    e = EarlyComponent.new
    got = got + [e.icon.inspect, e.icon?]
    e.icon = "set"
    got + [e.icon, e.icon?]
  end
end
"##;

/// The class's own `def` of a name the macro's `attr_accessor` defines is
/// the later of the two in its body, as Ruby has it: written after the
/// call it replaces the macro's reader, written before it is replaced.
#[test]
fn a_classs_own_def_and_the_macros_accessor_follow_source_order() {
    let run = app()
        .write("app/components/toast_component.rb", TOAST)
        .write("app/components/early_component.rb", "class EarlyComponent < BaseComponent\n  def icon = \"own\"\n  renders_one :icon\nend\n")
        .write("app/components/toast_probe.rb", TOAST_PROBE)
        .run_ruby(r##"got = ToastProbe.run
# Ruby 4.0.9 + ActiveSupport 8.1:
raise got.inspect unless got == ["bell", true, "named:star", false, "nil", false, "#", false, "x", true, "/home", true, "nil", false, "set", true]
puts "toast passed"
"##);
    run.assert_passes();
    assert!(run.stdout.contains("toast passed"), "{}", run.stdout);
}
