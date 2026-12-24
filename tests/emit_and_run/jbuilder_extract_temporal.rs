//! #2531: a temporal column of any record of a known model, not only the template argument.

use super::jbuilder_cases::{assert_renders, Case};

const CASES: &[Case] = &[
    ("local", r#"g = @widget
json.extract!(g, :created_at)
"#, r#"{"created_at":"2026-12-07T10:01:10.123Z"}"#),
    ("call", r#"g = @widget
json.(g, :created_at, :due_on)
"#, r#"{"created_at":"2026-12-07T10:01:10.123Z","due_on":"2026-12-07"}"#),
    ("found", r#"json.extract!(Widget.find(2), :created_at, :due_on, :name)
"#, r#"{"created_at":"2026-12-07T10:01:10.123Z","due_on":null,"name":"beta"}"#),
    ("block_parameter", r#"json.rows(@widgets) do |w|
  json.extract!(w, :id, :created_at)
end
"#, r#"{"rows":[{"id":1,"created_at":"2026-12-07T10:01:10.123Z"},{"id":2,"created_at":"2026-12-07T10:01:10.123Z"}]}"#),
    ("array_parameter", r#"json.array!(@widget.gadgets) do |g|
  json.extract!(g, :name, :made_at)
end
"#, r#"[{"name":"g1","made_at":"2026-12-07T10:01:10.123Z"}]"#),
    ("other_model", r#"json.extract!(@gadget, :made_at)
"#, r#"{"made_at":"2026-12-07T10:01:10.123Z"}"#),
    ("run_time_name", r#"g = @widget
name = :created_at
json.extract!(g, name)
"#, r#"{"created_at":"2026-12-07T10:01:10.123Z"}"#),
    ("argument", r#"json.extract!(@widget, :created_at, :due_on)
"#, r#"{"created_at":"2026-12-07T10:01:10.123Z","due_on":"2026-12-07"}"#),
    ("receiver_once", r#"runs = []
json.extract!(runs.push(1).then { Widget.find(runs.size) }, :id, :name, :size)
"#, r#"{"id":1,"name":"alpha","size":3}"#),
];

#[test]
fn a_temporal_column_of_any_known_record_renders_as_rails_does() {
    assert_renders(CASES, &[]);
}
