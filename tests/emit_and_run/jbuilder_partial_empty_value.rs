//! #2533: a value interpolated in a partial path may be empty.

use super::jbuilder_cases::{assert_renders, Case};

const CASES: &[Case] = &[
    ("empty_suffix", r##"suffix = ""
json.partial!("widgets#{suffix}/widget", widget: @widget)
"##, r#"{"id":1}"#),
    ("nil_value", r##"json.partial!("widgets/widget#{@widget.kind}", widget: @widget)
"##, r#"{"id":1}"#),
    ("filled_value", r##"suffix = "_big"
json.partial!("widgets/widget#{suffix}", widget: @widget)
"##, r#"{"big":1}"#),
    ("one_of_two", r##"space = ""
name = "widget"
json.partial!("#{space}widgets/#{space}#{name}", widget: @widget)
"##, r#"{"id":1}"#),
    ("no_directory", r##"suffix = ""
json.k do
  json.partial!("widget#{suffix}", widget: @widget)
end
"##, r#"{"k":{"id":1}}"#),
];

#[test]
fn an_empty_value_in_a_partial_path_names_the_partial_its_text_spells() {
    assert_renders(CASES, &[("widgets/_widget", "json.id widget.id\n"), ("widgets/_widget_big", "json.big widget.id\n")]);
}
