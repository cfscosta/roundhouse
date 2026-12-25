//! The app `tests/emit_and_run/params_inherited_json.rs` and its Spinel twin share: `as_json` / `to_json` on what permit
//! helpers a controller inherits answer, under names that do not end in `_params` (#2756).

use super::emit_and_run;

const ROOT: &str = r#"class ProbeRootController < ApplicationController
  private

  def kind_attrs
    { "root" => "1" }
  end
end
"#;

const BASE: &str = r#"class ProbeBaseController < ProbeRootController
  private

  def new_attrs
    params.require(:probe).permit(:name, :kind)
  end

  def kind_attrs
    params.require(:probe).permit(:kind)
  end

  def plain_attrs
    params.require(:probe).permit(:name)
  end
end
"#;

const CHILD: &str = r#"class ProbeChildrenController < ProbeBaseController
  def flat
    render json: new_attrs.as_json
  end

  def encoded
    render plain: new_attrs.to_json
  end

  def local
    attrs = new_attrs
    copy = attrs
    render plain: copy.to_json
  end

  def nearest
    render plain: kind_attrs.to_json
  end

  def overridden
    render plain: plain_attrs.to_json
  end

  def block_parameter
    render plain: [{ "z" => 1 }].map { |new_attrs| new_attrs.to_json }.join
  end

  private

  def plain_attrs = { "own" => "1" }
end
"#;

/// What Rails 8.1.4 answers a request of these params.
pub const SCRIPT: &str = r##"
def probe(action)
  c = ProbeChildrenController.new
  c.params = { "probe" => { "name" => "a", "admin" => "1" } }
  c.process_action(action)
  c.response_body
end

def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end

check("as_json", probe(:flat), "{\"name\":\"a\"}")
check("to_json", probe(:encoded), "{\"name\":\"a\"}")
check("a local", probe(:local), "{\"name\":\"a\"}")
check("the nearer of two helpers", probe(:nearest), "{}")
check("the child's own plain Hash", probe(:overridden), "{\"own\":\"1\"}")
check("a block parameter of the name", probe(:block_parameter), "{\"z\":1}")
puts "inherited params json passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    let routes: String = ["flat", "encoded", "local", "nearest", "overridden", "block_parameter"]
        .map(|a| format!("  post \"/probe_children/{a}\", to: \"probe_children#{a}\"\n"))
        .concat();
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", &format!("  root \"articles#index\"\n{routes}"))
        .write("app/controllers/probe_root_controller.rb", ROOT)
        .write("app/controllers/probe_base_controller.rb", BASE)
        .write("app/controllers/probe_children_controller.rb", CHILD)
}
