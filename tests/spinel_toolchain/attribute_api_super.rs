//! The Spinel lane of `emit_and_run::attribute_api_super`.

use super::attribute_api_super_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_accessor_s_super_reaches_the_attribute_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
