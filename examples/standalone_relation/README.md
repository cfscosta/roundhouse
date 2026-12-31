# A standalone Ruby Relation in Rust

Run `cargo test --test rust_library_imports --test rust_standalone_relation`.
Set `ROUNDHOUSE_REQUIRE_PREREQUISITES=1` to require Ruby and the sqlite3 command.

| Case | Expected result |
| --- | --- |
| Imported `Source[T]` with a typed read, no methods, metadata only, a field or a singleton method | Identical Rust that compiles and runs with the host's `Source<T>` |
| Reopened class or local class repeated in the contract | Preserve the original type parameters |
| Conflicting arities or a generic short name shared by different classes | Reject the import before emitting Rust |
| External `Source[out T]`, `Source[in T]`, `Source[T = String]` or `Source[T < Array[String]]` | Reject the import and name the class |
| Local class with erased type parameters repeated in the contract | Keep the same Rust as local emission |
| Recording adapter | No query before the first read |
| Opt-in Rails model with a table override and nullable columns | Lazy reads, typed `first` and `to_a`, correct SQLite hydration |
| Default scope on the model or base, keyless table, non-integer key or custom `where` | Leave the call on its existing path |
| Hash predicate, missing bind or unsupported terminal beside a valid read | Reject the unsupported call |
| SQLite with normal and reversed unordered scans | Same statements as Ruby, same rows, cache retains the order it loaded |

To inspect just the library, run `cargo run --example standalone_relation`.
The host in [driver.rs](driver.rs) supplies the descriptor, integer escaping,
identifier quoting and a reader for a fixed five-column fixture. The demo uses
the SQLite command with controlled input and delimiter-free text.

The example specializes the checked-in Ruby class for one unscoped model.
It reads the normal sidecar, the public read contract and [the read signatures](../../runtime/contracts/active_record_read.rbs)
in order. The last file narrows the predicate to a trusted SQL string and
positional integers. The Ruby methods still handle substitution, chaining,
query construction and caching.

```ruby
rows = ActiveRecord::Relation.new(Article, false)
rows.where("id = ?", 7).where("rank >= ? AND rank < ?", -1, 1).first
```

## Opt into model calls

Use the regular compiler with a fresh output directory.

```sh
roundhouse --target rust --with-ar-shared-runtime -o out/rust RAILS_APP
```

Eligible reads still compile to SQL by default. Rust links the shared
library only when it binds a remaining read. Add `--query-optimization=off`
to exercise the runtime without SQL optimization. Unsupported queries
retain the regular diagnostics, even if another read in that model succeeds.
Targets without this integration behave as before.

```ruby
class Article < ApplicationRecord
  def self.featured
    Article.where("published = ?", 1).where("rank >= ?", 2).first
  end
end
```

The generated method calls the public API. The model supplies the table,
projection and statement reader through its existing generated methods.

```rust
pub fn featured() -> Option<Article> {
    Article::r#where("published = ?", vec![1_i64]).r#where("rank >= ?", vec![2_i64]).first()
}
```

Run `cargo test --test rust_standalone_relation -- --include-ignored`
to build and execute the generated project against in-memory SQLite.

## Known limitations

The binding covers direct reads in a model method on the same top-level
model. Start with the explicit model constant, chain one or more `where`
calls and finish with `first` or `to_a`. Use trusted literal conditions
with one integer per `?`. Hash conditions, scopes, associations and
passing relations between methods are outside this example. Use a single
integer `id` key, no default scope and the usual `primary_abstract_class`
declaration on `ApplicationRecord < ActiveRecord::Base` when that file is present.
When a concern produces multiple dynamic reads at the same source location,
the compiler keeps the original diagnostics for those reads.

External Rust classes can declare invariant parameters such as `Source[T]`
and simple upper bounds such as `ModelDescriptor[M < Base]`. The emitter
rejects variance, default type arguments and complex bounds on imports
because dropping the arguments would produce invalid Rust. Reopening the
class cannot remove this restriction. Locally emitted classes keep their
existing type erasure behavior.

The example explicitly selects methods and folds branches for this fixture.
It assumes a plain model with no STI, default scope, associations or custom
projection. The Rust constructor fixes the second argument to false. Only
`where`, `first` and `to_a` are exercised as public operations. Ruby TracePoint
checks the method list against the actual read. The test compares statements
and checks row values, lazy construction, cache reuse and a fresh read.

The original Ruby runtime rereads on a second `first` if `to_a` has not loaded
the relation. Rails 8.0.4 memoizes that call. The example preserves the Ruby
runtime's behavior. The flag leaves this behavior unchanged.

On an unloaded relation without an explicit order, the Ruby runtime and
generated Rust both use `LIMIT 1` for `first`. If multiple rows match,
adding an index can change which row is returned. Rails 8.0.4 orders
by primary key for this model.
