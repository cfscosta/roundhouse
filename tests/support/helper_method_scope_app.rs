//! #1690. The expected bodies are Rails 8.1.4's.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/greets_controller_test.rb";

const ROUTES: &str = r#"  root "articles#index"
  get "greets/show", to: "greets#show"
  get "kids/show", to: "kids#show"
  get "kids/own", to: "kids#own"
  get "cons/show", to: "cons#show"
  get "pages/about", to: "pages#about"
"#;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", ROUTES)
        .edit(
            "app/controllers/application_controller.rb",
            "  stale_when_importmap_changes\n",
            "  stale_when_importmap_changes\n\n  helper_method :app_wide\n\n  private\n\n  def app_wide\n    \"wide\"\n  end\n",
        )
        .write(
            "app/controllers/greets_controller.rb",
            "class GreetsController < ApplicationController\n  layout \"greet\"\n  helper_method :greeting, :time_tag\n\n  def show\n  end\n\n  private\n\n  def greeting\n    \"hi\"\n  end\n\n  def time_tag(time, text)\n    @own ||= \"own:\"\n    @own + text.to_s\n  end\nend\n",
        )
        .write("app/controllers/kids_controller.rb", "class KidsController < GreetsController\n  def own\n  end\nend\n")
        .write(
            "app/controllers/concerns/con_greeting.rb",
            "module ConGreeting\n  extend ActiveSupport::Concern\n\n  included do\n    helper_method :con_greeting\n  end\n\n  def con_greeting\n    \"con#{params[:x]}\"\n  end\nend\n",
        )
        .write("app/controllers/cons_controller.rb", "class ConsController < ApplicationController\n  include ConGreeting\n  layout false\n\n  def show\n  end\nend\n")
        .write("app/controllers/pages_controller.rb", "class PagesController < ApplicationController\n  layout false\n\n  def about\n  end\nend\n")
        .write("app/views/layouts/greet.html.erb", "[<%= greeting %>|<%= app_wide %>|<%= yield %>]")
        .write("app/views/shared/_greeting.html.erb", "bar:<%= greeting %>")
        .write("app/views/greets/show.html.erb", "<%= greeting %>,<%= render \"shared/greeting\" %>,<%= time_tag(Time.utc(2026, 1, 2), \"x\") %>")
        .write("app/views/kids/own.html.erb", "kid:<%= greeting %>,<%= render \"shared/greeting\" %>")
        .write("app/views/cons/show.html.erb", "<%= con_greeting %>")
        .write("app/views/pages/about.html.erb", "<%= app_wide %>,<%= time_tag(Time.utc(2026, 1, 2), \"x\") %>")
        .write(
            TEST,
            r#"require "test_helper"

class GreetsControllerTest < ActionDispatch::IntegrationTest
  test "a helper_method is on its own controller's templates" do
    get "/greets/show"
    assert_equal "[hi|wide|hi,bar:hi,own:x]", response.body.delete("\n")
    get "/kids/show"
    assert_equal "[hi|wide|hi,bar:hi,own:x]", response.body.delete("\n")
    get "/kids/own"
    assert_equal "[hi|wide|kid:hi,bar:hi]", response.body.delete("\n")
    get "/cons/show"
    assert_equal "con", response.body.delete("\n")
    get "/pages/about"
    assert_equal "wide,<time datetime=\"2026-01-02T00:00:00Z\">x</time>", response.body.delete("\n")
  end
end
"#,
        )
}
