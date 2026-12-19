//! `format.js` in a `respond_to`: the action's `.js.erb` rendered as `text/javascript`, refused after it renders for a
//! GET no XMLHttpRequest asked for (Rails' `verify_same_origin_request`, which `protect_from_forgery` appends). The
//! expected answers are Rails 8.1.4's for the same controller and template under `load_defaults 8.1`: an XHR GET and an
//! `Accept: text/javascript` XHR answer the template, `j` escaping for the script and `<%= %>` escaping that again
//! (`alert("a \&quot;q\&quot; t")`); a plain GET of the same URL answers 422. Shared by `emit_and_run::format_js`
//! (ruby) and the Spinel lane.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "app/controllers/articles_controller.rb",
            "  def show\n  end\n",
            "  def show\n    respond_to do |format|\n      format.html\n      format.js\n    end\n  end\n",
        )
        .write("app/views/articles/show.js.erb", "alert(\"<%= j @article.title %>\");\n")
        .write(TEST, TEST_BODY)
}

pub const TEST: &str = "test/controllers/format_js_controller_test.rb";

const TEST_BODY: &str = r#"require "test_helper"

class FormatJsControllerTest < ActionDispatch::IntegrationTest
  setup do
    @article = articles(:one)
    @article.update!(title: %(a "q" t))
  end

  test "an XHR GET renders the action's js template as text/javascript" do
    get article_url(@article, format: :js), xhr: true
    assert_response :success
    assert_equal "text/javascript; charset=utf-8", response.content_type
    assert_equal %(alert("a \\&quot;q\\&quot; t");\n), response.body
  end

  test "an XHR asking for text/javascript gets the js template" do
    get article_url(@article), headers: { "Accept" => "text/javascript" }, xhr: true
    assert_response :success
    assert_equal "text/javascript; charset=utf-8", response.content_type
  end

  test "a GET no XMLHttpRequest asked for is refused after it renders" do
    get article_url(@article, format: :js)
    assert_response 422
  end

  test "the html arm still answers html" do
    get article_url(@article)
    assert_response :success
    assert_equal "text/html; charset=utf-8", response.content_type
  end
end
"#;
