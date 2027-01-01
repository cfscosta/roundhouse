//! The Spinel lane of `support/bulk_jobs_and_touch.rs`.

use super::bulk_jobs_and_touch_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn bulk_enqueues_run_no_callback_and_touch_takes_a_time_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
