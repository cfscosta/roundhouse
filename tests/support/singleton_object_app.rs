//! `Missing = Object.new.tap do |missing| def missing.to_s … end end.freeze` (#2528), dry-core's `Undefined`. The
//! answers are Ruby's.

use super::emit_and_run;

/// The issue's file, and the module that includes it.
pub const SENTINEL: &str = r##"module Sentinel
  EMPTY = [].freeze

  Missing = ::Object.new.tap do |missing|
    def missing.to_s
      "Missing"
    end
  end.freeze

  def self.label
    Missing.to_s
  end
end
"##;

pub const WIDGET_NOTE: &str = r##"class WidgetNote
  include Sentinel

  def self.empty_size
    EMPTY.size
  end
end
"##;

/// A `def` that reads the module's constant, one that takes `self` as a default and yields, no `freeze`, a statement
/// after the `def`s, and a module that has a `BlankObject` of its own.
pub const FORMS: &str = r##"module Undef
  LIMIT = 3

  Undefined = ::Object.new.tap do |undefined|
    def undefined.to_s
      "Undefined#{LIMIT}"
    end

    def undefined.inspect = "Undefined"

    def undefined.count = [Array.new(LIMIT).size, BlankObject.new.to_s, Undefined.to_s]

    def undefined.default(x, y = self)
      if equal?(x)
        if equal?(y)
          yield
        else
          y
        end
      else
        x
      end
    end
  end.freeze

  class BlankObject
    def to_s = "own"
  end

  Blank = Object.new.tap do |blank|
    def blank.to_s = "blank"
    blank.freeze
  end

  def self.report
    [Undefined.to_s, Undefined.inspect, Undefined.default(1), Undefined.default(Undefined, 2), Undefined.default(Undefined) { 7 },
     Undefined.frozen?, Blank.to_s, Blank.frozen?, BlankObject.new.to_s, *Undefined.count]
  end
end
"##;

pub const ASSERTIONS: &str = r##"got = [Sentinel.label, WidgetNote.empty_size, Undef.report]
raise got.inspect unless got == ["Missing", 0, ["Undefined3", "Undefined", 1, 2, 7, true, "blank", true, "own", 3, "own", "Undefined3"]]
puts "singleton object passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/sentinel.rb", SENTINEL)
        .write("app/models/widget_note.rb", WIDGET_NOTE)
        .write("app/models/undef.rb", FORMS)
}
