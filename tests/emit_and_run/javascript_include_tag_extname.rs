//! #1685: `javascript_include_tag` adds `.js` unless the source's extension is `.js`, ahead of a `?…` or `#…` tail,
//! and leaves a URL as given. The expected paths are Action View 8.1.4's own, under the emitted `/assets`.

use super::emit_and_run;

const CASES: &[(&str, &str)] = &[
    ("app.min", "/assets/app.min.js"),
    ("dir.v2/app", "/assets/dir.v2/app.js"),
    ("app", "/assets/app.js"),
    ("app.js", "/assets/app.js"),
    ("app.JS", "/assets/app.JS.js"),
    (".js", "/assets/.js.js"),
    ("app.mjs", "/assets/app.mjs.js"),
    ("app.js?v=2", "/assets/app.js?v=2"),
    ("app?v=1.2", "/assets/app.js?v=1.2"),
    ("app#f", "/assets/app.js#f"),
    ("/static/app", "/static/app.js"),
    ("/static/app.min", "/static/app.min.js"),
    ("https://example.com/a.min", "https://example.com/a.min"),
    ("//cdn/x", "//cdn/x"),
    ("", ""),
];

#[test]
fn a_script_source_gets_js_unless_that_is_its_extension() {
    let view: String = CASES.iter().map(|(source, _)| format!("<%= javascript_include_tag \"{source}\" %>\n")).collect();
    let want: String = CASES.iter().map(|(_, src)| format!("<script src=\"{src}\"></script>\n")).collect();
    emit_and_run::real_blog()
        .write("app/views/articles/_scripts.html.erb", &format!("{view}<% source = :\"app.min\" %><%= javascript_include_tag source, id: \"min\" %>\n"))
        .run_ruby(&format!(
            "want = {want:?} + \"<script src=\\\"/assets/app.min.js\\\" id=\\\"min\\\"></script>\\n\"\ngot = Views::Articles.scripts(nil)\nraise got unless got == want\n"
        ))
        .assert_passes();
}
