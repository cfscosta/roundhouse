//! The Spinel lane of `emit_and_run::json_held_values`.

use super::json_held_values_app::*;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn json_values_changed_in_place_are_saved_on_spinel() {
    let run = app(false).run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

/// `store :prefs, coder: JSON` reads its Hash by a Symbol, as Rails' indifferent coder does. The run is under the
/// emitted signatures, as the shipped Makefile compiles it: `load_store` answers the indifferent Hash, which a
/// signature declaring a plain `Hash` contradicts.
#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_json_store_reads_by_a_symbol_on_spinel() {
    // Not a second test for the signatures: every native run enforces them now, and its twin compiled this same program again.
    let run = app(true).run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}
