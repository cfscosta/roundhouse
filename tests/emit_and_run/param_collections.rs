//! The Ruby half of `support/param_collections_app.rs`.

use super::param_collections_app::{TEST, app};

#[test]
fn a_parameters_list_and_hash_answer_as_rails_does() {
    app().run_test(TEST).assert_passes();
}
