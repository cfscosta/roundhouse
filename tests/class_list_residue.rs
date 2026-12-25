//! #1792: outside the ruby family, a `class:` Array piece whose text the types don't settle is refused, not emitted as
//! a call to the `class_names` those runtimes don't have. What the types do settle is not refused.

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

use roundhouse::project::BuildTarget;

fn errors(view: &str, target: BuildTarget) -> Vec<String> {
    let app = emit_and_run::real_blog().edit(
        "app/views/articles/index.html.erb",
        "<% content_for :title, \"Articles\" %>\n",
        &format!("<% content_for :title, \"Articles\" %>\n{view}\n"),
    );
    app.emit(target).1.iter().map(|e| e.to_string()).collect()
}

#[test]
fn a_piece_of_unsettled_text_is_refused() {
    let views = [
        "<%= content_tag :p, \"b\", class: [\"btn\", @articles.empty?] %>",
        "<%= link_to \"l\", \"/x\", class: [\"btn\", { @articles => true }] %>",
    ];
    for view in views {
        for target in [BuildTarget::Typescript, BuildTarget::Python, BuildTarget::Go, BuildTarget::Rust, BuildTarget::Crystal] {
            let errors = errors(view, target);
            assert!(errors.iter().any(|e| e.contains("class_array not supported")), "{target:?} {view}: {errors:?}");
        }
        let errors = errors(view, BuildTarget::Ruby);
        assert!(!errors.iter().any(|e| e.contains("class_array")), "{errors:?}");
    }
}

#[test]
fn a_piece_of_known_text_is_not_refused() {
    let view = "<% x = \"a\" %><% cs = [\"p\", \"q\"] %><%= content_tag :p, \"b\", class: [\"btn\", x, cs, (\"y\" if x == \"a\"), { on: x == \"a\" }] %>\n<%= content_tag :p, \"b\", class: params[:kind] %>";
    for target in [BuildTarget::Typescript, BuildTarget::Python, BuildTarget::Go, BuildTarget::Rust, BuildTarget::Crystal] {
        let errors = errors(view, target);
        assert!(errors.is_empty(), "{target:?}: {errors:?}");
    }
}
