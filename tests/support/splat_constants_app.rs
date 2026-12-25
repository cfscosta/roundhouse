//! Constants a class body writes by a multiple assignment with a splat or a group: the answers are CRuby 4.0.9's.

use super::emit_and_run;

const KINDS: &str = r#"module WidgetKinds
  ALL = ["round", "square", "flat"]
  DEFAULT, *OTHERS = ALL
  FIRST, *REST = ["x", "y", "z"]
  *HEAD, LAST = ALL
  SHORT_A, *SHORT_B, SHORT_C, SHORT_D = ["one", "two"]
  WIDE_A, *WIDE_B, WIDE_C, WIDE_D, WIDE_E = ALL
  TOP, (LEFT, *INNER), BOTTOM = "t", ["l", "i", "j"], "b"
  ONLY, = ALL
  OPENING, *, CLOSING = ALL

  def self.describe
    [DEFAULT, OTHERS, FIRST, REST, HEAD, LAST]
  end

  def self.short
    [SHORT_A, SHORT_B, SHORT_C, SHORT_D, WIDE_A, WIDE_B, WIDE_C, WIDE_D, WIDE_E]
  end

  def self.grouped
    [TOP, LEFT, INNER, BOTTOM, ONLY, OPENING, CLOSING]
  end
end
"#;

pub const ASSERTIONS: &str = r#"raise WidgetKinds.describe.inspect unless WidgetKinds.describe == ["round", ["square", "flat"], "x", ["y", "z"], ["round", "square"], "flat"]
raise WidgetKinds.short.inspect unless WidgetKinds.short == ["one", [], "two", nil, "round", [], "square", "flat", nil]
raise WidgetKinds.grouped.inspect unless WidgetKinds.grouped == ["t", "l", ["i", "j"], "b", "round", "round", "flat"]
puts "splat constants passed"
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/widget_kinds.rb", KINDS)
}
