//! #1359: two models whose names underscore alike (`FooBar`, `Foo_Bar`), one
//! the other's superclass, over one table. Shared by the Ruby lane and the
//! Spinel lane.

use super::emit_and_run;

/// real-blog with a `foo_bars` table (a `type` column for single-table
/// inheritance) and the given model files.
pub fn app(files: &[(&str, &str)]) -> emit_and_run::Overlay {
    let table = "  create_table \"foo_bars\" do |t|\n    t.string \"title\"\n    t.string \"type\"\n  end\n\n";
    let app = emit_and_run::real_blog().edit("db/schema.rb", "  add_foreign_key", &format!("{table}  add_foreign_key"));
    files.iter().fold(app, |app, (path, text)| app.write(path, text))
}

pub const FOO_BAR: (&str, &str) = ("app/models/foo_bar.rb", "class FooBar < ApplicationRecord\n  def which = \"FooBar\"\nend\n");

/// Read before its superclass's file.
pub const CHILD: (&str, &str) =
    ("app/models/a_foo_bar.rb", "class Foo_Bar < FooBar\n  def which = \"Foo_Bar < \" + super\nend\n");

/// Rails 8.1.4's answers, both classes declared.
pub const SCRIPT: &str = r#"got = [FooBar.new.which, Foo_Bar.new.which, FooBar.table_name, Foo_Bar.table_name]
raise got.inspect unless got == ["FooBar", "Foo_Bar < FooBar", "foo_bars", "foo_bars"]
FooBar.create!(title: "a")
Foo_Bar.create!(title: "b")
raise FooBar.count.to_s unless FooBar.count == 2
raise Foo_Bar.count.to_s unless Foo_Bar.count == 1
puts "model names passed"
"#;
