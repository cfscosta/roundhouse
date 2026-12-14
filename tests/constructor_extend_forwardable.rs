//! `Klass.new(…, k: v)` and `Klass.new(x, **options)` on a class that
//! `extend Forwardable`. Forwardable defines no `new`, `allocate` or
//! `extended` hook (Ruby 4.0.7: its instance methods are the
//! `def_delegator` family, `extended` is `Module`'s), so the class's `new`
//! is still `Class#new` and its keywords bind as the source's. Before, any
//! `extend` of a module the app does not define made the constructor
//! lookup unmodeled and every keyword call to the class a raise.
//!
//! What a delegator call declares is another matter: `def_delegator
//! :@factory, :build, :new` in a `class << self` that extends Forwardable,
//! or in a class body that extends SingleForwardable, defines the class's
//! own `new` (Ruby 4.0.7: `Klass.method(:new).owner` is the singleton
//! class), and one naming `:initialize` replaces the instance's. Those
//! stay refused, as does `extend SingleForwardable` itself.

#[path = "support/scratch.rs"]
mod scratch;
#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

use roundhouse::project::BuildTarget;

const REFUSAL: &str = "unmodeled constructor lookup";

include!("constructor_extend_forwardable/shared.rs");

#[test]
fn a_class_extending_forwardable_keeps_its_keyword_constructor_calls() {
    for extend in ["extend Forwardable"] {
        for target in [BuildTarget::Ruby, BuildTarget::Spinel] {
            let (_emitted, errors) = app(extend).emit(target);
            assert!(!errors.iter().any(|e| e.contains("constructor keyword arguments")), "{extend} {target:?}: {errors:#?}");
        }
    }
}

#[test]
fn a_class_extending_forwardable_binds_keywords_as_ruby_does() {
    let run = app("extend Forwardable").run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("forwardable constructor passed"), "{}", run.stdout);
}

/// An `extend` of a module nothing has verified still refuses.
#[test]
fn an_extend_of_an_unknown_module_is_still_refused() {
    let (_emitted, errors) = app("extend Gem::Deprecate").emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains(REFUSAL)), "not refused: {errors:#?}");
}

/// Delegators that name a constructor method, or a name only a constant
/// holds, an `extend Forwardable` in the singleton body, and
/// SingleForwardable, whose delegators land on the class side, keep the
/// refusal.
#[test]
fn a_delegator_naming_a_constructor_method_is_still_refused() {
    let unrefused = [
        "extend SingleForwardable",
        "class << self\n    extend Forwardable\n    def_delegator :@factory, :build, :new\n  end\n  extend Forwardable",
        "extend Forwardable\n  def_delegator :@factory, :build, :allocate",
        "extend Forwardable\n  def_delegator :@setup, :run, :initialize",
        "extend Forwardable\n  def_delegators :@setup, :initialize",
        "extend Forwardable\n  delegate [:new] => :@factory",
        // A name only a constant holds, in the singleton body and in the class body.
        "NAME = :new\n  class << self\n    extend Forwardable\n    def_delegator :@factory, :build, NAME\n  end\n  extend Forwardable",
        "NAME = :initialize\n  extend Forwardable\n  def_delegator :@setup, :run, NAME",
        // `new` among names the target partly defines: lowering keeps `run` and drops `new`.
        "class Factory\n    def run\n      1\n    end\n  end\n  @factory = Factory.new\n  class << self\n    extend Forwardable\n    def_delegators :@factory, :run, :new\n  end\n  extend Forwardable",
        // A mapping whose keys include `to`, a splatted argument list, a double-splatted mapping.
        "extend Forwardable\n  instance_delegate initialize: :@setup, to: :@other",
        "ARGS = [:@setup, :run, :initialize]\n  extend Forwardable\n  def_delegator(*ARGS)",
        "OPTS = { initialize: :@setup }\n  extend Forwardable\n  instance_delegate(**OPTS)",
        "extend Forwardable\n  delegate initialize: :@x, to: :@y",
        // Forwardable extended onto the singleton class itself.
        "class << self\n    extend Forwardable\n  end\n  extend Forwardable",
    ]
    .into_iter()
    .filter(|extend| !app(extend).emit(BuildTarget::Ruby).1.iter().any(|e| e.contains(REFUSAL)))
    .collect::<Vec<_>>();
    assert!(unrefused.is_empty(), "not refused: {unrefused:#?}");
}

/// ActiveSupport's `delegate :name, to: target` (no Forwardable) keeps
/// main's behaviour: its options' values are not names (`to: Registry`,
/// `allow_nil: true`), and a splatted name list (`delegate *NAMES, to:`)
/// is accepted as main accepts it. Only a literal constructor name counts.
const REGISTRY: &str = "module Registry\n  def self.to_s\n    \"reg\"\n  end\nend\n";
const BOX: &str = "class WidgetBox\n  NAMES = [:size]\n  delegate :to_s, to: Registry, allow_nil: true\n  delegate *NAMES, to: :items\n\n  attr_reader :value\n\n  def initialize(value: 1)\n    @value = value\n  end\n\n  def items\n    [value]\n  end\nend\n";
const BOX_CALLER: &str = "module WidgetBoxMaker\n  def self.seven\n    WidgetBox.new(value: 7)\n  end\nend\n";

fn widget_box() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/registry.rb", REGISTRY)
        .write("app/models/widget_box.rb", BOX)
        .write("app/models/widget_box_maker.rb", BOX_CALLER)
}

#[test]
fn an_active_support_delegate_keeps_keyword_constructor_calls() {
    for target in [BuildTarget::Ruby, BuildTarget::Spinel] {
        let (_emitted, errors) = widget_box().emit(target);
        assert!(!errors.iter().any(|e| e.contains("constructor keyword arguments")), "{target:?}: {errors:#?}");
    }
    let run = widget_box().run_ruby(
        // `box.to_s` is `Registry.to_s`: the runtime's `Module#delegate` takes a constant `to:` as the target (#2575).
        "box = WidgetBoxMaker.seven\nraise [box.value, box.size, box.to_s].inspect unless [box.value, box.size, box.to_s] == [7, 1, \"reg\"]\nputs \"active support delegate passed\"\n",
    );
    run.assert_passes();
    assert!(run.stdout.contains("active support delegate passed"), "{}", run.stdout);
}
