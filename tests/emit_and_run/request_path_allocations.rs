//! Work the CRuby request path did per call that the answer does not need:
//! each test counts the objects one call allocates on the emitted tree and
//! checks that the answer is the shared body's (or Rails') for every shape
//! the call meets.

use super::emit_and_run;

/// The counting helper every script below starts with: objects per call,
/// the loop's own taken out, rounded so one object of the GC's own in a
/// thousand calls does not read as the method's.
const PER_CALL: &str = r#"
def per_call
  GC.disable
  before = GC.stat(:total_allocated_objects)
  1000.times { yield }
  after = GC.stat(:total_allocated_objects)
  GC.enable
  (after - before) / 1000.0
end
EMPTY = per_call {}
def objects(&block) = (per_call(&block) - EMPTY).round(2)
"#;

fn run(script: &str) {
    emit_and_run::real_blog().run_ruby(&format!("{PER_CALL}\n{script}\nputs \"ok\"\n")).assert_passes();
}

/// `SqliteAdapter.quote_column_name` is one String for an identifier with
/// no `"` inside, a Symbol's included, and the shared body's text and
/// encoding for every name.
#[test]
fn a_column_name_is_quoted_in_one_string() {
    run(r##"
# The shared body: the overlay's super, or the method itself where nothing overlays it.
quote = SqliteAdapter.method(:quote_column_name)
shared = quote.super_method || quote
names = [:title, "title", "articles", :"weird name", "a\"b", "\"", "", "héllo", "caf\xE9".dup.force_encoding("ISO-8859-1"), 42, nil]
names.each do |name|
  got = SqliteAdapter.quote_column_name(name)
  want = shared.call(name)
  raise "#{name.inspect}: #{got.inspect} #{got.encoding}, the shared body #{want.inspect} #{want.encoding}" unless got == want && got.encoding == want.encoding && !got.frozen?
end
symbol = :title
string = "title"
n = objects { SqliteAdapter.quote_column_name(symbol) }
raise "quoting the Symbol :title allocates #{n} objects, want 1" unless n == 1
n = objects { SqliteAdapter.quote_column_name(string) }
raise "quoting \"title\" allocates #{n} objects, want 1" unless n == 1
"##);
}
