use super::json_separators_app::{app, COLLECTIONS, SCRIPT};

#[test]
fn to_json_escapes_line_separators_where_the_app_does() {
    let run = app().run_ruby(&format!("{SCRIPT}{COLLECTIONS}"));
    run.assert_passes();
    assert!(run.stdout.contains("separators passed"), "{}", run.stdout);
}
