//! A method defined twice below one `private` is the same private method
//! replaced: each `def` takes the visibility in effect where it is, so the
//! two agree and the later body wins. A Ruby gem's 4,000-line class did this
//! (two `parse_time`s), and ingest left the whole file out of the emitted app.

use super::emit_and_run;

const STAMP: &str = r#"class Stamp
  def read(value) = parse(value)

  private

  def parse(value)
    value.to_s
  end

  def parse(value)
    value.to_s.upcase
  end
end
"#;

#[test]
fn a_redefined_private_method_is_private_and_the_later_one() {
    emit_and_run::real_blog()
        .write("app/models/stamp.rb", STAMP)
        .run_ruby(
            "s = Stamp.new\nraise s.read(\"ab\").inspect unless s.read(\"ab\") == \"AB\"\nraise \"public\" if Stamp.public_method_defined?(:parse)\nraise \"gone\" unless Stamp.private_method_defined?(:parse)\nbegin\n  s.parse(\"x\")\n  raise \"called\"\nrescue NoMethodError\nend\nputs \"redefined private passed\"\n",
        )
        .assert_passes();
}

/// A redefinition under a different visibility is still reported.
#[test]
fn a_redefinition_under_another_visibility_is_reported() {
    let source = "class Stamp\n  def parse(v) = v\n\n  private\n\n  def parse(v) = v.to_s\nend\n";
    let error = roundhouse::ingest::ingest_library_class(source.as_bytes(), "stamp.rb").unwrap_err();
    assert!(format!("{error:?}").contains("ambiguous visibility for redefined method `parse`"), "{error:?}");
}

/// `module_function :parse` copies the first body, and Ruby's `Stamp.parse`
/// keeps it past a later `def`. Emitting both would replace the copy.
#[test]
fn a_redefinition_after_a_named_module_function_is_reported() {
    let source = "module Stamp\n  private\n\n  def parse = \"first\"\n  module_function :parse\n\n  def parse = \"second\"\nend\n";
    let error = roundhouse::ingest::ingest_library_classes(source.as_bytes(), "stamp.rb").unwrap_err();
    assert!(format!("{error:?}").contains("ambiguous visibility for redefined method `parse`"), "{error:?}");
}
