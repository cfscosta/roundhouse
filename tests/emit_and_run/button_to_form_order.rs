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

const COMPUTED_TEST: &str = "test/controllers/computed_buttons_controller_test.rb";

/// A label and a url computed as Strings, which the inline form declines (both run code, and its markup writes the
/// url first): the runtime `button_to_raw` writes them, POST and GET, as ActionView 8.1 does, the label evaluated
/// before the url and escaped once (a safe `h(x)` part kept as it is), the options kept. The view module defines no
/// `button_to`, so a call left bare raised NoMethodError.
fn computed_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"/computed_buttons\", to: \"computed_buttons#index\"\n")
        .write("app/controllers/computed_buttons_controller.rb", "class ComputedButtonsController < ApplicationController\n  def index\n  end\nend\n")
        .write(
            "app/views/computed_buttons/index.html.erb",
            "<% a = \"x\" %><%= button_to(\"Go\" + a, \"/b?n=\" + a.length.to_s) %>\n\
             <%= button_to(\"Go\" + a, \"/g?n=\" + a.length.to_s, method: :get) %>\n\
             <% n = 1 %><%= button_to(\"N\" + (n += 1).to_s, \"/n?n=\" + n.to_s) %>\n\
             <% lt = \"<\" %><%= button_to(h(lt) + \"&\", \"/e?x=\" + lt.length.to_s, form_class: \"f\") %>\n\
             <%= button_to(\"Go\" + a, articles_path + \"?n=1\") %>\n",
        )
        .write(
            COMPUTED_TEST,
            r#"require "test_helper"

class ComputedButtonsControllerTest < ActionDispatch::IntegrationTest
  test "a computed label and url go to the runtime button_to" do
    get "/computed_buttons"
    assert_response :success
    assert_includes response.body, %(<form class="button_to" method="post" action="/b?n=1"><button type="submit">Gox</button></form>)
    assert_includes response.body, %(<form class="button_to" method="get" action="/g?n=1"><button type="submit">Gox</button></form>)
    assert_includes response.body, %(<form class="button_to" method="post" action="/n?n=2"><button type="submit">N2</button></form>)
    assert_includes response.body, %(<form class="f" method="post" action="/e?x=1"><button type="submit">&lt;&amp;</button></form>)
    assert_includes response.body, %(<form class="button_to" method="post" action="/articles?n=1"><button type="submit">Gox</button></form>)
  end
end
"#,
        )
}

#[test]
fn a_computed_label_and_url_go_to_the_runtime_button_to() {
    computed_app().run_test(COMPUTED_TEST).assert_passes();
}
