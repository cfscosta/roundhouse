//! The native half of `support/param_collections_app.rs`.

use super::param_collections_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_parameters_list_and_hash_answer_as_rails_does_natively() {
    app().run_spin_test(TEST).assert_passes();
}
