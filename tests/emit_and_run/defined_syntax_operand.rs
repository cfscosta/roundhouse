//! `defined?` of an operand whose kind alone decides the answer: Ruby evaluates nothing, so `defined?(A && B)`
//! is `"expression"` with neither defined. The expected values are CRuby 4.0.9's.

use super::emit_and_run;

const WIDGET: &str = r#"class Widget
  def self.answer = defined?(MISSING_VERSION && MISSING_VERSION > 1)

  if defined? MISSING_VERSION && MISSING_VERSION > 1
    def self.branch = "taken"
  else
    def self.branch = "skipped"
  end

  def self.expressions
    [
      defined?(MISSING || 1), defined?((MISSING and 1)), defined?(MISSING ? 1 : 2), defined?((MISSING; 1)),
      defined?("a"), defined?("a#{MISSING}"), defined?([]), defined?([1, [:b]]), defined?({ a: 1 }), defined?([MISSING && 1])
    ]
  end

  def self.others
    [defined?(true), defined?(nil), defined?((nil)), defined?(()), defined?(@set = 1), @set, defined?((MISSING)), defined?((String))]
  end

  def self.kept(count)
    [defined?(count = 5), count]
  end

  def self.gathered(*args, **opts, &blk)
    [defined?(args = 1), args, defined?(opts = 1), opts, defined?(blk = 1), blk]
  end
end
"#;

const SCRIPT: &str = r##"def check(got, want) = (raise "#{got.inspect}, not #{want.inspect}" unless got == want)
check [Widget.answer, Widget.branch], ["expression", "taken"]
check Widget.expressions, ["expression"] * 10
check Widget.others, ["true", "nil", "nil", "nil", "assignment", nil, nil, "constant"]
check Widget.kept(3), ["assignment", 3]
check Widget.gathered(3, a: 1), ["assignment", [3], "assignment", { a: 1 }, "assignment", nil]
puts "defined syntax passed"
"##;

#[test]
fn a_defined_operand_answered_by_its_kind_is_not_evaluated() {
    let run = emit_and_run::empty_app().write("app/models/widget.rb", WIDGET).run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("defined syntax passed"), "{}", run.stdout);
}

/// `defined?([MISSING])` is `nil`, and `defined?(x = 1); x` reads a local only the operand declares: neither has a
/// constant answer to fold to.
#[test]
fn a_defined_operand_its_kind_does_not_decide_is_refused() {
    for (body, why) in [
        ("defined?([MISSING])", "`defined?` does not support this target yet"),
        ("defined?({ a: MISSING })", "`defined?` does not support this target yet"),
        ("defined?(x = 1)\n    x", "declares the local `x`"),
        ("[1].each { |x| x }\n    [defined?(x = 1), x]", "declares the local `x`"),
    ] {
        let widget = format!("class Widget\n  def self.answer\n    {body}\n  end\nend\n");
        let error = roundhouse::ingest::ingest_library_classes(widget.as_bytes(), "app/models/widget.rb").expect_err(body).to_string();
        assert!(error.contains(why), "{body}: {error}");
    }
}
