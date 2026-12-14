//! `I18n.t` written in a template is the gem's own method, not Action
//! View's `t` helper: a missing key answers I18n's "Translation missing:"
//! message (no `translation_missing` span), and an `_html` key is a plain
//! String that the template escapes. Both were lowered as the helper's
//! because the call sat in a view; a bare `t` keeps the helper's span.
//! Expected values are Rails 8.1.4's (i18n 1.15.2) for the same app.

use super::emit_and_run;

const EN_YML: &str = "en:
  probe:
    greet: \"Hello\"
    bold_html: \"<b>Bold</b>\"
";

const VIEW: &str = "<p id=\"static-miss\"><%= I18n.t(\"probe.absent\") %></p>\
<p id=\"runtime-miss\"><%= I18n.t(params[:key] || \"probe.greet\") %></p>\
<p id=\"html-key\"><%= I18n.t(\"probe.bold_html\") %></p>\
<p id=\"helper-miss\"><%= t(\"probe.absent\") %></p>
<h1";

const JSON_VIEW: &str = "json.miss I18n.t(params[:key] || \"probe.greet\")
json.count @articles.size
";

const TEST: &str = "require \"test_helper\"

class ExplicitTranslateControllerTest < ActionDispatch::IntegrationTest
  test \"I18n.t in a template answers as the gem does\" do
    get articles_url(key: \"probe.gone\")
    assert_includes response.body, \"<p id=\\\"static-miss\\\">Translation missing: en.probe.absent</p>\"
    assert_includes response.body, \"<p id=\\\"runtime-miss\\\">Translation missing: en.probe.gone</p>\"
    assert_includes response.body, \"<p id=\\\"html-key\\\">&lt;b&gt;Bold&lt;/b&gt;</p>\"
    assert_includes response.body, \"<p id=\\\"helper-miss\\\"><span class=\\\"translation_missing\\\" title=\\\"translation missing: en.probe.absent\\\">Absent</span></p>\"
  end

  test \"I18n.t in a jbuilder template answers as the gem does\" do
    get articles_url(format: :json, key: \"probe.gone\")
    assert_includes response.body, \"\\\"miss\\\":\\\"Translation missing: en.probe.gone\\\"\"
  end
end
";

fn explicit_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("config/locales/en.yml", EN_YML)
        .edit("app/views/articles/index.html.erb", "<h1", VIEW)
        .write("app/views/articles/index.json.jbuilder", JSON_VIEW)
        .write("test/controllers/explicit_translate_controller_test.rb", TEST)
}

#[test]
fn i18n_t_in_a_template_is_not_the_view_helper() {
    explicit_app().run_test("test/controllers/explicit_translate_controller_test.rb").assert_passes();
}
