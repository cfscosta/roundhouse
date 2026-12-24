//! Jbuilder's `extract!` times (#2531), `next` (#2504), late changes (#2503), an empty partial path value (#2533) and a
//! run-time partial key (#2534), native. The bodies are jbuilder 2.15.1's.

use super::jbuilder_cases::app;

const TEMPLATES: &[(&str, &str, &str, &str)] = &[
    ("found", "widget", "g = @widget\njson.extract!(g, :name, :created_at, :due_on)\n", r#"{"name":"alpha","created_at":"2026-12-07T10:01:10.123Z","due_on":"2026-12-07"}"#),
    ("skipped", "widget", "json.meta do\n  next unless @widget.kind\n  json.a 1\nend\njson.tail 1\n", r#"{"tail":1}"#),
    ("late", "", "codes = [\"x\"]\njson.codes codes\njson.b codes.size\ncodes << \"y\"\njson.c codes.size\n", r#"{"codes":["x","y"],"b":1,"c":2}"#),
    ("path", "widget", "suffix = \"\"\njson.partial!(\"widgets/widget#{suffix}\", widget: @widget)\n", r#"{"id":1}"#),
    ("keyed", "", "kind = \"captioned\"\nkey = :caption\njson.partial!(\"widgets/#{kind}\", key => \"hello\")\n", r#"{"caption":"hello"}"#),
];

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn jbuilder_blocks_and_values_render_as_rails_does() {
    let templates: Vec<(&str, &str)> = TEMPLATES.iter().map(|(action, _, template, _)| (*action, *template)).collect();
    let mut script = String::from(
        "at = Time.at(1796637670, 123456, :usec).utc\nwidget = Widget.create!(name: \"alpha\", size: 3, due_on: \"2026-12-07\", created_at: at)\nwrong = []\n",
    );
    for (action, args, _, body) in TEMPLATES {
        script.push_str(&format!("got = Views::Widgets.{action}_json({args})\nwrong << \"{action}: #{{got}}\" unless got == '{body}'\n"));
    }
    script.push_str("raise wrong.join(\"\\n\") unless wrong.empty?\n");
    app(&templates, &[("widgets/_widget", "json.id widget.id\n"), ("widgets/_captioned", "json.caption caption\n")])
        .run_spinel_with_db(&script)
        .assert_passes();
}
