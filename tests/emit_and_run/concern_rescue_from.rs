//! `rescue_from` in a concern's `included do` answers for every controller
//! that includes it, as if written there: in its block form, with a
//! handler method (its own, the includer's or one above it), and for an
//! exception that the concern or the namespace around it defines. It was
//! dropped, so the exception reached the client as a 500. The last handler
//! registered goes first: `include A, B` registers B's ahead of A's, and a
//! subclass that includes the concern once more registers nothing. The
//! tests pass unchanged in the generated blog on Rails 8.1
//! (`bin/rails test`).

use super::emit_and_run;

const FILE: &str = "test/controllers/stamps_controller_test.rb";

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/stamp\", to: \"stamps#show\"\n  get \"/franked\", to: \"franked#show\"\n  get \"/ledger\", to: \"ledgers#show\"\n",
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
    rescue_from(FloatDomainError) { render plain: "stamped: domain", status: :bad_request }
  end

  private

  def unreadable(error)
    render plain: "unreadable: #{error.message}", status: :bad_request
  end
end
"#,
        )
        .edit(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\n",
            "class ApplicationController < ActionController::Base\n  def overdue(error) = render(plain: \"overdue: #{error.message}\", status: :gone)\n  private :overdue\n\n",
        )
        .write("app/models/postal/torn.rb", "class Postal::Torn < StandardError\nend\n")
        .write(
            "app/controllers/concerns/postal/sorted.rb",
            r#"module Postal
  module Sorted
    extend ActiveSupport::Concern

    included do
      rescue_from(Torn) { |error| render plain: "sorted: #{error.message}", status: :conflict }
      rescue_from KeyError, with: :overdue
      rescue_from(IOError) { render plain: "sorted io", status: :conflict }
    end
  end
end
"#,
        )
        .write(
            "app/controllers/concerns/weighed.rb",
            r#"module Weighed
  extend ActiveSupport::Concern

  included do
    rescue_from(IOError) { render plain: "weighed io", status: :conflict }
  end
end
"#,
        )
        .write(
            "app/controllers/ledgers_controller.rb",
            r#"class LedgersController < ApplicationController
  include Weighed, Postal::Sorted

  def show
    raise Postal::Torn, "page" if params[:torn]
    raise KeyError, "since May" if params[:late]
    raise IOError, "closed" if params[:closed]
    render plain: "ledger"
  end
end
"#,
        )
        .write(
            "app/controllers/franked_controller.rb",
            r#"class FrankedController < StampsController
  include Stamped

  private

  def unreadable
    render plain: "franked: unreadable", status: :bad_request
  end
end
"#,
        )
        .write(
            "app/controllers/stamps_controller.rb",
            r#"class StampsController < ApplicationController
  include Stamped
  rescue_from(RangeError) { render plain: "out of range", status: :bad_request }

  def show
    raise FloatDomainError, "far" if params[:far]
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

  test "one the concern's namespace defines is found from another" do
    get "/ledger", params: { torn: "1" }
    assert_response :conflict
    assert_equal "sorted: page", response.body
  end

  test "a handler method above the includer is given the exception" do
    get "/ledger", params: { late: "1" }
    assert_response :gone
    assert_equal "overdue: since May", response.body
  end

  test "of two concerns in one include the first one's handler wins" do
    get "/ledger", params: { closed: "1" }
    assert_equal "weighed io", response.body
  end

  test "a subclass that includes it again registers nothing anew" do
    get "/franked", params: { far: "1" }
    assert_equal "out of range", response.body
  end

  test "and its own method answers without the exception it does not take" do
    get "/franked", params: { torn: "1" }
    assert_response :bad_request
    assert_equal "franked: unreadable", response.body
  end
end
"#,
        )
}

#[test]
fn a_concerns_rescue_from_answers_for_its_includers() {
    app().run_test(FILE).assert_passes();
}
