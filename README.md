# SQLite benchmarks for the shared Active Record proposal

[Proposal 3642](https://github.com/roundhouse-rb/roundhouse/issues/3642) · [Benchmark report](roundhouse-relation-benchmarks.pdf) · [Rails and Rust code](queries.md) · [77-case index](matrix.csv) · [Samples and SQL traces](roundhouse-benchmark-data.zip)

## Four reads on the Rust draft

[Draft 3665 at 3761fa939b](https://github.com/roundhouse-rb/roundhouse/pull/3665/commits/3761fa939b330cf59de767db2e4b78a91f4b8277) supports a small subset of model reads. This experiment measured complete SELECTs including model hydration from 10,000 rows. The comparison uses in-memory SQLite, a held connection and fixed inputs. Numbers are median microseconds per call.

| Implementation | Hit, 1 row | Miss, 0 rows | Filter, 10 rows | Filter, 100 rows |
|---|---:|---:|---:|---:|
| Rust shared Ruby Relation | 2.84 | 2.25 | 11.04 | 67.10 |
| Roundhouse optimized SQL | 0.74 | 0.26 | 6.01 | 51.80 |
| Native Rust prototype | 2.25 | 1.76 | 8.17 | 54.70 |
| Handwritten rusqlite | 0.39 | 0.22 | 2.66 | 21.92 |
| Diesel 2.4.1 | 0.62 | 0.33 | 3.68 | 30.53 |
| SeaORM 1.1.20 | 9.35 | 8.07 | 21.75 | 116.91 |
| Rails Active Record 8.0.4 | 42.26 | 34.11 | 65.73 | 211.66 |

The optimizer used equivalent literal Hash filters. The shared runtime used string conditions with integer binds. The generated SQL includes the integer values. In a separate control, rotating through 1,024 IDs increased the shared runtime median from 2.81 to 6.93 µs. SeaORM used bound parameters and went from 9.27 to 9.42 µs. These are warm single-caller measurements. The drivers and bundled SQLite versions differ.

## Run the SeaORM comparison

The [small Rust project](seaorm-benchmark/) includes its schema, seed data, dependency lockfile, correctness checks and SQLx controls. No Roundhouse build is required.

```sh
git clone --depth 1 --single-branch --branch benchmarks/relation-sqlite-3642 https://github.com/cfscosta/roundhouse.git relation-sqlite
cd relation-sqlite/seaorm-benchmark
cargo run --release --locked
cargo run --release --locked --example controls
```

## 77 cases on the broader prototype

This is a distinct experiment on a development prototype with smaller fixtures. The [case pages](queries.md) show each Rails method followed by its generated Rust equivalent or the diagnostic. All 77 ran on Active Record 8.1.4, 76 ran with the shared Rust prototype and 14 ran with its handwritten Rust provider. The model source was byte-identical across the two providers for those 14 cases. The timings cover model calls, including any multiple statements and short circuits. Results are preliminary. The 77 cases are not a support claim for the draft, and build timings remain separate.
