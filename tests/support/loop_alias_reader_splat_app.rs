//! A `class_eval` loop string whose `alias_method` is followed by an `attr_reader` splat of a constant the string
//! assigns (#2426). The answers are Ruby's.

use super::emit_and_run;

fn module(name: &str, string: &str) -> String {
    format!("module {name}\n  extend ActiveSupport::Concern\n\n  def seed\n    \"seed\"\n  end\n\n  %w[x].each {{ |m| class_eval \"{string}\" }}\nend\n\nclass {name}Holder\n  include {name}\nend\n")
}

/// The splat names another method, the alias's own, and (in the last) the alias's only from a write below it.
pub fn app() -> emit_and_run::Overlay {
    let before = r#"def label\n  \"before\"\nend\nalias_method :label, :seed\n"#;
    emit_and_run::real_blog()
        .write("app/models/splat_other.rb", &module("SplatOther", &format!(r"READERS = [:other]\n{before}attr_reader *READERS")))
        .write("app/models/splat_same.rb", &module("SplatSame", &format!(r"READERS = [:other, :label].freeze\n{before}attr_reader *READERS")))
        .write("app/models/splat_writer.rb", &module("SplatWriter", &format!(r"NAMES = [:label]\n{before}attr_writer *NAMES")))
        .write("app/models/splat_mixed.rb", &module("SplatMixed", &format!(r"NAMES = [:other]\n{before}attr_accessor :more, *NAMES")))
}

pub const ASSERTIONS: &str = r##"got = [SplatOtherHolder, SplatSameHolder, SplatWriterHolder, SplatMixedHolder].map { |c| c.new.label }
raise got.inspect unless got == ["seed", nil, "seed", "seed"]
raise "other" unless SplatOtherHolder.new.other.nil? && SplatMixedHolder.new.more.nil?
puts "reader splat passed"
"##;
