//! #2426: an `attr_reader` splat of a constant that names other methods leaves a loop string's alias copy standing.
//! The native half is `spinel_toolchain::loop_alias_reader_splat`.

use super::loop_alias_reader_splat_app as contract;

#[test]
fn a_reader_splat_replaces_a_loops_alias_only_by_name() {
    let run = contract::app().run_ruby(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("reader splat passed"), "{}", run.stdout);
}
