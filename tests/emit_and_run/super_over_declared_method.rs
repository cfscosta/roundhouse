//! `super(x) + 1` over a method declared in RBS (#2711): `super` typed as the declared signature itself,
//! `^(Integer) -> Integer`, so the sum was refused.

use super::emit_and_run;

const PARENT: &str = r#"module FzParent
  def fz(a0) = a0 * 2
  def words(a0) = "w" * a0
end

module FzInc
  def inc(a0) = a0 * 3
end

class FzBase
  def self.make(a0) = a0 + 1
  def fn = ->(x) { x + 1 }
end

class FzMid < FzBase
end

class FzKid < FzMid
  include FzInc

  def self.make(a0) = super(a0) * 2
  def inc(a0) = super - 1
  def fn = super.call(3)
end
"#;

const SIG: &str = r#"module FzParent
  def fz: (Integer a0) -> Integer
  def words: (Integer a0) -> String
end

module FzInc
  def inc: (Integer a0) -> Integer
end

class FzBase
  def self.make: (Integer a0) -> Integer
end

class Article
  extend FzParent
  def self.fz: (Integer a0) -> Integer
end
"#;

fn app(methods: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/fz_parent.rb", PARENT)
        .write("sig/fz.rbs", SIG)
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &format!("class Article < ApplicationRecord\n  extend FzParent\n\n{methods}\n"))
}

#[test]
fn super_answers_what_the_declared_method_returns() {
    app("  def self.fz(a0) = super(a0) + 1\n  def self.words(a0) = super + \"!\"\n")
        .run_ruby(
            r#"kid = FzKid.new
got = [Article.fz(3), Article.words(2), FzKid.make(3), kid.inc(2), kid.fn]
raise "super: #{got.inspect}" unless got == [7, "ww!", 8, 5, 4]
"#,
        )
        .assert_passes();
}

/// A sum of what `super` returns and another class is still refused, and named by the returned type.
#[test]
fn a_wrong_operand_beside_super_is_still_refused() {
    let (_emitted, errors) = app("  def self.fz(a0) = super(a0) + \"x\"\n").emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("incompatible operand types: Integer + String")), "{errors:#?}");
}
