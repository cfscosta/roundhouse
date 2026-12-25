//! The Ruby-lane half is `emit_and_run/hash_enumerator_with_index.rs`.

use super::hash_enumerator_with_index_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_hash_enumerator_walks_with_an_index_natively() {
    let run = contract::app().run_spinel_slim(&[], contract::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("hash with_index passed"), "{}", run.stdout);
}
