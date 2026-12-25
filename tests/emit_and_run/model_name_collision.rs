//! #1359: `FooBar` and `Foo_Bar` both underscore to `foo_bar`, the name of
//! the file a model is written to, and one was lost with no report. The Ruby
//! family writes both into that file; a target that can't refuses them. And
//! an abstract class whose name matches a table was given that table.

use roundhouse::build_target::BuildTarget;

use super::model_name_collision_app::{app, CHILD, FOO_BAR, SCRIPT};

#[test]
fn two_models_that_underscore_alike_are_both_emitted() {
    app(&[FOO_BAR, CHILD]).run_ruby(SCRIPT).assert_passes();
}

#[test]
fn unrelated_and_namespaced_models_that_underscore_alike_are_both_emitted() {
    let files = [
        FOO_BAR,
        ("app/models/foo_bar_two.rb", "class Foo_Bar < ApplicationRecord\n  def which = \"Foo_Bar\"\nend\n"),
        ("app/models/admin/foo_bar.rb", "module Admin\n  class FooBar < ApplicationRecord\n    self.table_name = \"foo_bars\"\n    def which = \"Admin::FooBar\"\n  end\nend\n"),
        ("app/models/admin/foo_bar_two.rb", "module Admin\n  class Foo_Bar < ApplicationRecord\n    self.table_name = \"foo_bars\"\n    def which = \"Admin::Foo_Bar\"\n  end\nend\n"),
    ];
    let script = "got = [FooBar, Foo_Bar, Admin::FooBar, Admin::Foo_Bar].map { |k| k.new.which }\nraise got.inspect unless got == %w[FooBar Foo_Bar Admin::FooBar Admin::Foo_Bar]\n";
    app(&files).run_ruby(script).assert_passes();
}

/// Elixir's file is the lowercased name, which other pairs share.
#[test]
fn a_target_that_writes_one_class_per_file_refuses_the_pair() {
    for target in [BuildTarget::Typescript, BuildTarget::Go, BuildTarget::Crystal, BuildTarget::Roda, BuildTarget::Elixir] {
        let other = if target == BuildTarget::Elixir { "Foobar" } else { "Foo_Bar" };
        let text = format!("class {other} < ApplicationRecord\n  self.table_name = \"foo_bars\"\nend\n");
        let (_, errors) = app(&[FOO_BAR, ("app/models/other.rb", &text)]).emit(target);
        let both = |e: &String| e.contains("model name not supported") && e.contains("`FooBar`") && e.contains(&format!("`{other}`"));
        assert!(errors.iter().any(both), "{}: {errors:?}", target.as_str());
        let (_, errors) = app(&[FOO_BAR]).emit(target);
        assert!(!errors.iter().any(|e| e.contains("model name")), "{}: {errors:?}", target.as_str());
    }
}

#[test]
fn a_model_and_a_plain_class_are_refused_where_one_would_be_lost() {
    let plain = ("app/models/plain.rb", "class Foo_Bar\n  def which = \"Foo_Bar\"\nend\n");
    let (_, errors) = app(&[FOO_BAR, plain]).emit(BuildTarget::Typescript);
    assert!(errors.iter().any(|e| e.contains("`FooBar` and `Foo_Bar` would both be written to `app/models/foo_bar.ts`")), "{errors:?}");
}

/// Rails: `FooBar.table_name` is nil and every query raises; a subclass is on
/// its own table, and a table the abstract class declares is its own.
#[test]
fn an_abstract_model_is_not_given_the_table_its_name_matches() {
    let raises = r##"%i[count all first delete_all column_names].each do |m|
  begin
    got = FooBar.public_send(m)
    got = got.to_a if m == :all
  rescue NotImplementedError, StandardError
    next
  end
  raise "#{m} answered #{got.inspect}"
end
begin
  FooBar.create(title: "x")
  raise "created"
rescue NotImplementedError
end
"##;
    let kid = ("app/models/article_kid.rb", "class ArticleKid < FooBar\n  self.table_name = \"foo_bars\"\nend\n");
    for body in [
        "class FooBar < ApplicationRecord\n  self.abstract_class = true\nend\n",
        "class FooBar < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
    ] {
        let script = format!("{raises}raise \"kid\" unless ArticleKid.create!(title: \"k\").title == \"k\" && ArticleKid.table_name == \"foo_bars\"\n");
        app(&[("app/models/foo_bar.rb", body), kid]).run_ruby(&script).assert_passes();
    }
    for declared in [
        "class FooBar < ApplicationRecord\n  self.abstract_class = true\n  self.table_name = \"foo_bars\"\nend\n",
        "class FooBar < ApplicationRecord\n  self.abstract_class = true\n  self.abstract_class = false\nend\n",
    ] {
        let script = "raise FooBar.table_name.inspect unless FooBar.table_name == \"foo_bars\"\nraise \"count\" unless FooBar.count == 0\n";
        app(&[("app/models/foo_bar.rb", declared)]).run_ruby(script).assert_passes();
    }
}
