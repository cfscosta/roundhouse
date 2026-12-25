//! The Spinel lane of `emit_and_run::has_many_find_or_create_bang`.

use super::has_many_find_or_create_bang_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn find_or_create_bang_on_a_has_many_maps_the_association_key_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
