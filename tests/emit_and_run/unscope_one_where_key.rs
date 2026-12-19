//! `unscope(where: :body)` takes one key out of a `where` that was given
//! two, and out of a condition that came in with `merge`. The script runs
//! unchanged in the generated blog on Rails 8.1 (`bin/rails runner`).

use super::emit_and_run;

const SCRIPT: &str = r##"Article.destroy_all
%w[one two].each { |title| Article.create!(title: title, body: "The first body.") }
Article.create!(title: "one", body: "Another body.")
names = ->(relation) { relation.order(:id).map { |article| "#{article.title}/#{article.body}" } }

both = Article.where(title: "one", body: "The first body.")
raise names.(both).inspect unless names.(both) == ["one/The first body."]
got = names.(both.unscope(where: :body))
raise "one of two keys: #{got}" unless got == ["one/The first body.", "one/Another body."]

merged = Article.where(title: "one").merge(Article.where(body: "Another body."))
raise names.(merged).inspect unless names.(merged) == ["one/Another body."]
got = names.(merged.unscope(where: :body))
raise "a merged key: #{got}" unless got == ["one/The first body.", "one/Another body."]
got = names.(merged.unscope(where: :title))
raise "the other key: #{got}" unless got == ["one/Another body."]
puts "unscoped one key"
"##;

#[test]
fn unscope_takes_one_key_out_of_two_and_out_of_a_merge() {
    let run = emit_and_run::real_blog().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("unscoped one key"), "{}", run.stdout);
}
