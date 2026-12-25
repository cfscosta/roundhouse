use super::rails_cache_entries_app::{app, SCRIPT};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn rails_cache_goes_by_an_entrys_options_natively() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("cache entries passed"), "{}", run.stdout);
}
