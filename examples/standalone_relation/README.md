# A standalone Ruby Relation in Rust

Run `cargo test --test rust_library_imports --test rust_standalone_relation`.
Set `ROUNDHOUSE_REQUIRE_PREREQUISITES=1` to require Ruby and the sqlite3 command for that run.

Run `cargo test --test rust_standalone_relation -- --ignored` for the Cargo-backed
examples. The scalar hash example always requires the `sqlite3` command and a
local Cargo cache with `serde_json` and its dependencies for offline builds.

| Case | Expected result |
| --- | --- |
| Imported `Source[T]` with a typed read, no methods, metadata only, a field or a singleton method | Identical Rust that compiles and runs with the host's `Source<T>` |
| Reopened class or local class repeated in the contract | Preserve the original type parameters |
| Conflicting arities or a generic short name shared by different classes | Reject the import before emitting Rust |
| External `Source[out T]`, `Source[in T]`, `Source[T = String]` or `Source[T < Array[String]]` | Reject the import and name the class |
| Local class with erased type parameters repeated in the contract | Keep the same Rust as local emission |
| Recording adapter | No query before the first read |
| SQLite with normal and reversed unordered scans | Same statements as Ruby, same rows, cache retains the order it loaded |

To inspect just the library, run `cargo run --example standalone_relation`.
The host in [driver.rs](driver.rs) supplies the descriptor, integer escaping,
identifier quoting and a reader for a fixed five-column fixture. The demo uses
the SQLite command with controlled input and delimiter-free text.

The example specializes the checked-in Ruby class for one unscoped model.
It reads the normal sidecar, the public read contract and [the string read signatures](../../runtime/contracts/active_record_read.rbs)
in order. The last file narrows the predicate to a trusted SQL string and
positional integers. The Ruby methods still handle substitution, chaining,
query construction and caching.

```ruby
rows = ActiveRecord::Relation.new(Article, false)
rows.where("id = ?", 7).where("rank >= ? AND rank < ?", -1, 1).first
```

## Known limitations

External Rust classes can declare invariant parameters such as `Source[T]`
and simple upper bounds such as `ModelDescriptor[M < Base]`. The emitter
rejects variance, default type arguments and complex bounds on imports
because dropping the arguments would produce invalid Rust. Reopening the
class cannot remove this restriction. Locally emitted classes keep their
existing type erasure behavior.

The example explicitly selects methods and folds branches for this fixture.
It assumes a plain model with no STI, default scope, associations or custom
projection. The Rust constructor fixes the second argument to false. In the original example
`where`, `first` and `to_a` are exercised as public operations. Ruby TracePoint
checks the method list against the actual read. The test compares statements
and checks row values, lazy construction, cache reuse and a fresh read.

The original Ruby runtime rereads on a second `first` if `to_a` has not loaded
the relation. Rails 8.0.4 memoizes that call. The example preserves the Ruby
runtime's behavior. It does not enable this path for generated applications.


## Flat hash reads

The separate [hash driver](hash_driver.rs) calls the same Ruby `where` and
`not` bodies compiled with the [hash signatures](../../runtime/contracts/active_record_hash_read.rbs).
It exercises equality, nulls, quoted strings, multiple columns under one
negation, chaining, and reuse of the original relation. Ruby still owns
the SQL predicates. The host escapes scalars and supplies a SQLite reader.

The caller supplies flat, schema-checked column names and matching integer,
boolean, string or nil values, or flat lists of those values. An empty
positive list marks the relation empty so a read can skip SQLite.
A negated empty list does not set that flag. This closed read excludes aliases, casts, codecs, enums,
associations, nested lists, ranges and writes. The example checks the
selected operations and does not change application emission.

## Binding Ruby calls from RBS

The [public contract](../../runtime/contracts/active_record.rbs) marks the
instance methods that a typed provider may expose. For example, an empty
`where` followed by `not(id: id)` maps to the `where_not` form. An ordinary
`where(id: id)` uses the hash form and `where("id = ?", id)` uses the
`where_sql` form with a list of integer or string binds.

[RelationApi](../../src/lower/relation_api.rs) prepares a copy of the
analyzed code when requested. A provider can inspect each link before
deciding whether to execute the method.

```ruby
rows = Article.where(published: true)  # ActiveRecord::Relation[Article]
rows = rows.where.not(id: id) if id   # ActiveRecord::Relation[Article]
rows.first                            # Article?
```

This step preserves lazy receivers and checks the public call shape.
The provider still has to validate columns and argument types and supply
the corresponding implementation. Application emission and existing
diagnostics are unchanged. See [the flow tests](../../tests/relation_flow.rs).

## Ordered reads and scalar results

The [window signatures](../../runtime/contracts/active_record_window.rbs)
narrow the standalone hash example to integer limits and offsets, integer
or string positional binds, blockless count, and zero-argument existence
checks. The public signatures still describe the wider Ruby methods.

```ruby
rows = Article.where(published: true)  # ActiveRecord::Relation[Article]
page = rows.order(id: :desc).limit(3).offset(1)
page.second                           # Article?
page.count                            # Integer
rows.exists?                          # bool
```

The binder accepts a single symbol or a one-entry symbol hash with an
ascending or descending direction. The SQLite example uses the primary
key and the Ruby methods `key_order` and `order_sql`. The library also
compiles `take`, `second`, and `last`. The binder recognizes `find_by`
with a symbol-keyed predicate. Linking it to a model is provider work.

The scalar adapter reads the single column used by counts and existence
probes. It does not hydrate records. The example excludes grouped and
distinct calculations, array or named SQL binds, blocks, and unchecked
dynamic parameters. A zero limit short-circuits the existence probe.

## Combining reads

The hash driver also exercises the Ruby methods for combining same-model
relations, grouping before a projection and reading ungrouped integer
aggregates. Combining two filtered relations leaves both inputs reusable.

```ruby
live = Entry.where(published: true)     # ActiveRecord::Relation[Entry]
rows = live.or(Entry.where(id: 7))     # ActiveRecord::Relation[Entry]
rows.minimum(:rank)                    # Integer?
rows.maximum(:rank)                    # Integer?
```

The integer overloads require a stored column on a plain model. An empty
set gives zero for the sum and nil for both extrema. Grouped calculations
return different shapes in Rails. This binding allows grouping and a
bound HAVING clause only on a direct path to a literal projection.

```ruby
ids = Entry.where(rank: 0).select(:id) # ActiveRecord::Relation[Entry]
Entry.where.not(id: ids).to_a          # Array[Entry]
```

For this predicate the [subquery signatures](../../runtime/contracts/active_record_subquery.rbs)
compile the same hash methods with a projected relation as their operand.
The host wraps the single-column SQL returned by the Ruby
`to_subquery_sql` method. The inner read does not load records. The
private projection helpers cannot be used to hydrate partial rows through
the host API. The caller must validate the column and model before using
this overload. The example does not enable it for CLI-generated apps.

## Standalone writes

`emit_write_relation_library()` extends the hash reader. Compile it with
the same read host and the following hooks, as in [write_driver.rs](write_driver.rs).

* `Relation<M>::ids(&self) -> Vec<i64>` reads the current page of primary
  keys. Execute `self.pluck_projection_sql(vec![self.key_sql()])` on
  the same database. Keep all filters, the ascending integer key order,
  the cursor and the limit. Returning a cached list of all keys can
  skip rows or repeat a page.
* The adapter's `execute_ddl` executes a statement and `changes` returns
  its affected row count on that same connection.
* The model descriptor supplies `table_name`, `_written_sql` for validated
  scalar values, `_lock_column` and `_lock_bump_sql`. The example has no
  optimistic locking column.

The SQLite test compiles these two host files with the generated library.
It checks reusing a loaded relation after updates and deletes, and batches
whose updates remove rows from the filter.

## Collection loads and scoped creation

`emit_collection_relation_library(false)` adds `includes` and `preload` to
the standalone write library. The caller must pass one literal collection
name per call. The binding checks both edges of a through collection and
requires unscoped `has_many` associations with integer keys. Filters and
ordering refer only to the owners. Joining an included table, nested
hashes and dynamic names fall outside this contract.

The host's `preload_associations` returns the same owners in the same order
with the requested association caches populated. The Ruby method checks
for an empty page and caches the result. The [collection test](collection_driver.rs)
checks that loading a page leaves its sibling unchanged.

Passing `true` also compiles blockless `first_or_create()`. The caller must
limit creation to scalar equalities on physical columns of the current
model. An association host must supply the owner key and check persistence
before building a child on a miss. The descriptor builds a record from
the scope attributes and returns the saved value from `persist` so that
the caller sees its generated key. The [creation test](creation_driver.rs)
exercises an insert followed by a lookup. It uses a fixed SQLite model
without callbacks or validation failures. These standalone contracts
do not enable an application target.
