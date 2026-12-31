# SQLite reads with SeaORM

This standalone crate reproduces the SeaORM portion of the four-query pilot and the separate SQLx control experiment on Roundhouse issue 3642. It needs Rust with Cargo and a C compiler for bundled SQLite. No Roundhouse build, database service or credentials are required. The published run used rustc 1.98.1 on an arm64 Mac.

Run from the directory containing Cargo.toml.

```sh
cargo run --release --locked
cargo run --release --locked --example controls
```

The first command builds an in-memory table with 10,000 rows and an index on rank. It prints four lines of JSON for a primary-key hit, a miss and two chained filters returning 10 and 100 records. Each line contains the rows, calls per batch and seven batch averages in microseconds per call. The extra result checks in this package run before timing.

The controls command adds rotating ID lookups. Case numbers 0 to 4 mean hit, miss, 10 rows, 100 rows and rotating IDs. It runs the SeaORM builder, prebuilt SQL with the SeaORM decoder, SQLx with model decoding and a driver-only SQLx control. SQL and the SQLite version go to standard error. The last control omits model decoding and should not be compared as a complete ORM path.

Both drivers use a single connection, a current-thread Tokio runtime, and warm statement caches. Time starts after seed data, verification and warm-up. To compute the median of 21 batch averages, combine the seven samples from each of three independent process runs. The optional helper below runs both commands three times and summarizes the results using the Python standard library.

```sh
python3 summarize.py
```

The broader 77-case experiment uses a separate Ruby and Rust prototype. This crate does not implement that suite.
