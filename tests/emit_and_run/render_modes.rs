//! Which option of a `render` naming several is sent, and the content type it gets (Rails 8.1.4).

use super::emit_and_run;

fn run(routes: &str, controller: &str, rows: &str) {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", &format!("  root \"articles#index\"\n{routes}"))
        .write("app/controllers/modes_controller.rb", controller)
        .run_ruby(&format!(
            r##"
wrong = [
{rows}].filter_map do |path, type, text|
  status, headers, body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => "/modes/#{{path}}", "QUERY_STRING" => "", "HTTP_HOST" => "localhost", "rack.input" => StringIO.new(""))
  got = [status, headers["content-type"], body.join]
  [path, got] unless got == [200, "#{{type}}; charset=utf-8", text]
end
raise wrong.inspect unless wrong.empty?
"##
        ))
        .assert_passes();
}

/// Rails asks `json:`, then `xml:`, then `body:`, `plain:`, `html:` and the template, in any written order. Beside an
/// `html:` the response is `text/html`, whichever is sent (#2660).
#[test]
fn a_render_with_several_modes_sends_the_one_rails_picks() {
    run(
        r##"  get "/modes/html_plain" => "modes#html_plain"
  get "/modes/template_plain" => "modes#template_plain"
  get "/modes/plain_action" => "modes#plain_action"
  get "/modes/html_template" => "modes#html_template"
  get "/modes/plain_json" => "modes#plain_json"
  get "/modes/json_html" => "modes#json_html"
  get "/modes/json_template" => "modes#json_template"
  get "/modes/xml_json" => "modes#xml_json"
  get "/modes/xml_plain" => "modes#xml_plain"
  get "/modes/body_html" => "modes#body_html"
  get "/modes/three" => "modes#three"
  get "/modes/html_typed" => "modes#html_typed"
  get "/modes/html_nil" => "modes#html_nil"
  get "/modes/computed_loser" => "modes#computed_loser"
  get "/modes/nil_loser" => "modes#nil_loser"
  get "/modes/computed_type" => "modes#computed_type"
"##,
        r##"class ModesController < ApplicationController
  def html_plain
    render html: "<H>", plain: "P"
  end

  def template_plain
    render template: "articles/index", plain: "P"
  end

  def plain_action
    render plain: "P", action: "index"
  end

  def html_template
    render html: "<H>", template: "articles/index"
  end

  def plain_json
    render plain: "P", json: { a: 1 }
  end

  def json_html
    render json: { a: 1 }, html: "<H>"
  end

  def json_template
    render json: { a: 1 }, template: "articles/index"
  end

  def xml_json
    render xml: "<r/>", json: { a: 1 }
  end

  def xml_plain
    render plain: "P", xml: "<r/>"
  end

  def body_html
    render body: "B", html: "<H>"
  end

  def three
    render body: "B", plain: "P", json: { a: 1 }
  end

  def html_typed
    render html: "<H>", content_type: "text/x-a"
  end

  def html_nil
    render html: nil, plain: "P"
  end

  def computed_loser
    render html: note("<H>"), plain: "P"
  end

  def nil_loser
    render html: @missing, plain: "P"
  end

  def computed_type
    render plain: "P", html: "H", content_type: note("text/x-a")
  end

  private

  def note(text)
    @noted = text
  end
end
"##,
        r##"  ["html_plain", "text/html", %q(P)],
  ["template_plain", "text/plain", %q(P)],
  ["plain_action", "text/plain", %q(P)],
  ["html_template", "text/html", %q(&lt;H&gt;)],
  ["plain_json", "application/json", %q({"a":1})],
  ["json_html", "text/html", %q({"a":1})],
  ["json_template", "application/json", %q({"a":1})],
  ["xml_json", "application/json", %q({"a":1})],
  ["xml_plain", "application/xml", %q(<r/>)],
  ["body_html", "text/html", %q(B)],
  ["three", "application/json", %q({"a":1})],
  ["html_typed", "text/html", %q(&lt;H&gt;)],
  ["html_nil", "text/plain", %q(P)],
  ["computed_loser", "text/html", %q(P)],
  ["nil_loser", "text/plain", %q(P)],
  ["computed_type", "text/html", %q(P)],
"##,
    );
}

/// A type the action set stands over the one its render would give, except `html:`'s and one the call names (#2662).
#[test]
fn a_content_type_the_action_set_stands() {
    run(
        r##"  get "/modes/set_plain" => "modes#set_plain"
  get "/modes/set_body" => "modes#set_body"
  get "/modes/set_json" => "modes#set_json"
  get "/modes/set_xml" => "modes#set_xml"
  get "/modes/set_html" => "modes#set_html"
  get "/modes/set_named" => "modes#set_named"
  get "/modes/unset_html_nil" => "modes#unset_html_nil"
  get "/modes/unset_plain" => "modes#unset_plain"
  get "/modes/unset_json" => "modes#unset_json"
"##,
        r##"class ModesController < ApplicationController
  def set_plain
    self.content_type = "application/octet-stream"
    render plain: "P"
  end

  def set_body
    response.content_type = "application/octet-stream"
    render body: "P"
  end

  def set_json
    self.content_type = "application/vnd.x+json"
    render json: { a: 1 }
  end

  def set_xml
    self.content_type = "application/atom+xml"
    render xml: "<r/>"
  end

  def set_html
    self.content_type = "application/octet-stream"
    render html: "P"
  end

  def set_named
    self.content_type = "application/octet-stream"
    render plain: "P", content_type: "text/x-a"
  end

  def unset_html_nil
    render html: nil, plain: "P"
  end

  def unset_plain
    render plain: "P"
  end

  def unset_json
    render json: { a: 1 }
  end
end
"##,
        r##"  ["set_plain", "application/octet-stream", %q(P)],
  ["set_body", "application/octet-stream", %q(P)],
  ["set_json", "application/vnd.x+json", %q({"a":1})],
  ["set_xml", "application/atom+xml", %q(<r/>)],
  ["set_html", "text/html", %q(P)],
  ["set_named", "text/x-a", %q(P)],
  ["unset_html_nil", "text/plain", %q(P)],
  ["unset_plain", "text/plain", %q(P)],
  ["unset_json", "application/json", %q({"a":1})],
"##,
    );
}

/// Only the Ruby family's controllers can pick a mode at run time; elsewhere the call is an error, not a method that is
/// missing when the action runs.
#[test]
fn a_mode_picked_at_run_time_is_refused_where_no_runtime_picks_it() {
    for (call, refused) in [
        ("render html: note(\"<H>\"), plain: \"P\"", true),
        ("render html: @missing, plain: \"P\"", true),
        ("render html: \"H\", plain: \"P\"", false),
        ("render plain: note(\"P\")", false),
    ] {
        let controller = format!("class ModesController < ApplicationController\n  def show\n    {call}\n  end\n\n  private\n\n  def note(text) = text\nend\n");
        let (_tree, errors) = emit_and_run::real_blog()
            .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"/modes\" => \"modes#show\"\n")
            .write("app/controllers/modes_controller.rb", &controller)
            .emit(roundhouse::project::BuildTarget::Python);
        assert_eq!(errors.iter().any(|e| e.contains("render with several modes")), refused, "{call}: {errors:?}");
    }
}
