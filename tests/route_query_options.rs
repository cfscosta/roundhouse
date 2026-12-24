//! A route helper's Array and Hash query options, called from a
//! controller and from a view, render the URL Rails 8.1.4 does
//! (actionpack 8.1.4's `url_helpers`, for the same routes and calls).
#[path = "support/content_tag_options.rs"]
#[allow(dead_code)]
mod content_tag_options;
#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

use roundhouse::project::BuildTarget;
use std::process::Command;

/// `(call, URL)`: L-lines are written in the view, C-lines in the controller.
type Case = (&'static str, &'static str);

const ARRAY: &[Case] = &[
    (r#"comments_index_path(ids: ["1", "2"])"#, "/all_comments?ids%5B%5D=1&ids%5B%5D=2"),
    ("comments_index_path(ids: [1, 2])", "/all_comments?ids%5B%5D=1&ids%5B%5D=2"),
    (r#"comments_index_path(ids: [1, "b"])"#, "/all_comments?ids%5B%5D=1&ids%5B%5D=b"),
    (r#"comments_index_path(ids: ["a b&", "", "[x]"])"#, "/all_comments?ids%5B%5D=a+b%26&ids%5B%5D=&ids%5B%5D=%5Bx%5D"),
    ("comments_index_path(ids: [params[:missing].to_s, 3.to_s])", "/all_comments?ids%5B%5D=&ids%5B%5D=3"),
    ("comments_index_path(ids: [])", "/all_comments"),
    ("comments_index_path", "/all_comments"),
    (r#"comments_index_path(ids: ["1"], page: "2")"#, "/all_comments?ids%5B%5D=1&page=2"),
    (r#"comments_index_path(page: "2")"#, "/all_comments?page=2"),
    (r#"comments_index_path(page: "2", ids: [])"#, "/all_comments?page=2"),
    ("article_path(7, tag_ids: [1, 2])", "/articles/7?tag_ids%5B%5D=1&tag_ids%5B%5D=2"),
];

/// Not on the Ruby family, which writes `ids%5B%5D=` for the nil.
const ARRAY_NIL: &[Case] = &[
    (r#"comments_index_path(ids: ["1", nil])"#, "/all_comments?ids%5B%5D=1&ids%5B%5D"),
];

const HASH: &[Case] = &[
    (r#"domain_allows_path(domain_allow: { domain: "example.com" })"#, "/domain_allows?domain_allow%5Bdomain%5D=example.com"),
    (r#"domain_allows_path(domain_allow: { domain: "a b&c" })"#, "/domain_allows?domain_allow%5Bdomain%5D=a+b%26c"),
    (r#"domain_allows_path(domain_allow: { note: "x", domain: "d" })"#, "/domain_allows?domain_allow%5Bdomain%5D=d&domain_allow%5Bnote%5D=x"),
    (r#"domain_allows_path(domain_allow: { ab: "3", a_b: "2", a: "1" })"#, "/domain_allows?domain_allow%5Ba%5D=1&domain_allow%5Ba_b%5D=2&domain_allow%5Bab%5D=3"),
    ("domain_allows_path(domain_allow: { domain: nil })", "/domain_allows?domain_allow%5Bdomain%5D"),
    (r#"domain_allows_path(domain_allow: { domain: "" })"#, "/domain_allows?domain_allow%5Bdomain%5D="),
    ("domain_allows_path(domain_allow: { on: true, limit: 5, ratio: 1.5 })", "/domain_allows?domain_allow%5Blimit%5D=5&domain_allow%5Bon%5D=true&domain_allow%5Bratio%5D=1.5"),
    ("domain_allows_path(domain_allow: { domain: params[:missing] })", "/domain_allows?domain_allow%5Bdomain%5D"),
    ("domain_allows_path(domain_allow: {})", "/domain_allows"),
    ("domain_allows_path", "/domain_allows"),
    (r#"domain_allows_path(domain_allow: { kind: "x" }, page: "2")"#, "/domain_allows?domain_allow%5Bkind%5D=x&page=2"),
    (r#"domain_allows_path(page: "2")"#, "/domain_allows?page=2"),
    (r#"domain_allows_path(domain_allow: {}, page: "2")"#, "/domain_allows?page=2"),
];

/// real-blog with a page holding every case's URL, once from the view
/// and once from the controller, and the integration test checking it.
fn app(cases: &[Case]) -> emit_and_run::Overlay {
    let mut view = String::new();
    let mut action = String::new();
    let mut renders = Vec::new();
    for (i, (call, url)) in cases.iter().enumerate() {
        action.push_str(&format!("    @link{i} = {call}\n"));
        view.push_str(&format!("<p>C{i}:<%= @link{i} %>;</p>\n"));
        renders.push(format!("C{i}:{};", url.replace('&', "&amp;")));
        // A template reads no `params` on the strict targets yet.
        if !call.contains("params") {
            view.push_str(&format!("<p>L{i}:<%= {call} %>;</p>\n"));
            renders.push(format!("L{i}:{};", url.replace('&', "&amp;")));
        }
    }
    let renders: Vec<&str> = renders.iter().map(String::as_str).collect();
    content_tag_options::app_rendering(&view, &renders)
        .write("app/controllers/probes_controller.rb", &format!("class ProbesController < ApplicationController\n  def show\n{action}  end\nend\n"))
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"all_comments\", to: \"articles#index\", as: :comments_index\n  get \"domain_allows\", to: \"articles#index\", as: :domain_allows\n",
        )
}

fn output(command: &mut Command) -> (bool, String) {
    let out = command.output().unwrap_or_else(|e| panic!("run {command:?}: {e}"));
    (out.status.success(), format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn assert_renders_on_rust(cases: &[Case]) {
    let (emitted, errors) = app(cases).emit(BuildTarget::Rust);
    assert!(errors.is_empty(), "{errors:?}");
    let test = emitted.join("src/tests/probes_controller_test.rs");
    let mut source = std::fs::read_to_string(&test).expect("probes_controller_test.rs");
    source.push_str("\nfn assert_includes(body: String, want: &str) {\n    assert!(body.contains(want), \"missing {want} in {body}\");\n}\n");
    std::fs::write(&test, source).expect("write probe");
    let (ok, log) = output(Command::new("cargo").args(["test", "content_tag_renders"]).env_remove("CARGO_TARGET_DIR").current_dir(&*emitted));
    assert!(ok && log.contains("content_tag_renders ... ok"), "{log}");
}

fn assert_renders_on_typescript(cases: &[Case]) {
    let (emitted, errors) = app(cases).emit(BuildTarget::Typescript);
    assert!(errors.is_empty(), "{errors:?}");
    let (ok, log) = output(Command::new("npm").args(["install", "--silent", "--no-audit", "--no-fund"]).current_dir(&*emitted));
    assert!(ok, "{log}");
    let (ok, log) = output(Command::new("./node_modules/.bin/tsc").arg("--noEmit").current_dir(&*emitted));
    assert!(ok, "{log}");
    let (ok, log) = output(Command::new("./node_modules/.bin/tsx").args(["--test", "test/probes_controller.test.ts"]).current_dir(&*emitted));
    assert!(ok && log.contains("pass 1"), "{log}");
}

/// A call whose Array or Hash the helper would write as one value's
/// text is reported, not emitted with a URL Rails does not write.
fn assert_reported(target: BuildTarget, cases: &[Case]) {
    for (call, option) in cases {
        let (_, errors) = app(&[(call, "")]).emit(target);
        let errors = format!("{errors:?}");
        assert!(errors.contains("route query option") && errors.contains(option), "{target:?} `{call}`: {errors}");
    }
}

const UNRENDERED_ARRAY: &[Case] = &[
    ("comments_index_path(ids: [[1, 2], [3]])", "(ids:)"),
    ("comments_index_path(ids: [Article.new])", "(ids:)"),
    ("comments_index_path(ids: [1, 2].reverse)", "(ids:)"),
];
const UNRENDERED_HASH: &[Case] = &[
    ("domain_allows_path(filter: { names: [1, 2] })", "(filter:)"),
    ("domain_allows_path(filter: { article: Article.new })", "(filter:)"),
];

#[test]
fn an_array_query_option_renders_as_rails_does_on_ruby() {
    app(ARRAY).run_test("test/controllers/probes_controller_test.rb").assert_passes();
}

#[test]
fn an_unrendered_array_query_option_is_reported_on_rust() {
    assert_reported(BuildTarget::Rust, UNRENDERED_ARRAY);
}

#[test]
#[ignore = "requires the Rust toolchain; builds an emitted app"]
fn an_array_query_option_runs_on_rust() {
    assert_renders_on_rust(&[ARRAY, ARRAY_NIL].concat());
}

#[test]
fn a_hash_query_option_renders_as_rails_does_on_ruby() {
    app(HASH).run_test("test/controllers/probes_controller_test.rb").assert_passes();
}

#[test]
fn an_unrendered_query_option_is_reported_on_typescript() {
    assert_reported(BuildTarget::Typescript, &[UNRENDERED_ARRAY, UNRENDERED_HASH].concat());
}

#[test]
fn an_unrendered_hash_query_option_is_reported_on_rust() {
    assert_reported(BuildTarget::Rust, UNRENDERED_HASH);
}

#[test]
#[ignore = "requires the Rust toolchain; builds an emitted app"]
fn a_hash_query_option_runs_on_rust() {
    assert_renders_on_rust(HASH);
}

#[test]
#[ignore = "requires Node; builds an emitted app"]
fn query_options_run_on_typescript() {
    assert_renders_on_typescript(&[ARRAY, ARRAY_NIL, HASH].concat());
}
