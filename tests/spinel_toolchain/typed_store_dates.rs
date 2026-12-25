use super::typed_store_dates_app::{app, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_typed_store_date_reads_and_writes_as_the_gem_does_natively() {
    app().run_spinel_with_db(&script()).assert_passes();
}
