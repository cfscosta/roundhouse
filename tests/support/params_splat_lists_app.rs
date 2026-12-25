//! The app `tests/emit_and_run/params_splat_lists.rs` and its Spinel twin share: splatted key lists no literal spells, and
//! a `merge` block, on a `params.permit(...)` result (#2293).

use super::emit_and_run;

const CONTROLLER: &str = r#"class SplatListsController < ApplicationController
  KEYS = %w[title fallback].freeze

  def fetches
    keys = %w[title]
    render plain: [
      permitted_body.fetch(*[*%w[title fallback]]),
      params.permit(%w[body]).fetch(*"title fallback".split(" ")),
      params.permit(%w[body]).fetch(*KEYS),
      params.permit(%w[body]).fetch(*keys, "last"),
      params.permit(%w[body]).fetch(*[*keys, "last"]),
      permitted_body.fetch(*keys, "last"),
      params.permit(%w[title]).fetch(*keys, "last")
    ].join(",")
  end

  def no_keys
    keys = %w[title].reject { |k| k == "title" }
    render plain: [params.permit(%w[body]).fetch(*keys, "body"), empty_fetch(keys)].join(",")
  end

  def one_key
    keys = %w[title]
    render plain: [
      params.permit(%w[title]).key?(*keys),
      params.permit(%w[title])[*keys],
      permitted_body.key?(*keys),
      permitted_body[*%w[body]],
      permitted_body.fetch(:body),
      params.permit(%w[title]).dig(*%w[title])
    ].join(",")
  end

  def lists
    key = "title"
    render plain: [
      params.permit(:title, :body).except(*[key]),
      params.permit(:title, :body).except(*[key, "body"]),
      params.permit(:title, :body).slice(*[key, :title])
    ].map { |attrs| attrs.to_h.keys.map(&:to_s).join("+") }.join(",")
  end

  def blocks
    key = "title"
    render plain: [
      params.permit(:title).merge(title: "m") { |_key, old, new| old + new }.to_h.values.join("+"),
      params.permit(:title).merge(title: "m") { |_key, _old, _new| break({ title: "broke" }) }.except(key).to_h.size,
      params.permit(:body).reverse_merge(body: "m", title: "d") { |_key, old, new| old + new }.to_h.values.join("+"),
      permitted_body.merge(body: "m") { |_key, old, new| old + new }.to_h.values.join("+"),
      params.fetch(:entry).permit(:title).to_h { |name, value| [name, value] }.merge("title" => "m") { |_key, old, new| old + new }.values.join("+")
    ].join(",")
  end

  private

  def permitted_body = params.permit(:body)

  def empty_fetch(keys)
    params.permit(%w[body]).fetch(*keys)
  rescue ArgumentError => e
    e.class.name
  end
end
"#;

/// What Rails 8.1.4 answers a request of these params.
pub const SCRIPT: &str = r##"
def probe(action)
  c = SplatListsController.new
  c.params = { "title" => "t", "body" => "b", "entry" => { "title" => "t" } }
  c.process_action(action)
  c.response_body
end

def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end

check("fetch", probe(:fetches), "fallback,fallback,fallback,last,last,last,t")
check("an empty list", probe(:no_keys), "b,ArgumentError")
check("one key", probe(:one_key), "true,t,false,b,b,t")
check("except and slice", probe(:lists), "body,,title")
check("merge runs no block", probe(:blocks), "m,0,b+d,m,tm")
puts "params splat lists passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    let routes: String = ["fetches", "no_keys", "one_key", "lists", "blocks"]
        .map(|a| format!("  post \"/splat_lists/{a}\", to: \"splat_lists#{a}\"\n"))
        .concat();
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", &format!("  root \"articles#index\"\n{routes}"))
        .write("app/controllers/splat_lists_controller.rb", CONTROLLER)
}
