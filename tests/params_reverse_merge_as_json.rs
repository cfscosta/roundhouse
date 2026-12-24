//! `as_json` on a params helper that ends in `.reverse_merge(...)`.
//!
//! Ingest spells `<chain>.reverse_merge(defaults)` as
//! `defaults.merge(<chain>)`. The analyzer typed that call as the
//! defaults literal's Hash, so `helper.as_json` was rewritten to
//! `ActiveSupport::JSON.jsonable(helper)` before the params lowering
//! saw it, and the helper's params struct raised at request time
//! ("values are not supported yet"). Rails answers a `Parameters`: the
//! permitted keys the request sent plus the defaults.
//!
//! The merge the reverse_merge lowers to used to count as a write on the
//! params class, which kept the class off its value map: `as_json` and
//! `to_h` then listed every permitted key, with `""` for one the request
//! neither sent nor defaulted, on that helper and on every other helper
//! sharing the class.

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

use roundhouse::project::BuildTarget;

#[path = "support/params_reverse_merge_app.rs"]
mod params_reverse_merge_app;
use params_reverse_merge_app::app;

#[test]
fn as_json_on_a_reverse_merged_helper_answers_the_keys_on_ruby() {
    app().run_test("test/controllers/gadgets_controller_test.rb").assert_passes();
}

/// The call stays on the helper for the params lowering to read, on the
/// Ruby and Spinel targets alike.
#[test]
fn the_call_is_not_lowered_to_jsonable() {
    for target in [BuildTarget::Ruby, BuildTarget::Spinel] {
        let (emitted, _) = app().emit(target);
        let controller = std::fs::read_to_string(emitted.join("app/controllers/gadgets_controller.rb")).expect("emitted controller");
        assert!(!controller.contains("jsonable(self.merged_params)"), "{target:?}:\n{controller}");
    }
}

/// Defaults the value map holds beside the request's values: a number a
/// model write still reads, a `.compact` before the defaults, and the
/// multiparameter keys (`kind(1i)`) of a default the chain does not
/// permit, which Rails' `permit` never kept.
const DEFAULTS_CONTROLLER: &str = r#"class DefaultsController < ApplicationController
  def number_json
    render json: comment_params.as_json
  end

  def number_new
    comment = Comment.new(comment_params)
    render json: { article_id: comment.article_id, commenter: comment.commenter }
  end

  def compacted
    render json: compacted_params.as_json
  end

  def multiparameter
    render json: { as_json: multiparameter_params.as_json, to_h: multiparameter_params.to_h }
  end

  private

  def comment_params
    params.require(:comment).permit(:commenter, :body).reverse_merge({ article_id: 7 })
  end

  def compacted_params
    params.require(:gadget).permit(:name, :kind).compact.reverse_merge({ kind: "basic" })
  end

  def multiparameter_params
    params.require(:widget).permit(:name).reverse_merge({ kind: "basic" })
  end
end
"#;

const DEFAULTS_TEST: &str = r#"require "test_helper"

class DefaultsControllerTest < ActionDispatch::IntegrationTest
  test "a number default answers as_json" do
    post defaults_number_json_url, params: { comment: { commenter: "a" } }
    assert_equal({ "article_id" => 7, "commenter" => "a" }, JSON.parse(response.body))
  end

  test "a model built from the helper takes a number default" do
    post defaults_number_new_url, params: { comment: { commenter: "a" } }
    assert_equal({ "article_id" => 7, "commenter" => "a" }, JSON.parse(response.body))
  end

  test "compact drops a sent nil before the default goes in" do
    post defaults_compacted_url, params: { gadget: { name: "a", kind: nil } }, as: :json
    assert_equal({ "kind" => "basic", "name" => "a" }, JSON.parse(response.body))
  end

  test "a default the chain does not permit drops its multiparameter keys" do
    post defaults_multiparameter_url, params: { widget: { name: "a", "kind(1i)" => "9" } }
    assert_equal({ "kind" => "basic", "name" => "a" }, JSON.parse(response.body)["as_json"])
    assert_equal({ "kind" => "basic", "name" => "a" }, JSON.parse(response.body)["to_h"])
  end
end
"#;

#[test]
fn reverse_merge_defaults_beside_the_request_on_ruby() {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  post \"defaults/number_json\", to: \"defaults#number_json\"\n  post \"defaults/number_new\", to: \"defaults#number_new\"\n  post \"defaults/compacted\", to: \"defaults#compacted\"\n  post \"defaults/multiparameter\", to: \"defaults#multiparameter\"\n")
        .write("app/controllers/defaults_controller.rb", DEFAULTS_CONTROLLER)
        .write("test/controllers/defaults_controller_test.rb", DEFAULTS_TEST)
        .run_test("test/controllers/defaults_controller_test.rb")
        .assert_passes();
}

/// A model built from a value-map helper (`Widget.new(widget_params)`)
/// takes what the helper holds, as Rails' `Parameters` gives it. The
/// helper's `as_json` puts its class on the value map.
fn widget_probe(helper: &str, cases: &[(&str, &str)]) -> emit_and_run::Run {
    const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "widgets", force: :cascade do |t|
    t.string "name"
    t.integer "count", default: 0
    t.boolean "flag", default: true
    t.string "note", default: "dflt"
    t.json "extras"
    t.json "tags"
    t.json "items"
  end
end
"#;
    let attr = ["count", "flag", "note", "extras", "tags", "items"].into_iter()
        .find(|a| helper.contains(&format!("reverse_merge({a}:"))).expect("a defaulted column");
    let mut script = String::from(r##"
def post(body)
  env = { "REQUEST_METHOD" => "POST", "PATH_INFO" => "/widgets", "QUERY_STRING" => "", "CONTENT_TYPE" => "application/json", "CONTENT_LENGTH" => body.bytesize.to_s, "rack.input" => StringIO.new(body) }
  status, _headers, out = Main.run_rack(env)
  text = +""
  out.each { |part| text << part }
  [status, text]
end
"##);
    let got: Vec<String> = cases.iter().map(|(body, _)| format!("post(%q({body}))")).collect();
    let want: Vec<String> = cases.iter().map(|(_, want)| format!("[200, %q({want})]")).collect();
    script.push_str(&format!("got = [{}]\nwant = [{}]\nraise got.inspect unless got == want\nputs \"ALL OK\"\n", got.join(", "), want.join(", ")));
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/widget.rb", "class Widget < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  skip_forgery_protection\nend\n")
        .write(
            "app/controllers/widgets_controller.rb",
            &format!("class WidgetsController < ApplicationController\n  def create\n    render json: {{ as_json: widget_params.as_json, model: Widget.new(widget_params).{attr} }}\n  end\n\n  private\n\n  def widget_params\n    {helper}\n  end\nend\n"),
        )
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :widgets, only: %i[create]\nend\n")
        .run_ruby(&script)
}

/// A default for a key the chain permits reaches the model whatever its
/// value: a number, `false` and nil (#2795 review). The value map holds
/// it as written, so its read is the written one, not the request
/// String's.
#[test]
fn a_permitted_keys_default_reaches_a_model_built_from_the_helper() {
    widget_probe(
        "params.require(:widget).permit(:name, :count).reverse_merge(count: 7)",
        &[
            (r#"{"widget":{"name":"a"}}"#, r#"{"as_json":{"count":7,"name":"a"},"model":7}"#),
            (r#"{"widget":{"name":"a","count":3}}"#, r#"{"as_json":{"count":3,"name":"a"},"model":3}"#),
        ],
    ).assert_passes();
    widget_probe(
        "params.require(:widget).permit(:name, :flag).reverse_merge(flag: false)",
        &[
            (r#"{"widget":{"name":"a"}}"#, r#"{"as_json":{"flag":false,"name":"a"},"model":false}"#),
            (r#"{"widget":{"name":"a","flag":true}}"#, r#"{"as_json":{"flag":true,"name":"a"},"model":true}"#),
        ],
    ).assert_passes();
    widget_probe(
        "params.require(:widget).permit(:name, :note).reverse_merge(note: nil)",
        &[
            (r#"{"widget":{"name":"a"}}"#, r#"{"as_json":{"note":null,"name":"a"},"model":null}"#),
            (r#"{"widget":{"name":"a","note":"s"}}"#, r#"{"as_json":{"note":"s","name":"a"},"model":"s"}"#),
        ],
    ).assert_passes();
}

/// A scalar default for a permitted hash key (`extras: {}`) reaches the
/// model when the request leaves the key out (#2795 review).
#[test]
fn a_nested_keys_scalar_default_reaches_a_model_built_from_the_helper() {
    widget_probe(
        "params.require(:widget).permit(:name, extras: {}).reverse_merge(extras: false)",
        &[
            (r#"{"widget":{"name":"a"}}"#, r#"{"as_json":{"extras":false,"name":"a"},"model":false}"#),
            (r#"{"widget":{"name":"a","extras":{"x":"1"}}}"#, r#"{"as_json":{"extras":{"x":"1"},"name":"a"},"model":{"x":"1"}}"#),
        ],
    ).assert_passes();
}

/// A String the request sends for a permitted hash key is not permitted,
/// so the key's default stands, in `as_json` and in a model (#2795
/// review).
#[test]
fn a_string_sent_for_a_permitted_hash_key_keeps_its_default() {
    widget_probe(
        r#"params.require(:widget).permit(:name, extras: {}).reverse_merge(extras: "fallback")"#,
        &[
            (r#"{"widget":{"name":"a","extras":"submitted"}}"#, r#"{"as_json":{"extras":"fallback","name":"a"},"model":"fallback"}"#),
            (r#"{"widget":{"name":"a"}}"#, r#"{"as_json":{"extras":"fallback","name":"a"},"model":"fallback"}"#),
            (r#"{"widget":{"name":"a","extras":{"x":"1"}}}"#, r#"{"as_json":{"extras":{"x":"1"},"name":"a"},"model":{"x":"1"}}"#),
        ],
    ).assert_passes();
}

/// A scalar default for a permitted array key, a list of scalars
/// (`tags: []`) or of records (`items: [[:a]]`), reaches the model when
/// the request leaves the key out (#2795 review).
#[test]
fn an_array_keys_scalar_default_reaches_a_model_built_from_the_helper() {
    widget_probe(
        "params.require(:widget).permit(:name, tags: []).reverse_merge(tags: false)",
        &[
            (r#"{"widget":{"name":"a"}}"#, r#"{"as_json":{"tags":false,"name":"a"},"model":false}"#),
            (r#"{"widget":{"name":"a","tags":["t"]}}"#, r#"{"as_json":{"tags":["t"],"name":"a"},"model":["t"]}"#),
        ],
    ).assert_passes();
    widget_probe(
        "params.require(:widget).permit(:name, items: [[:a]]).reverse_merge(items: false)",
        &[
            (r#"{"widget":{"name":"a"}}"#, r#"{"as_json":{"items":false,"name":"a"},"model":false}"#),
            (r#"{"widget":{"name":"a","items":[{"a":"1","b":"2"}]}}"#, r#"{"as_json":{"items":[{"a":"1"}],"name":"a"},"model":[{"a":"1"}]}"#),
        ],
    ).assert_passes();
}
