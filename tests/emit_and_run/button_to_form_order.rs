//! `button_to`'s form is written as ActionView 8.1 writes it: `class`, `method`, `action` (no token: the test
//! environment turns forgery protection off, as Rails' does). The lowering writes the form's attributes in the order it
//! evaluates them, so a computed
//! `form_class:` keeps the url ahead of it, as Ruby evaluates the call: a class that changes what the url reads must
//! not reach the url. The GET button has no token, so its url is evaluated once.
use super::emit_and_run;

const TEST: &str = "test/controllers/form_orders_controller_test.rb";

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"/form_orders\", to: \"form_orders#index\"\n")
        .write("app/controllers/form_orders_controller.rb", "class FormOrdersController < ApplicationController\n  def index\n  end\nend\n")
        .write(
            "app/views/form_orders/index.html.erb",
            "<%= button_to \"Go\", \"/b\", form_class: \"f\" %>\n\
             <%= button_to \"G\", \"/g\", method: :get, form_class: \"k\" %>\n\
             <% k = \"cd\" %><%= button_to \"L\", \"/l\", form_class: k %>\n\
             <% n = 1 %><%= button_to \"Next\", \"/b?n=#{n}\", method: :get, form_class: (n += 1).to_s %>\n\
             <% m = 1 %><%= button_to \"P\", \"/p?m=#{m}\", form_class: (m += 10).to_s %>\n",
        )
        .write(
            TEST,
            r#"require "test_helper"

class FormOrdersControllerTest < ActionDispatch::IntegrationTest
  test "button_to writes Rails' form, and its url as Ruby evaluates it" do
    get "/form_orders"
    assert_response :success
    assert_includes response.body, %(<form class="f" method="post" action="/b"><button type="submit">Go</button></form>)
    assert_includes response.body, %(<form class="k" method="get" action="/g"><button type="submit">G</button></form>)
    assert_includes response.body, %(<form class="cd" method="post" action="/l"><button type="submit">L</button></form>)
    assert_includes response.body, %(action="/b?n=1")
    assert_includes response.body, %(method="get" class="2")
    refute_includes response.body, %(action="/b?n=2")
    assert_includes response.body, %(action="/p?m=1")
    assert_includes response.body, %(method="post" class="11")
    refute_includes response.body, %(action="/p?m=11")
  end
end
"#,
        )
}

#[test]
fn button_to_writes_rails_form_and_its_url_as_ruby_evaluates_it() {
    app().run_test(TEST).assert_passes();
}
