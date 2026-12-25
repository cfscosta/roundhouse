//! A concern whose `class_eval` loop writes an `included do` with an `alias_method` (#2420), included by a plain
//! class. The answers are Ruby's with ActiveSupport 8.1.4.

use super::emit_and_run;

pub const LABELED: &str = r##"module Labeled
  extend ActiveSupport::Concern

  def value
    "loop real"
  end

  %w[x].each { |m| class_eval "included do\n  alias_method :label, :value\nend" }
end
"##;

/// ActiveSupport keeps the first element's block and ignores the second's.
pub const FIRST_ONLY: &str = r##"module FirstOnly
  extend ActiveSupport::Concern

  def value
    "first"
  end

  %w[a b].each { |m| class_eval "included do\n  def own_#{m}\n    :#{m}\n  end\n  alias_method :label_#{m}, :value\nend" }
end
"##;

/// The alias copies the hook's own `def` above it, not the module's.
pub const HOOK_DEF: &str = r##"module HookDef
  extend ActiveSupport::Concern

  def value
    "module"
  end

  %w[x].each { |m| class_eval "included do\n  def seen\n    1\n  end\n  def other\n    \"hook\"\n  end\n  alias_method :label, :other\nend" }
end
"##;

pub const INCLUDERS: &str = r##"class LoopPlain
  include Labeled
end

class LoopFirst
  include FirstOnly
end

class LoopHookDef
  include HookDef
end
"##;

pub const ASSERTIONS: &str = r##"first = LoopFirst.new
got = [LoopPlain.new.label, first.label_a, first.own_a, first.respond_to?(:label_b), first.respond_to?(:own_b), LoopHookDef.new.label, LoopHookDef.new.value]
raise got.inspect unless got == ["loop real", "first", :a, false, false, "hook", "module"]
puts "loop hook alias passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/concerns/labeled.rb", LABELED)
        .write("app/models/concerns/first_only.rb", FIRST_ONLY)
        .write("app/models/concerns/hook_def.rb", HOOK_DEF)
        .write("app/models/loop_plain.rb", INCLUDERS)
}
