//! The expected values are Rails 8.1.4's.

use super::emit_and_run;

const CONTROLLER: &str = r#"class GizmosController < ApplicationController
  def merged
    render json: { as_json: merged_params.as_json, to_h: merged_params.to_h }
  end

  def plain
    render json: { to_h: plain_params.to_h, part: plain_params[:"born(1i)"], sent: plain_params.key?("born(1i)") }
  end

  def server
    render json: server_params.to_h
  end

  private

  def merged_params
    params.require(:gizmo).permit(:name, :"born(1i)").reverse_merge(born: "x")
  end

  def plain_params
    params.require(:gadget).permit(:name, :"born(1i)")
  end

  def server_params
    params.require(:widget).permit(:name, :"born(1i)").merge(born: "x")
  end
end
"#;

pub const SCRIPT: &str = r##"def probe(action, key, raw)
  c = GizmosController.new
  c.params = { key => raw }
  c.process_action(action)
  c.response_body
end

def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end

sent = { "name" => "a", "born(1i)" => "2020", "born(2i)" => "3", "born" => "no" }
check("merged", probe(:merged, "gizmo", sent),
  "{\"as_json\":{\"born\":\"x\",\"name\":\"a\",\"born(1i)\":\"2020\"},\"to_h\":{\"born\":\"x\",\"name\":\"a\",\"born(1i)\":\"2020\"}}")
check("merged without the part", probe(:merged, "gizmo", { "name" => "a", "born(2i)" => "3" }),
  "{\"as_json\":{\"born\":\"x\",\"name\":\"a\"},\"to_h\":{\"born\":\"x\",\"name\":\"a\"}}")
check("plain", probe(:plain, "gadget", sent), "{\"to_h\":{\"name\":\"a\",\"born(1i)\":\"2020\"},\"part\":\"2020\",\"sent\":true}")
check("plain without the part", probe(:plain, "gadget", { "name" => "a" }), "{\"to_h\":{\"name\":\"a\"},\"part\":null,\"sent\":false}")
"##;

// Not in `SCRIPT`: a Spinel tree's `to_h` leaves out a key only `.merge` adds.
pub const SERVER: &str = r##"check("server", probe(:server, "widget", { "name" => "a", "born(1i)" => "2020" }), "{\"name\":\"a\",\"born(1i)\":\"2020\",\"born\":\"x\"}")
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  post \"gizmos/merged\", to: \"gizmos#merged\"\n  post \"gizmos/plain\", to: \"gizmos#plain\"\n  post \"gizmos/server\", to: \"gizmos#server\"\n")
        .write("app/controllers/gizmos_controller.rb", CONTROLLER)
}
