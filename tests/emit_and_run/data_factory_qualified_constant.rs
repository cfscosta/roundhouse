//! `Selection::LEVELS = %w[…].freeze` below the module's own
//! `Selection = Data.define(…) do … end` is a constant of that class. It
//! read as a second opening of the class, and the factory was refused
//! ("no class reopening or subclassing"). A Ruby gem's `ModelSelection`
//! did this.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

const KIT: &str = r#"module Kit
  Selection = Data.define(:model, :level) do
    def initialize(model:, level: "off")
      super
    end

    def known? = Selection::LEVELS.include?(level)
  end

  Selection::LEVELS = %w[off low high].freeze
  Selection::LIMIT = 3
end
"#;

const ASSERTIONS: &str = r#"got = [Kit::Selection.new(model: "a").known?, Kit::Selection.new(model: "a", level: "x").known?, Kit::Selection::LEVELS, Kit::Selection::LIMIT]
raise got.inspect unless got == [true, false, ["off", "low", "high"], 3]
raise "thawed" unless Kit::Selection::LEVELS.frozen?
raise "on the owner" if Kit.const_defined?(:LEVELS, false)
puts "qualified constant passed"
"#;

#[test]
fn a_qualified_constant_below_a_data_factory_is_the_factory_s() {
    emit_and_run::real_blog().write("app/lib/kit.rb", KIT).run_ruby(ASSERTIONS).assert_passes();
}

/// A computed value may run code between the two writes, and a name
/// written twice is a redefinition: both stay reported.
#[test]
fn other_qualified_writes_stay_reported() {
    for write in ["Selection::NONE = Selection.new(model: 1)", "Selection::N = 1\n  Selection::N = 2", "BEFORE = Selection.const_defined?(:N, false)\n  Selection::N = 1"] {
        let source = format!("module Kit\n  Selection = Data.define(:model) do\n    def shown = model.to_s\n  end\n  {write}\nend\n");
        let (_, errors) = emit_and_run::real_blog().write("app/lib/kit.rb", &source).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("Data.define")), "{write}: {errors:#?}");
    }
}

/// `Selection` in `Outer::Inner` names the inner class: the outer one,
/// which the same path could name, gets nothing.
#[test]
fn a_qualified_write_goes_to_the_innermost_factory_alone() {
    let factory = "Selection = Data.define(:a) do\n    def shown = a\n  end\n";
    let source = format!("module Outer\n  {factory}  module Inner\n  {factory}  Selection::LIMIT = 3\n  end\nend\n");
    let classes = roundhouse::ingest::ingest_library_classes(source.as_bytes(), "outer.rb").unwrap();
    let holders: Vec<&str> = classes.iter()
        .filter(|c| c.origin.is_some() && c.constants.iter().any(|(n, _)| n.as_str() == "LIMIT"))
        .map(|c| c.name.0.as_str()).collect();
    assert_eq!(holders, ["Outer::Inner::Selection"]);
}
