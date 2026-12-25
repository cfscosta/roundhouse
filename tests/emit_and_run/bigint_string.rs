//! `support/bigint_string_app.rs` on the Ruby target.

use super::bigint_string_app::{SCRIPT, app};

#[test]
fn a_bigint_written_as_a_string_keeps_every_digit() {
    app().run_ruby(SCRIPT).assert_passes();
}
