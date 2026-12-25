//! #2651. The expected statuses and bodies are Rails 8.1.4's.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/singles_controller_test.rb";

const ROUTES: &str = r#"  root "articles#index"
  get "singles/saved", to: "singles#saved"
  get "singles/label", to: "singles#label"
  get "plains/saved", to: "plains#saved"
  get "plains/again", to: "plains#again"
  get "plains/hidden", to: "plains#hidden"
  get "plains/shut", to: "plains#shut"
  get "plains/late", to: "plains#late"
  get "plains/index", to: "plains#index"
  get "plains/con", to: "plains#con"
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", ROUTES)
        .write(
            "app/controllers/concerns/hook_alias_labeled.rb",
            "module HookAliasLabeled\n  extend ActiveSupport::Concern\n\n  def value\n    render plain: \"real\"\n  end\n\n  included do\n    alias_method :label, :value\n  end\nend\n",
        )
        .write(
            "app/controllers/singles_controller.rb",
            "class SinglesController < ApplicationController\n  def label\n    render plain: \"old\"\n  end\n\n  private\n\n  alias saved label\n\n  include HookAliasLabeled\nend\n",
        )
        .write("app/controllers/concerns/con_page.rb", "module ConPage\n  def con_page\n    render plain: \"con\"\n  end\nend\n")
        .write(
            "app/controllers/plains_controller.rb",
            r#"class PlainsController < ApplicationController
  include ConPage
  layout false
  before_action :mark, only: :index

  def label
    render plain: "old"
  end

  def show
    @x = "x"
  end

  def closed
    render plain: "closed"
  end
  alias_method :shut, :closed
  private :shut
  alias_method :late, :closed
  private :closed

  private

  alias saved label
  alias again saved
  alias index show
  alias_method :con, :con_page

  def secret
    render plain: "secret"
  end
  alias hidden secret

  def mark
    @m = "m"
  end
end
"#,
        )
        .write("app/views/plains/show.html.erb", "show:<%= @x %>")
        .write("app/views/plains/index.html.erb", "index:<%= @x %><%= @m %>")
        .write(
            TEST,
            r#"require "test_helper"

class SinglesControllerTest < ActionDispatch::IntegrationTest
  test "an alias is as public as its method" do
    { "/singles/saved" => "old", "/singles/label" => "real", "/plains/saved" => "old", "/plains/again" => "old",
      "/plains/late" => "closed", "/plains/index" => "index:xm", "/plains/con" => "con" }.each do |path, body|
      get path
      assert_response :success
      assert_equal body, response.body.delete("\n")
    end
  end

  test "an alias of a private method is no action" do
    get "/plains/hidden"
    assert_response :not_found
    get "/plains/shut"
    assert_response :not_found
  end
end
"#,
        )
}
