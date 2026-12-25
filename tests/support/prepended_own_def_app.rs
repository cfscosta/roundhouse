//! #2249. The expected bodies are Rails 8.1.4's.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/widgets_controller_test.rb";

const ROUTES: &str = r#"  root "articles#index"
  get "widgets/show", to: "widgets#show"
  get "stacks/show", to: "stacks#show"
  get "acts/show", to: "acts#show"
  get "deep/show", to: "shop/deep#show"
  get "readers/show", to: "readers#show"
  get "kids/show", to: "kids#show"
  get "blocks/show", to: "blocks#show"
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", ROUTES)
        .write("app/controllers/concerns/prepend_plain.rb", "module PrependPlain\n  def label = \"prepended\"\nend\n")
        .write("app/controllers/concerns/prepend_a.rb", "module PrependA\n  def label = \"a(\" + super + \")\"\nend\n")
        .write("app/controllers/concerns/prepend_b.rb", "module PrependB\n  extend ActiveSupport::Concern\n\n  def label = \"b(\" + super + \")\"\nend\n")
        .write("app/controllers/concerns/prepend_act.rb", "module PrependAct\n  def show\n    @tag = \"mod\"\n    super\n  end\nend\n")
        .write(
            "app/controllers/concerns/shop/prepend_deep.rb",
            "module Shop\n  module PrependDeep\n    WORD = \"w\"\n\n    def label(x = WORD, k: \"k\", **o) = \"d#{x}#{k}(\" + super + \")\"\n  end\nend\n",
        )
        .write(
            "app/controllers/widgets_controller.rb",
            "class WidgetsController < ApplicationController\n  def label = \"own\"\n  alias before label\n\n  prepend PrependPlain\n\n  def show\n    render plain: \"#{label}|#{before}\"\n  end\nend\n",
        )
        .write(
            "app/controllers/stacks_controller.rb",
            "class StacksController < ApplicationController\n  prepend PrependA\n  prepend PrependB\n\n  def show\n    render plain: label\n  end\n\n  private\n\n  def label = \"own\"\nend\n",
        )
        .write("app/controllers/kids_controller.rb", "class KidsController < StacksController\n  def label = \"kid(\" + super + \")\"\nend\n")
        .write("app/controllers/acts_controller.rb", "class ActsController < ApplicationController\n  layout false\n  prepend PrependAct\n\n  def show\n    @own = \"own\"\n  end\nend\n")
        .write("app/views/acts/show.html.erb", "<%= @tag %>,<%= @own %>")
        .write(
            "app/controllers/shop/deep_controller.rb",
            "module Shop\n  class DeepController < ApplicationController\n    prepend PrependDeep\n\n    def show\n      render plain: label(\"1\", k: \"2\", z: \"3\")\n    end\n\n    private\n\n    def label(x = \"d\", k: \"q\", **o) = \"#{x}#{k}#{o[:z]}\"\n  end\nend\n",
        )
        .write("app/controllers/concerns/prepend_block.rb", "module PrependBlock\n  def label = super { \"block\" }\n  def long_label = \"long(\" + super + \")\"\n  def twice(x = nil) = super(super())\nend\n")
        .write(
            "app/controllers/blocks_controller.rb",
            "class BlocksController < ApplicationController\n  prepend PrependBlock\n\n  def show\n    render plain: label + long_label + twice\n  end\n\n  private\n\n  def label = \"own \" + yield\n  def long_label = \"own\"\n  def twice(x = \"base\") = \"own:#{x}\"\nend\n",
        )
        .write(
            "app/controllers/readers_controller.rb",
            "class ReadersController < ApplicationController\n  prepend PrependPlain\n  attr_accessor :label\n\n  def show\n    self.label = \"set\"\n    render plain: label\n  end\nend\n",
        )
        .write(
            TEST,
            r#"require "test_helper"

class WidgetsControllerTest < ActionDispatch::IntegrationTest
  test "a prepended method wins" do
    { "/widgets/show" => "prepended|own", "/stacks/show" => "b(a(own))", "/acts/show" => "mod,own",
      "/deep/show" => "d12(123)", "/readers/show" => "prepended", "/kids/show" => "kid(b(a(own)))",
      "/blocks/show" => "own blocklong(own)own:own:base" }.each do |path, body|
      get path
      assert_response :success
      assert_equal body, response.body.delete("\n")
    end
  end
end
"#,
        )
}
