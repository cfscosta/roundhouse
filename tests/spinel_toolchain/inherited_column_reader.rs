//! The Spinel lane of `emit_and_run::inherited_column_reader`.

use super::inherited_column_reader_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_inherited_method_wins_over_the_column_reader_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
