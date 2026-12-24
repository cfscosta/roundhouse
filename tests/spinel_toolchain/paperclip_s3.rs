//! The Spinel lane of `emit_and_run::paperclip_s3`.

use super::paperclip_s3_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_file_is_kept_in_a_bucket_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
