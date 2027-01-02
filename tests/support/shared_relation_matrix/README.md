# Active Record Relation examples

Run the Rails reference on its own with `cargo test --test shared_relation_matrix`.
It uses the repository's Rails oracle and SQLite (see `../rails_oracle.rb`).
The 78 synthetic applications include 216 calls. Each case has a fresh model
namespace and database. Each call starts with the same seed data and a new
Article receiver with ID 1. Expected records use class and primary key. Arrays
preserve order and duplicates. The test exercises model methods and services.
Controller source is compiler input only.

## Comparing the shared Rust binding

Run the full comparison with `cargo test --test shared_relation_matrix shared_rust_queries -- --ignored`.
It requires the Rails oracle, Cargo and SQLite. The Rust test is opt-in because it
builds 77 generated applications twice. To keep a per-case JSON report, run

```sh
cargo build --bin roundhouse
ruby tests/support/shared_relation_matrix/rust.rb target/debug/roundhouse > results.json
```

The driver first checks the recorded answers against Rails and captures the SQL
operations for each call. It emits each app with `--with-ar-shared-runtime` and
runs the generated public method once per input with optimization off and again
with the default optimization setting. Each build uses a fresh app directory
and shares only Cargo dependencies. The driver checks that the query reaches
the shared binding, then compares values and the sequence of SQL operations.
Empty relations may legitimately issue no SQL. The comparison does not require
identical SQL text.

Only `pluck-dynamic` expects a specific `dynamic_pluck` diagnostic in both
modes. Its runtime column has no fixed Rust result type. Rails executes both
inputs. Any other rejection, ordinary path, failed build or mismatch fails
the comparison.

## Comparing the shared Kotlin binding

Use the same fixtures, Rails oracle and SQL operation checks with a JDK and
Gradle. The Kotlin run compiles the entire emitted application in each mode,
including controllers. It executes the public model methods against SQLite
through JDBC. A dynamic projection expects the Kotlin dynamic_pluck diagnostic.

    cargo test --test shared_relation_matrix shared_kotlin_queries -- --ignored

For a JSON report, run the driver directly after building the CLI.

    ruby tests/support/shared_relation_matrix/kotlin.rb target/debug/roundhouse > kotlin.json

To reuse already installed dependencies, put kotlinc on PATH and set
KOTLIN_MATRIX_CLASSPATH to the absolute classpath of the generated app's
dependency jars (including kotlin-stdlib and sqlite-jdbc). Omit the application
jar itself. In this mode kotlinc compiles each freshly generated source tree
and the driver directly, without invoking Gradle.

This driver also exercises the seven applications in `regressions.jsonl`
against Rails. They cover a fresh lookup after a preload, failed non-bang
creation, a model named `Relation`, an overflowing integer bind, numeric
conversion to integers and text, and a fluent service stored in a local. Run
`ruby tests/support/shared_relation_matrix/oracle.rb --extended` to check
the additional examples alongside the original 78.

The standalone Kotlin SQLite test also binds a numeric `1e23` through
`to_s` and distinguishes it from the string `"1e23"`. Run it on Java 17
to exercise the older JVM decimal formatting behavior.
