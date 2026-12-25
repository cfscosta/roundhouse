//! `support/inline_batch_walks_app.rs` on the Ruby target.

use super::inline_batch_walks_app::{SCRIPT, app};

#[test]
fn an_inline_where_walks_its_batches() {
    app().run_ruby(SCRIPT).assert_passes();
}
