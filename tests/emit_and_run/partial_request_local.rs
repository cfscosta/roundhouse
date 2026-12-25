//! A partial passed a local named like a view-context reader (such as a
//! partial forwarded a domain object as `request:` by an outer partial) reads
//! that local, as Rails mixes the readers beneath a template's locals. The
//! analysis typed `request.pieces` against `ActionDispatch::Request` (the
//! helper), and the Ruby emit read
//! `ActionController::Current.request.pieces`.

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/views/articles/_detail.html.erb", "<% request = @article %>\n<%= render \"articles/choices\", request: request %>\n")
        .write("app/views/articles/_choices.html.erb", "<%= render \"articles/steps\", request: request, session: \"s\" %>\n")
        .write("app/views/articles/_steps.html.erb", "<p id=\"steps\"><%= request.title %>|<%= session %></p>\n")
        .edit(
            "app/views/articles/show.html.erb",
            "<% content_for :title, \"Showing article\" %>\n",
            "<% content_for :title, \"Showing article\" %>\n<%= render \"articles/detail\" %>\n",
        )
}

#[test]
fn a_partial_local_named_request_is_the_local() {
    let errors = app().check_errors();
    assert!(!errors.iter().any(|e| e.contains("ActionDispatch::Request")), "{errors:?}");
    let test = r#"require "test_helper"

class StepsControllerTest < ActionDispatch::IntegrationTest
  test "the request local is the record" do
    article = articles(:one)
    get article_url(article)
    assert_response :success
    assert_includes response.body, %(<p id="steps">#{article.title}|s</p>)
  end
end
"#;
    app().write("test/controllers/steps_controller_test.rb", test).run_test("test/controllers/steps_controller_test.rb").assert_passes();
}
