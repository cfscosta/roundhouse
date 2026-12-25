//! The native half of `emit_and_run::literal_hash_labels`.

use super::literal_hash_labels_app as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_quoted_label_keeps_its_text_natively() {
    let run = contract::app().run_spinel(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("literal hash labels passed"), "{}", run.stdout);
}
