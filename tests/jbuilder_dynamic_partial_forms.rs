//! `json.partial!` forms whose path or local name is built when the
//! template runs, beyond the one-interpolation path of
//! `emit_and_run/jbuilder_dynamic_partial.rs`:
//!
//! - a record with a `partial:` and an `as:` that are not literals
//!   (`json.partial!(@thing, partial: "#{type.pluralize}/#{type}", as:
//!   type.to_sym, cached: true)`), alone and inside a collection block.
//!   Jbuilder renders the record's own partial whatever `partial:` says
//!   (`partial!` puts the positional over the option), and binds the
//!   record under the `as:` name;
//! - a path with two interpolations and a local whose name is built at
//!   run time (`json.partial!("api/#{type.pluralize}/#{type}",
//!   type.to_sym => @thing)`).
//!
//! All were refused as "jbuilder call with unrecognised arguments".
//! Expected values are `RAILS`: what Rails 8.1.4 with jbuilder 2.15.1
//! renders for the same templates and rows, which
//! `jbuilder_dynamic_partial_forms_match_rails_when_available` checks
//! by running `support/jbuilder_dynamic_partial_forms/oracle.rb` on them.

#[path = "support/prerequisite.rs"]
mod prerequisite;
#[path = "support/emit_and_run.rs"]
mod emit_and_run;

/// `(action, model, template)`: each action loads one record of its
/// model, so the template's record has one static type.
const ACTIONS: &[(&str, &str, &str)] = &[
    (
        "record_widget",
        "Widget",
        "type = @thing.class.name.underscore\njson.partial!(@thing, partial: \"#{type.pluralize}/#{type}\", as: @thing.class.name.underscore.to_sym, cached: true)\n",
    ),
    (
        "record_gadget",
        "Gadget",
        "type = @thing.class.name.underscore\njson.partial!(@thing, partial: \"#{type.pluralize}/#{type}\", as: @thing.class.name.underscore.to_sym, cached: true)\n",
    ),
    ("ignored_widget", "Widget", "json.partial!(@thing, partial: \"nope/#{@thing.id}\", as: :widget)\n"),
    ("other_name_widget", "Widget", "json.partial!(@thing, as: \"other\".to_sym)\n"),
    (
        "path_widget",
        "Widget",
        "type = @thing.class.name.underscore\njson.partial!(\"api/#{type.pluralize}/#{type}\", type.to_sym => @thing)\n",
    ),
    (
        "path_gadget",
        "Gadget",
        "type = @thing.class.name.underscore\njson.partial!(\"api/#{type.pluralize}/#{type}\", type.to_sym => @thing)\n",
    ),
    // `as:` nil is no `as:`.
    ("as_nil_widget", "Widget", "json.partial!(@thing, as: params[:local])\n"),
    // A run-time key that is a reserved word binds the parameter the
    // partial takes it under (`class_`).
    (
        "keyword_key_widget",
        "Widget",
        "kind = \"klass\"\nkey = :class\njson.partial!(\"things/#{kind}\", key => \"hello\")\n",
    ),
    // A run-time key after a literal local may replace it: refused.
    (
        "key_after_literal_widget",
        "Widget",
        "kind = \"labelled\"\nkey = :label\njson.partial!(\"things/#{kind}\", label: \"old\", key => \"new\")\n",
    ),
    // A path no partial answers, with a literal local that raises: Ruby
    // evaluates the locals before `partial!` looks the path up.
    (
        "missing_local_widget",
        "Widget",
        "kind = \"missing\"\njson.partial!(\"things/#{kind}\", widget: @thing, note: raise(\"stop\"))\n",
    ),
    (
        "missing_key_local_widget",
        "Widget",
        "kind = \"missing\"\nkey = :widget\njson.partial!(\"things/#{kind}\", key => @thing, note: raise(\"stop\"))\n",
    ),
    // A later local that assigns the variable an earlier one reads: the
    // earlier one passes the value it had.
    (
        "snapshot_widget",
        "Widget",
        "kind = \"labelled\"\nlabel = \"old\"\njson.partial!(\"things/#{kind}\", label: label, note: (label = \"new\"))\n",
    ),
    (
        "snapshot_key_widget",
        "Widget",
        "kind = \"labelled\"\nkey = :label\nvalue = \"old\"\njson.partial!(\"things/#{kind}\", key => value, note: (value = \"new\"))\n",
    ),
    // Template locals named like the temporaries the call binds keep
    // their values.
    (
        "temp_names_widget",
        "Widget",
        "kind = \"labelled\"\n__lit0_1 = \"a\"\njb_lit0_1 = \"b\"\njson.partial!(\"things/#{kind}\", label: \"x\".upcase, note: \"y\".upcase)\njson.old __lit0_1\njson.new jb_lit0_1\n",
    ),
    (
        "temp_key_names_widget",
        "Widget",
        "kind = \"labelled\"\nkey = :label\n__lval0_0 = \"a\"\njb_lval0_0 = \"b\"\njson.partial!(\"things/#{kind}\", key => \"x\")\njson.old __lval0_0\njson.new jb_lval0_0\n",
    ),
    // A template local named like the local a parameter takes a
    // run-time key in, beside two parameters whose names meet once
    // suffixed (`label`, `label_2`).
    (
        "pair_names_widget",
        "Widget",
        "jb_local0_label = \"kept\"\nkind = \"pair\"\nkey = :label\njson.partial!(\"things/#{kind}\", key => \"hello\")\njson.c jb_local0_label\n",
    ),
    // Template locals named like the temporaries of a record partial
    // with a run-time `as:`, and of a run-time path.
    (
        "record_temp_names_widget",
        "Widget",
        "__rec0 = \"r\"\n__part0 = \"p\"\n__opt0_as = \"o\"\njson.partial!(@thing, as: \"widget\".to_sym)\njson.r __rec0\njson.p __part0\njson.o __opt0_as\n",
    ),
    (
        "path_temp_names_widget",
        "Widget",
        "kind = \"labelled\"\n__kind0 = \"k\"\n__path0 = \"p\"\n__part0 = \"q\"\njson.partial!(\"things/#{kind}\", label: \"x\")\njson.k __kind0\njson.p __path0\njson.q __part0\n",
    ),
    (
        "path_sprocket",
        "Sprocket",
        "type = @thing.class.name.underscore\njson.partial!(\"api/#{type.pluralize}/#{type}\", type.to_sym => @thing)\n",
    ),
];

/// The partials under app/views, and the collection template.
const PARTIALS: &[(&str, &str)] = &[
    ("widgets/_widget.json.jbuilder", "json.id widget.id\njson.name widget.name\n"),
    ("gadgets/_gadget.json.jbuilder", "json.gadget gadget.name\njson.size gadget.size\n"),
    ("api/widgets/_widget.json.jbuilder", "json.api_widget widget.name\n"),
    ("api/gadgets/_gadget.json.jbuilder", "json.api_gadget gadget.size\n"),
    ("things/_labelled.json.jbuilder", "json.label label\n"),
    ("things/_klass.json.jbuilder", "json.k local_assigns[:class]\n"),
    ("things/_pair.json.jbuilder", "json.a local_assigns[:label]\njson.b local_assigns[:label_2]\n"),
    (
        "things/listed.json.jbuilder",
        "json.results(@things) do |item|\n  type = item.class.name.underscore\n  json.partial!(item, partial: \"#{type.pluralize}/#{type}\", as: type.to_sym, cached: true)\nend\n",
    ),
];

/// What Rails 8.1.4 with jbuilder 2.15.1 renders for each action of
/// `ACTIONS` (and `listed`), as `support/jbuilder_dynamic_partial_forms/oracle.rb`
/// prints it: the body, or the error with its cause.
/// `jbuilder_dynamic_partial_forms_match_rails_when_available` runs
/// the oracle on these templates and compares; the emitted app's bodies
/// are checked against the same table.
const RAILS: &[(&str, &str)] = &[
    ("record_widget", r#"{"id":1,"name":"alpha"}"#),
    ("record_gadget", r#"{"gadget":"beta","size":5}"#),
    ("ignored_widget", r#"{"id":1,"name":"alpha"}"#),
    ("other_name_widget", "ActionView::Template::Error (cause NameError: undefined local variable or method 'widget' for an instance of"),
    ("path_widget", r#"{"api_widget":"alpha"}"#),
    ("path_gadget", r#"{"api_gadget":5}"#),
    ("path_sprocket", "ActionView::Template::Error (cause ActionView::MissingTemplate: Missing partial api/sprockets/_sprocket with"),
    ("listed", r#"{"results":[{"id":1,"name":"alpha"}]}"#),
    ("as_nil_widget", r#"{"id":1,"name":"alpha"}"#),
    ("keyword_key_widget", r#"{"k":"hello"}"#),
    ("key_after_literal_widget", r#"{"label":"new"}"#),
    ("missing_local_widget", "ActionView::Template::Error (cause RuntimeError: stop)"),
    ("missing_key_local_widget", "ActionView::Template::Error (cause RuntimeError: stop)"),
    ("snapshot_widget", r#"{"label":"old"}"#),
    ("snapshot_key_widget", r#"{"label":"old"}"#),
    ("temp_names_widget", r#"{"label":"X","old":"a","new":"b"}"#),
    ("temp_key_names_widget", r#"{"label":"x","old":"a","new":"b"}"#),
    ("pair_names_widget", r#"{"a":"hello","b":null,"c":"kept"}"#),
    ("record_temp_names_widget", r#"{"id":1,"name":"alpha","r":"r","p":"p","o":"o"}"#),
    ("path_temp_names_widget", r#"{"label":"x","k":"k","p":"p","q":"q"}"#),
];

/// A refusal the emitted app raises where Rails renders.
const REFUSED: &[&str] = &["key_after_literal_widget"];

/// `RAILS`' rendered bodies, as a Ruby Hash from request path to body.
fn rails_bodies() -> String {
    let mut hash = String::from("{\n");
    for (action, want) in RAILS {
        if want.starts_with('{') && !REFUSED.contains(action) {
            let path = if *action == "listed" { "/listed".to_string() } else { format!("/things/1/{action}") };
            hash.push_str(&format!("  {path:?} => {want:?},\n"));
        }
    }
    hash.push('}');
    hash
}

fn app() -> emit_and_run::Overlay {
    let mut controller = String::from("class ThingsController < ApplicationController\n");
    let mut routes = String::from("Rails.application.routes.draw do\n");
    let mut overlay = emit_and_run::empty_app();
    for (action, model, template) in ACTIONS {
        controller.push_str(&format!("  def {action}\n    @thing = {model}.find(params[:id])\n  end\n\n"));
        routes.push_str(&format!("  get \"things/:id/{action}\", to: \"things#{action}\", defaults: {{ format: :json }}\n"));
        overlay = overlay.write(&format!("app/views/things/{action}.json.jbuilder"), template);
    }
    controller.push_str("  def listed\n    @things = Widget.order(:id).to_a\n  end\nend\n");
    routes.push_str("  get \"listed\", to: \"things#listed\", defaults: { format: :json }\nend\n");
    for (file, source) in PARTIALS {
        overlay = overlay.write(&format!("app/views/{file}"), source);
    }
    overlay
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::API\nend\n",
        )
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write("app/models/widget.rb", "class Widget < ApplicationRecord\nend\n")
        .write("app/models/gadget.rb", "class Gadget < ApplicationRecord\nend\n")
        .write("app/models/sprocket.rb", "class Sprocket < ApplicationRecord\nend\n")
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema.define(version: 1) do\n  create_table :widgets do |t|\n    t.string :name\n    t.integer :size\n  end\n  create_table :gadgets do |t|\n    t.string :name\n    t.integer :size\n  end\n  create_table :sprockets do |t|\n    t.string :name\n  end\nend\n",
        )
        .write("app/controllers/things_controller.rb", &controller)
        .write("config/routes.rb", &routes)
}

const PROBE: &str = r##"
def probe(path)
  status, _headers, body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "", "rack.input" => StringIO.new(""))
  text = +""
  body.each { |part| text << part }
  [status, text]
end

def failure(path)
  probe(path)
  nil
rescue StandardError => e
  [e.class.name, e.message]
end

Widget.create!(name: "alpha", size: 3)
Gadget.create!(name: "beta", size: 5)
Sprocket.create!(name: "gamma")
"##;

/// Every body Rails renders (`RAILS`) is the emitted app's. The record
/// forms render the record's own partial, with a `partial:` that is not
/// a literal evaluated and set aside, and a run-time `as:` checked
/// against the name the partial reads: any other name raises the
/// partial's `NameError`, as it does in Rails.
#[test]
fn jbuilder_record_partial_with_run_time_options_renders_the_record_partial() {
    app()
        .run_ruby(&format!(
            r##"{PROBE}
{bodies}.each do |path, want|
  got = probe(path)
  raise "#{{path}}: #{{got.inspect}}" unless got == [200, want]
end
error = failure("/things/1/other_name_widget")
raise "other_name: #{{error.inspect}}" unless error && error[0] == "NameError" && error[1].start_with?("undefined local variable or method 'widget'")
puts "ALL OK"
"##,
            bodies = rails_bodies(),
        ))
        .assert_passes();
}

/// A path with two interpolations whose class has no partial raises `ActionView::MissingTemplate` with
/// Rails' message. A literal local that raises does so before the path
/// is looked up, as Ruby evaluates the arguments first.
#[test]
fn jbuilder_partial_path_with_two_interpolations_and_a_run_time_local_name_renders() {
    app()
        .run_ruby(&format!(
            r##"{PROBE}
error = failure("/things/1/path_sprocket")
raise "path_sprocket: #{{error.inspect}}" unless error && error[0] == "ActionView::MissingTemplate" && error[1].start_with?("Missing partial api/sprockets/_sprocket")
%w[missing_local_widget missing_key_local_widget].each do |action|
  error = failure("/things/1/#{{action}}")
  raise "#{{action}}: #{{error.inspect}}" unless error == ["RuntimeError", "stop"]
end
error = failure("/things/1/key_after_literal_widget")
raise "key_after_literal: #{{error.inspect}}" unless error && error[1].include?("jbuilder call with unrecognised arguments not supported")
puts "ALL OK"
"##
        ))
        .assert_passes();
}

/// The Rails side of `RAILS`: the oracle renders `ACTIONS` and
/// `PARTIALS` (sent on its stdin) under Rails and prints one line per
/// action, which must be `RAILS`' line, the error lines by their start.
#[test]
fn jbuilder_dynamic_partial_forms_match_rails_when_available() {
    use std::io::Write;
    let mut views = serde_json::Map::new();
    for (file, source) in PARTIALS {
        views.insert(file.to_string(), (*source).into());
    }
    let mut cases = vec![serde_json::json!(["listed", null])];
    for (action, model, template) in ACTIONS {
        views.insert(format!("things/{action}.json.jbuilder"), (*template).into());
        cases.push(serde_json::json!([action, model]));
    }
    let input = serde_json::json!({ "views": views, "cases": cases }).to_string();
    let mut child = emit_and_run::ruby()
        .arg(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/jbuilder_dynamic_partial_forms/oracle.rb"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Rails jbuilder oracle");
    // The oracle exits 77 before reading when Rails is unavailable.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let oracle = child.wait_with_output().unwrap();
    if oracle.status.code() == Some(77) {
        prerequisite::missing("jbuilder dynamic partial oracle: RailsOracle railties/jbuilder are unavailable");
        return;
    }
    assert!(oracle.status.success(), "{}", String::from_utf8_lossy(&oracle.stderr));
    let stdout = String::from_utf8(oracle.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), RAILS.len(), "{stdout}");
    for (action, want) in RAILS {
        let line = lines
            .iter()
            .find_map(|l| l.strip_prefix(&format!("{action}: ")))
            .unwrap_or_else(|| panic!("{action} missing from the oracle:\n{stdout}"));
        let same = if want.starts_with('{') { line == *want } else { line.starts_with(want) };
        assert!(same, "{action}: Rails rendered {line:?}, RAILS has {want:?}");
    }
}
