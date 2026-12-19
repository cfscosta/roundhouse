//! `rescue_from` in a concern's `included do` answers for every controller
//! that includes it, as if written there: in its block form, with a
//! handler method, and for an exception the concern itself defines. It was
//! dropped, so the exception reached the client as a 500. The tests pass
//! unchanged in the generated blog on Rails 8.1 (`bin/rails test`).

use super::emit_and_run;

const FILE: &str = "test/controllers/stamps_controller_test.rb";

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/stamp\", to: \"stamps#show\"\n",
        )
        .write(
            "app/controllers/concerns/stamped.rb",
            r#"module Stamped
  extend ActiveSupport::Concern

  class Smudged < StandardError; end

  module Errors
    class Folded < StandardError; end
  end

  included do
    rescue_from(Smudged) { render plain: "smudged: #{it.message}", status: :unprocessable_content }
    rescue_from Errors::Folded, ArgumentError, with: :unreadable
  end

  private

  def unreadable(error)
    render plain: "unreadable: #{error.message}", status: :bad_request
  end
end
"#,
        )
        .write(
            "app/controllers/stamps_controller.rb",
            r#"class StampsController < ApplicationController
  include Stamped

  def show
    raise Smudged, "ink" if params[:ink]
    raise ArgumentError, "torn" if params[:torn]
    raise Errors::Folded, "twice" if params[:folded]
    render plain: "stamped"
  end
end
"#,
        )
        .write(
            FILE,
            r#"require "test_helper"

class StampsControllerTest < ActionDispatch::IntegrationTest
  test "what nothing raises is answered by the action" do
    get "/stamp"
    assert_response :success
    assert_equal "stamped", response.body
  end

  test "an exception of the concern's own is answered by its block" do
    get "/stamp", params: { ink: "1" }
    assert_response :unprocessable_content
    assert_equal "smudged: ink", response.body
  end

  test "and one by the method it names" do
    get "/stamp", params: { torn: "1" }
    assert_response :bad_request
    assert_equal "unreadable: torn", response.body
    get "/stamp", params: { folded: "1" }
    assert_equal "unreadable: twice", response.body
  end
end
"#,
        )
}

#[test]
fn a_concerns_rescue_from_answers_for_its_includers() {
    app().run_test(FILE).assert_passes();
}
