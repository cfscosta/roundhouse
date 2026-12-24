//! `compact_blank` and `pluck` on what a request parameter held. The expected values are Rails 8.1.4's own.

use super::emit_and_run::{Overlay, real_blog};

pub fn app() -> Overlay {
    real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"/picks\" => \"picks#show\"\n")
        .write(
            "app/controllers/picks_controller.rb",
            r#"class PicksController < ApplicationController
  def show
    ids = params[:q][:ids].compact_blank.map(&:to_i)
    names = params[:q][:rows].pluck(:name)
    key = :id
    pairs = params[:q][:rows].pluck(key, "name")
    keys = [:id, "name"]
    raise "splat" unless params[:q][:rows].pluck(*keys) == pairs
    raise "index" unless params[:q][:ids].compact_blank.pluck(0) == ["1", "3"]
    one = [:name]
    raise "one key" unless params[:q][:rows].pluck(*one).map { |name| name.upcase } == ["A", "B"]
    cities = params[:q][:rows].pluck(:at).map { |at| at[:city] }
    raise "nested #{cities.inspect}" unless cities == ["x", "y"]
    kept = params[:q][:h].compact_blank
    render plain: [ids.sum, names.join("+"), pairs.map { |pair| pair.join(":") }.join("+"), kept.keys.join("+")].join(",")
  end
end
"#,
        )
        .write(
            "test/controllers/picks_controller_test.rb",
            r#"require "test_helper"

class PicksControllerTest < ActionDispatch::IntegrationTest
  test "picks" do
    get "/picks", params: { q: { ids: ["1", "", "3"], rows: [{ id: "7", name: "a", at: { city: "x" } }, { id: "8", name: "b", at: { city: "y" } }], h: { a: "1", b: "" } } }
    assert_equal "4,a+b,7:a+8:b,a", response.body
  end
end
"#,
        )
}

pub const TEST: &str = "test/controllers/picks_controller_test.rb";
