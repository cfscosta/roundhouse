//! The Spinel lane of `emit_and_run::inline_batch_walks`.

use super::inline_batch_walks_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_inline_where_walks_its_batches_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
