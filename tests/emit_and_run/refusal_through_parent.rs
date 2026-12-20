//! A `before_action` that says no through a method of a parent controller,
//! or a public one no route reaches, halts the chain as one that renders by
//! itself does; so do a block that says no through a method of its own
//! controller, a filter whose `super` says no, and one that asks the
//! framework's `verify_authenticity_token`. The action ran anyway, after the
//! answer had been sent. Under `with: :null_session` and `:reset_session`
//! that check refuses nothing: the action runs with an empty session, also
//! where a parent with another strategy has the method that asks. The tests
//! pass unchanged in the generated blog on Rails 8.1 (`bin/rails test`).

use super::emit_and_run;

const FILE: &str = "test/controllers/renamings_controller_test.rb";

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  patch \"/renaming\", to: \"renamings#update\"\n  patch \"/recaption\", to: \"recaptions#update\"\n  patch \"/import\", to: \"imports#update\"\n  patch \"/export\", to: \"exports#update\"\n  patch \"/hook\", to: \"hooks#update\"\n  patch \"/ping\", to: \"pings#update\"\n  patch \"/letter\", to: \"letters#update\"\n  patch \"/parcel\", to: \"parcels#update\"\n  get \"/sign_in\", to: \"hooks#sign_in\"\n",
        )
        .write(
            "app/controllers/office_controller.rb",
            r#"class OfficeController < ApplicationController
  private

  def turn_away
    head :not_found
  end

  def only_when_paid
    head :payment_required if params[:unpaid]
  end
end
"#,
        )
        .write(
            "app/controllers/renamings_controller.rb",
            r#"class RenamingsController < OfficeController
  before_action :only_by_editors, :only_while_open, :only_when_paid

  def close_up
    head :gone
  end

  def update
    Article.order(:id).first.update!(title: "Renamed")
    render plain: "renamed"
  end

  private

  def only_by_editors
    turn_away unless params[:as] == "editor"
  end

  def only_while_open
    close_up if params[:closed]
  end

  def only_when_paid
    super
  end
end
"#,
        )
        .write(
            "app/controllers/recaptions_controller.rb",
            r#"class RecaptionsController < ApplicationController
  before_action { refuse unless params[:as] == "editor" }

  def update
    Article.order(:id).first.update!(title: "Recaptioned")
    render plain: "recaptioned"
  end

  private

  def refuse
    head :forbidden
  end
end
"#,
        )
        .write(
            "app/controllers/imports_controller.rb",
            r#"class ImportsController < ApplicationController
  protect_from_forgery with: :exception

  def update
    Article.order(:id).first.update!(title: "Imported")
    render plain: "imported"
  end

  private

  def verify_authenticity_token
    super unless params[:key] == "secret"
  end
end
"#,
        )
        .write(
            "app/controllers/exports_controller.rb",
            r#"class ExportsController < ApplicationController
  skip_before_action :verify_authenticity_token
  before_action :with_a_token_or_a_key

  def update
    Article.order(:id).first.update!(title: "Exported")
    render plain: "exported"
  end

  private

  def with_a_token_or_a_key
    verify_authenticity_token unless params[:key] == "secret"
  end
end
"#,
        )
        .write(
            "app/controllers/hooks_controller.rb",
            r#"class HooksController < ApplicationController
  protect_from_forgery with: :null_session
  before_action :find_article

  def sign_in
    session[:who] = "ann"
    head :ok
  end

  def update
    @article.update!(title: "Hooked by #{session[:who] || "nobody"}")
    head :ok
  end

  private

  def find_article
    @article = Article.order(:id).first
    head :not_found if @article.nil?
  end

  def verify_authenticity_token
    super unless params[:key] == "secret"
  end
end
"#,
        )
        .write(
            "app/controllers/pings_controller.rb",
            r#"class PingsController < ApplicationController
  protect_from_forgery with: :reset_session
  skip_before_action :verify_authenticity_token
  before_action :with_a_token_or_a_key
  before_action { turn_away if params[:late] }

  def update
    Article.order(:id).first.update!(title: "Pinged by #{session[:who] || "nobody"}")
    redirect_to root_path
  end

  private

  def turn_away = head(:gone)

  def with_a_token_or_a_key
    verify_authenticity_token unless params[:key] == "secret"
  end
end
"#,
        )
        .write(
            "app/controllers/counters_controller.rb",
            r##"class CountersController < ApplicationController
  protect_from_forgery with: :null_session

  private

  def verify_authenticity_token
    super unless params[:key] == "secret"
  end

  def stamp(name)
    Article.order(:id).first.update!(title: "#{name} by #{session[:who] || "nobody"}")
    head :ok
  end
end
"##,
        )
        .write(
            "app/controllers/letters_controller.rb",
            "class LettersController < CountersController\n  def update = stamp(\"Letter\")\nend\n",
        )
        .write(
            "app/controllers/parcels_controller.rb",
            "class ParcelsController < CountersController\n  protect_from_forgery with: :exception\n\n  def update = stamp(\"Parcel\")\nend\n",
        )
        .write(
            FILE,
            r#"require "test_helper"

class RenamingsControllerTest < ActionDispatch::IntegrationTest
  test "a refusal made through the parent's method changes nothing" do
    before = Article.order(:id).first.title
    patch "/renaming"
    assert_response :not_found
    assert_equal before, Article.order(:id).first.title
  end

  test "a refusal made through a public method changes nothing" do
    before = Article.order(:id).first.title
    patch "/renaming", params: { as: "editor", closed: "1" }
    assert_response :gone
    assert_equal before, Article.order(:id).first.title
  end

  test "a refusal made by the parent's method of the same name changes nothing" do
    before = Article.order(:id).first.title
    patch "/renaming", params: { as: "editor", unpaid: "1" }
    assert_response :payment_required
    assert_equal before, Article.order(:id).first.title
  end

  test "a block that refuses through its controller's method changes nothing" do
    before = Article.order(:id).first.title
    patch "/recaption"
    assert_response :forbidden
    assert_equal before, Article.order(:id).first.title
  end

  test "a forged request that the app's own check passes on changes nothing" do
    asking_for_a_token do
      before = Article.order(:id).first.title
      patch "/import"
      assert_response :unprocessable_content
      patch "/export"
      assert_response :unprocessable_content
      assert_equal before, Article.order(:id).first.title
      patch "/import", params: { key: "secret" }
      assert_response :success
      assert_equal "Imported", Article.order(:id).first.title
      patch "/export", params: { key: "secret" }
      assert_response :success
      assert_equal "Exported", Article.order(:id).first.title
    end
  end

  test "a check that only takes the session away does not stop the action" do
    asking_for_a_token do
      get "/sign_in"
      patch "/hook"
      assert_response :ok
      assert_equal "", response.body
      assert_equal "Hooked by nobody", Article.order(:id).first.title
      patch "/hook", params: { key: "secret" }
      assert_response :ok
      assert_equal "Hooked by ann", Article.order(:id).first.title
      patch "/ping", params: { late: "1" }
      assert_response :gone
      assert_equal "Hooked by ann", Article.order(:id).first.title
      get "/sign_in"
      patch "/ping"
      assert_redirected_to root_path
      assert_equal "Pinged by nobody", Article.order(:id).first.title
    end
  end

  test "a check in the parent answers by the strategy of the controller that runs" do
    asking_for_a_token do
      get "/sign_in"
      patch "/parcel"
      assert_response :unprocessable_content
      patch "/parcel", params: { key: "secret" }
      assert_response :ok
      assert_equal "Parcel by ann", Article.order(:id).first.title
      patch "/letter"
      assert_response :ok
      assert_equal "Letter by nobody", Article.order(:id).first.title
    end
  end

  test "who is let through reaches the action" do
    patch "/renaming", params: { as: "editor" }
    assert_response :success
    assert_equal "Renamed", Article.order(:id).first.title
    patch "/recaption", params: { as: "editor" }
    assert_response :success
    assert_equal "Recaptioned", Article.order(:id).first.title
  end

  private

  def asking_for_a_token
    ActionController::Base.allow_forgery_protection = true
    yield
  ensure
    ActionController::Base.allow_forgery_protection = false
  end
end
"#,
        )
}

#[test]
fn a_filter_that_refuses_through_another_method_halts() {
    app().run_test(FILE).assert_passes();
}
