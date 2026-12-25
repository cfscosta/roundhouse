use super::base_helpers_app::{app, script};
use super::emit_and_run;
use roundhouse::project::BuildTarget;

#[test]
fn helpers_reached_from_a_model_answer_as_action_view_does() {
    app().run_ruby(&script()).assert_passes();
}

#[test]
fn a_page_writes_the_models_markup_unescaped() {
    app()
        .edit("app/views/articles/show.html.erb", "<h1 class=\"font-bold text-4xl\"><%= @article.title %></h1>", "<h1><%= Article.fz_tag_span(\"<i>\") %></h1>")
        .write(
            "test/controllers/base_helpers_controller_test.rb",
            "require \"test_helper\"\n\nclass BaseHelpersControllerTest < ActionDispatch::IntegrationTest\n  test \"markup\" do\n    get article_url(articles(:one))\n    assert_includes response.body, '<h1><span class=\"c\">&lt;i&gt;</span></h1>'\n  end\nend\n",
        )
        .run_test("test/controllers/base_helpers_controller_test.rb")
        .assert_passes();
}

#[test]
fn a_form_with_no_lowering_is_refused() {
    let errors = |call: &str, target: BuildTarget| {
        emit_and_run::real_blog()
            .edit("app/models/article.rb", "  has_many :comments", &format!("  def self.probe(text)\n    ActionController::Base.helpers.{call}\n  end\n\n  has_many :comments"))
            .emit(target)
            .1
    };
    for call in [
        "render(\"articles/article\")",
        "render(plain: text)",
        "render(html: text, layout: \"x\")",
        "tag.blorp(text)",
        "tag.span(text, { text => \"x\" })",
        "tag.span(text, data: { text => \"x\" })",
        "simple_format(text, {}, sanitize_options: { tags: %w[b] })",
        "simple_format(text, {}, sanitize: text.empty?)",
    ] {
        let errors = errors(call, BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("ActionController::Base.helpers")), "{call}: {errors:?}");
    }
    for target in [BuildTarget::Typescript, BuildTarget::Go] {
        for call in ["tag.span(text)", "simple_format(text)", "render(html: text)"] {
            let errors = errors(call, target);
            assert!(errors.iter().any(|e| e.contains("ActionController::Base.helpers")), "{target:?} {call}: {errors:?}");
        }
    }
}
