//! The Ruby lane of `support/helper_method_scope_app.rs`, and what is refused.

use super::helper_method_scope_app::{TEST, app};

#[test]
fn a_helper_method_is_its_controllers() {
    app().run_test(TEST).assert_passes();
}

fn errors_with(view: &str, body: &str) -> Vec<String> {
    app().write(view, body).check_errors()
}

/// Rails raises NameError for each: no controller that renders the template has the method.
#[test]
fn a_helper_method_of_an_unrelated_controller_is_refused() {
    for (view, body) in [
        ("app/views/pages/about.html.erb", "<%= greeting %>"),
        ("app/views/pages/about.html.erb", "<%= con_greeting %>"),
        ("app/views/pages/about.html.erb", "<%= render \"shared/con\" %>"),
    ] {
        let errors = app().write("app/views/shared/_con.html.erb", "<%= con_greeting %>").write(view, body).check_errors();
        assert!(errors.iter().any(|e| e.contains("no controller that renders this template has it")), "{body}: {errors:?}");
    }
}

#[test]
fn a_helper_method_a_template_may_reach_is_not_refused() {
    for (view, body) in [
        ("app/views/pages/about.html.erb", "<%= render \"shared/greeting\" if params[:greets] %>"),
        ("app/views/pages/about.html.erb", "<%= respond_to?(:greeting) ? greeting : \"none\" %>"),
        ("app/views/pages/_local.html.erb", "<%# locals: (greeting:) %>\n<%= greeting %>"),
    ] {
        let errors = errors_with(view, body);
        assert!(errors.is_empty(), "{body}: {errors:?}");
    }
}

/// The partial's `time_tag` is one controller's in some requests and ActionView's in others.
#[test]
fn a_time_tag_both_kinds_of_controller_render_is_refused() {
    let errors = app()
        .write("app/views/shared/_when.html.erb", "<%= time_tag(Time.utc(2026, 1, 2), \"x\") %>")
        .write("app/views/pages/about.html.erb", "<%= render \"shared/when\" %>")
        .write("app/views/kids/own.html.erb", "<%= render \"shared/when\" %>")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("time_tag not supported") && e.contains("some of the requests")), "{errors:?}");
}

/// Action View has `link_to` in every template, whichever controller declares one of its own.
#[test]
fn a_helper_method_named_like_action_views_is_not_refused_elsewhere() {
    let errors = app()
        .edit("app/controllers/greets_controller.rb", "helper_method :greeting, :time_tag\n", "helper_method :greeting, :time_tag, :link_to\n\n  def link_to(text, url) = text\n")
        .write("app/views/pages/about.html.erb", "<%= link_to \"a\", \"/b\" %>")
        .check_errors();
    assert!(errors.is_empty(), "{errors:?}");
}
