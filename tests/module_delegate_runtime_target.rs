//! The Ruby family's `Module#delegate` runtime
//! (`runtime/spinel/module_delegate.rb`) resolves `to:` the way
//! ActiveSupport does. ActiveSupport 8.1.4.1 on Ruby 4.0.7 evaluates `to:`
//! as an expression in the delegating method, so:
//!
//! - a value that is not a Symbol or String (`to: Registry`) is the target
//!   itself;
//! - `:@ivar` reads the instance variable, and `:@@cvar` the class variable;
//! - `allow_nil: true` with a nil instance variable answers nil, except
//!   for a method nil itself answers (`to_s` gives `""`);
//! - `prefix: true` with a constant `to:` raises `TypeError` when the
//!   delegation is declared ("no implicit conversion of Module into String",
//!   from Rails' own `/^[^a-z_]/.match?(to)`), and with an `:@ivar`
//!   raises `ArgumentError`.
//!
//! Before, the runtime called `send(to)`: a constant raised `TypeError`
//! ("Registry is not a symbol nor a string") and `send(:@box)` raised
//! `NoMethodError` when the delegated method was called.

#[path = "support/scratch.rs"]
mod scratch;
#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

/// An app module, the constant target. The delegating classes are defined
/// in the run script, not under `app/`: an app class's own `delegate` is
/// lowered at ingest (`src/ingest/delegate.rs`) and never reaches the
/// runtime, which serves code the emitted tree loads as Ruby (gems).
const REGISTRY: &str = "module Registry\n  def self.label\n    \"reg\"\n  end\nend\n";
const WIDGET: &str = "class Widget\n  delegate :label, to: Registry\n  delegate :size, to: :@box\n  delegate :length, to: :@nothing, allow_nil: true\n  delegate :to_s, to: :@nothing, allow_nil: true\n\n  def initialize\n    @box = [1, 2]\n    @nothing = nil\n  end\nend\n";

/// Runs `check` (a Ruby expression) against the emitted app, after the
/// script defines `Widget`, and asserts it equals `want` (a Ruby literal),
/// CRuby's value for the same program.
fn assert_answers(check: &str, want: &str) {
    let run = emit_and_run::real_blog().write("app/models/registry.rb", REGISTRY).run_ruby(&format!(
        "{WIDGET}got = ({check})\nraise \"#{{got.inspect}} (want #{{({want}).inspect}})\" unless got == ({want})\nputs \"module delegate passed\"\n"
    ));
    run.assert_passes();
    assert!(run.stdout.contains("module delegate passed"), "{}", run.stdout);
}

#[test]
fn a_constant_target_is_the_target_itself() {
    assert_answers("Widget.new.label", "\"reg\"");
}

#[test]
fn an_ivar_target_reads_the_instance_variable() {
    assert_answers("Widget.new.size", "2");
}

#[test]
fn allow_nil_answers_nil_for_a_nil_ivar_target() {
    assert_answers("Widget.new.length", "nil");
}

#[test]
fn allow_nil_still_calls_a_method_nil_answers() {
    assert_answers("Widget.new.to_s", "\"\"");
}

#[test]
fn an_ivar_target_is_called_as_rails_calls_it() {
    // A BasicObject target (no `nil?`, no `send`), a target defining its
    // own `send`, and a private method of the target (NoMethodError), as
    // ActiveSupport 8.1.4.1 on Ruby 4.0.7 answers.
    assert_answers(
        "b = Class.new(BasicObject) { def hi = \"hi\" }\n\
         s = Class.new { def send(*) = \"wrong\"\ndef hi = \"hi\"\nprivate def secret = 1 }\n\
         k = Class.new { delegate :hi, to: :@b\ndelegate :hi, to: :@s, prefix: :s\ndelegate :secret, to: :@s }\n\
         o = k.new\no.instance_variable_set(:@b, b.new)\no.instance_variable_set(:@s, s.new)\n\
         [o.hi, o.s_hi, (o.secret rescue $!.class)]",
        "[\"hi\", \"hi\", NoMethodError]",
    );
}

#[test]
fn a_cvar_target_reads_the_class_variable() {
    assert_answers(
        "shelf = Class.new { class_variable_set(:@@shelf, [4, 5, 6]) }\nshelf.delegate :first, to: :@@shelf\nshelf.new.first",
        "4",
    );
}

#[test]
fn prefix_true_with_a_constant_or_ivar_target_raises_as_rails_does() {
    assert_answers(
        "[(Class.new { delegate :label, to: Registry, prefix: true } rescue $!.class), \
         (Class.new { delegate :size, to: :@box, prefix: true } rescue $!.class)]",
        "[TypeError, ArgumentError]",
    );
}
