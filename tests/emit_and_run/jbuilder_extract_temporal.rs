//! #2531: a temporal column of any record of a known model, not only the template argument.

use super::jbuilder_cases::{app, assert_renders, Case};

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

/// A module's reader answers ahead of the column's, whether the model includes or prepends it.
#[test]
fn a_reader_a_module_defines_is_the_one_read() {
    let reader = |module: &str, column: &str| {
        format!("module {module}\n  extend ActiveSupport::Concern\n\n  def {column}\n    \"{module}\"\n  end\nend\n")
    };
    app(&[("masked", "json.extract!(Widget.find(1), :created_at)\njson.extract!(@gadget, :made_at)\n")], &[])
        .write("app/models/concerns/shown.rb", &reader("Shown", "created_at"))
        .write("app/models/concerns/ahead.rb", &reader("Ahead", "made_at"))
        .edit("app/models/widget.rb", "  has_many :gadgets\n", "  include Shown\n  has_many :gadgets\n")
        .edit("app/models/gadget.rb", "  belongs_to :widget\n", "  prepend Ahead\n  belongs_to :widget\n")
        .run_ruby(
            "at = Time.at(1796637670).utc\nWidget.create!(name: \"alpha\", created_at: at)\ngadget = Gadget.create!(name: \"g1\", widget_id: 1, made_at: at)\ngot = Views::Widgets.masked_json(gadget)\nraise got unless got == '{\"created_at\":\"Shown\",\"made_at\":\"Ahead\"}'\n",
        )
        .assert_passes();
}
