//! A JSON body's params on the CRuby overlay lane, against Rails 8.1.4's
//! answers (see `tests/support/json_params.rs`).

use super::json_params_contract as contract;

#[test]
fn a_json_body_reaches_params_as_rails_parses_it() {
    let mut script = String::from(
        r##"
require "stringio"
ActionController::Base.allow_forgery_protection = false
def post_json(body, query = "")
  env = {
    "REQUEST_METHOD" => "POST", "PATH_INFO" => "/echo", "QUERY_STRING" => query,
    "CONTENT_TYPE" => "application/json",
    "CONTENT_LENGTH" => body.bytesize.to_s, "HTTP_ACCEPT" => "text/plain"
  }
  status, body = Main.dispatch_core(env, StringIO.new(body))
  yield env.fetch("roundhouse.request") if block_given?
  [status, body]
end
"##,
    );
    for (body, expected) in contract::CASES {
        script.push_str(&format!(
            "status, text = post_json({body:?})\nwant = {expected:?}\nraise \"expected 200 and #{{want.inspect}}, got #{{status}} #{{text.inspect}}\" unless status == 200 && text == want\n"
        ));
    }
    // The dispatcher must not reinterpret a parameter as a verb after
    // the request parser has already selected the POST route's method.
    script.push_str(r#"
status, _ = post_json('{"_method":"DELETE"}')
raise "JSON changed the verb" unless status == 200
status, _ = post_json('{}', '_method=delete')
raise "query changed the verb" unless status == 200

post_json('{"only_body":"yes","flag":"body"}', 'flag&items[][id]=1&items[][id]=2') do |request|
  query = { "flag" => nil, "items" => [{ "id" => "1" }, { "id" => "2" }] }
  raise "wrong query parameters" unless request.query_parameters == query
  raise "wrong merged parameters" unless request.params.slice("flag", "items") == query && request.params["only_body"] == "yes"
end
"#);
    script.push_str(&format!(
        "status, _ = post_json({:?})\nraise \"malformed JSON: expected 400 as Rails answers, got #{{status}}\" unless status == 400\nputs \"json params as Rails\"\n",
        contract::MALFORMED
    ));
    contract::blog().run_ruby(&script).assert_passes();
}

#[test]
fn malformed_params_are_rejected_before_route_selection() {
    let script = r#"
require "stringio"
env = { "REQUEST_METHOD" => "GET", "PATH_INFO" => "/", "QUERY_STRING" => "a=%zz" }
status, _ = Main.run_rack(env)
raise "invalid query was delegated" unless status == 400 && !env["roundhouse.declined"]

["/", "/missing"].each do |path|
  hosted = { "REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "a=%zz",
             "roundhouse.actions" => [], "roundhouse.flash" => { "notice" => "pending" } }
  Main.run_rack(hosted)
  raise "host lost #{path}" unless hosted["roundhouse.declined"]
  raise "flash was consumed" if hosted.key?("roundhouse.flash.out")
end

body = "a=1&a[]=2"
env = { "REQUEST_METHOD" => "POST", "PATH_INFO" => "/missing", "CONTENT_LENGTH" => body.bytesize.to_s,
        "CONTENT_TYPE" => "application/x-www-form-urlencoded" }
status, _ = Main.dispatch_core(env, StringIO.new(body))
raise "route miss hid invalid form" unless status == 400
"#;
    contract::blog().run_ruby(script).assert_passes();
}

#[test]
fn hosted_controller_errors_sweep_inbound_flash() {
    super::emit_and_run::real_blog()
        .edit(
            "app/controllers/articles_controller.rb",
            "  def new\n    @article = Article.new\n  end",
            r#"  def new
    params.require(:q)
    respond_to do |format|
      format.html do
        flash[:notice] = "updated"
        render plain: "ok"
      end
    end
  end"#,
        )
        .run_ruby(
            r#"
[["/articles/new", "", 400], ["/articles/new.json", "q=1", 406], ["/articles/new", "q=1", 200]].each do |path, query, expected|
  env = { "REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => query,
          "roundhouse.actions" => ["articles#new"], "roundhouse.flash" => { "notice" => "pending" } }
  status, = Main.run_rack(env)
  raise "expected #{expected}, got #{status}" unless status == expected && !env["roundhouse.declined"]
  persisted = expected == 200 ? { "notice" => "updated" } : {}
  raise "wrong flash after #{status}" unless env.fetch("roundhouse.flash.out") == persisted
end
"#,
        )
        .assert_passes();
}
