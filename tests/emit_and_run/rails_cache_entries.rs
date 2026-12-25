use super::rails_cache_entries_app::{app, FETCHED, SCRIPT};

#[test]
fn rails_cache_goes_by_an_entrys_options() {
    let run = app().run_ruby(&format!("{SCRIPT}{FETCHED}"));
    run.assert_passes();
    assert!(run.stdout.contains("cache entries passed"), "{}", run.stdout);
}
