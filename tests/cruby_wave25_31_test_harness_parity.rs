//! CRuby test harness & assertion parity:
//! - inlined assertions and `flunk` raise `Minitest::Assertion` on CRuby
//! - `assert_raises` catches `Minitest::Assertion` and raises it when nothing raised
//! - deferred malformed JSON body parsing (`RoundhouseBadJsonParams`) so raw_post endpoints run while params readers 400
//! - filtered request start logging in `CrubyControllerInstrumentation`
//! - `css_select` reading `document_root_element` inside nested `assert_select`
//! - `ActiveSupport::ErrorReporter#log_unsubscribed` silence in test env
//! - `Model.stub(:where, ...)` intercepting compiler-lowered `Relation.new(Model).where(...)`
//! - scoped `has_many` `.create!` preserved on CRuby tests
//! - `ActionView::TestCase#setup` delegating `controller_path` to the test instance
#[path = "support/emit_and_run.rs"]
mod emit_and_run;

#[test]
fn cruby_test_harness_and_assertions_parity() {
    let app = emit_and_run::empty_app()
        .write(
            "db/schema.rb",
            r#"ActiveRecord::Schema.define(version: 1) do
  create_table :authors do |t|
    t.string :name
  end
  create_table :posts do |t|
    t.integer :author_id
    t.string :title
    t.string :status
  end
end
"#,
        )
        .write(
            "config/application.rb",
            "module TestApp\n  class Application < Rails::Application\n  end\nend\n",
        )
        .write(
            "config/initializers/filter_parameter_logging.rb",
            "Rails.application.config.filter_parameters += [ :secret ]\n",
        )
        .write(
            "config/routes.rb",
            r#"Rails.application.routes.draw do
  post "/rpc", to: "rpc#create"
  post "/echo", to: "rpc#echo"
  get "/page", to: "rpc#page"
end
"#,
        )
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write(
            "app/models/author.rb",
            r#"class Author < ApplicationRecord
  has_many :posts
  has_many :published_posts, -> { where(status: "published") }, class_name: "Post"
end
"#,
        )
        .write(
            "app/models/post.rb",
            r#"class Post < ApplicationRecord
  belongs_to :author
end
"#,
        )
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write(
            "app/controllers/rpc_controller.rb",
            r#"class RpcController < ApplicationController
  def create
    raw = request.raw_post
    render json: { raw: raw }, status: 200
  end

  def echo
    render json: { name: params[:name] }, status: 200
  end

  def page
    render html: "<html><body><header id='top'>Top</header><div class='box'><span class='inner'>Hi</span></div></body></html>".html_safe
  end
end
"#,
        )
        .write(
            "test/controllers/rpc_controller_test.rb",
            r##"require "test_helper"

class RpcControllerTest < ActionDispatch::IntegrationTest
  test "inlined assertions and flunk raise Minitest::Assertion" do
    err = assert_raises(Minitest::Assertion) { assert false }
    assert_kind_of Minitest::Assertion, err

    err2 = assert_raises(Minitest::Assertion) { flunk "boom" }
    assert_equal "boom", err2.message

    err3 = assert_raises(Minitest::Assertion) { assert_raises(ArgumentError) { 1 + 1 } }
    assert_kind_of Minitest::Assertion, err3
  end

  test "malformed json defers BadRequest until params is read" do
    post "/rpc", params: "{not json", headers: { "CONTENT_TYPE" => "application/json" }
    assert_response :success
    assert_includes response.body, "{not json"

    post "/echo", params: "{not json", headers: { "CONTENT_TYPE" => "application/json" }
    assert_response :bad_request
  end

  test "request start logging filters sensitive parameters" do
    lines = []
    Rails.logger.stub(:info, ->(msg) { lines << msg.to_s }) do
      get "/page?secret=topsecret&public=ok"
    end
    logged = lines.join("\n")
    assert_includes logged, "Started GET"
    assert_includes logged, "public=ok"
    assert_not_includes logged, "topsecret"
  end

  test "css_select searches document root inside nested assert_select" do
    get "/page"
    assert_response :success
    assert_select ".box" do
      assert_select ".inner", "Hi"
      assert_select "#top", 0
      assert_equal 1, css_select("#top").length
    end
  end

  test "ErrorReporter does not leak unsubscribed errors to logger" do
    lines = []
    Rails.logger.stub(:error, ->(msg) { lines << msg.to_s }) do
      Rails.logger.stub(:warn, ->(msg) { lines << msg.to_s }) do
        Rails.error.report(StandardError.new("SUPER_SECRET_LEAK"))
      end
    end
    assert_not_includes lines.join("\n"), "SUPER_SECRET_LEAK"
  end

  test "Model.stub(:where) intercepts lowered Relation.where chains and forwards kwargs" do
    seen = nil
    Post.stub(:where, ->(status:) { seen = status; [] }) do
      result = Post.where(status: "draft").to_a
      assert_equal [], result
    end
    assert_equal "draft", seen
  end

  test "scoped has_many create! preserves scope attributes in tests" do
    author = Author.create!(name: "Ada")
    post_rec = author.published_posts.create!(title: "Hello")
    assert_equal author.id, post_rec.author_id
    assert_equal "published", post_rec.status
  end
end
"##,
        )
        .write(
            "test/helpers/view_path_helper_test.rb",
            r#"require "test_helper"

class ViewPathHelperTest < ActionView::TestCase
  test "delegates controller_path defined on test case" do
    define_singleton_method(:controller_path) { "custom/sections" }
    assert_equal "custom/sections", ActionController::Current.controller.controller_path
  end
end
"#,
        );

    let run = app.run_tests(&[
        "test/controllers/rpc_controller_test.rb",
        "test/helpers/view_path_helper_test.rb",
    ]);
    run.assert_passes();
}
