//! A subclass of an STI subclass, a model nested in one, and an unsaved record in a hash condition. Expected values
//! are ActiveRecord 8.1.4's for the same schema and models.

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "items", force: :cascade do |t|
    t.string "name"
    t.string "type"
  end
  create_table "item_parts", force: :cascade do |t|
    t.string "label"
  end
  create_table "parts", force: :cascade do |t|
    t.string "label"
  end
  create_table "owners", id: :string, force: :cascade do |t|
    t.string "label"
  end
end
"#;

fn app() -> super::emit_and_run::Overlay {
    super::emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write(
            "app/models/item.rb",
            "class Item < ApplicationRecord\n  def self.named(value) = where(name: value).map(&:id)\n\n  def self.counts = [Special.count, Premium.count]\nend\n",
        )
        .write("app/models/special.rb", "class Special < Item\nend\n")
        .write("app/models/premium.rb", "class Premium < Special\nend\n")
        .write("app/models/premium/seal.rb", "class Premium::Seal < ApplicationRecord\n  self.table_name = \"parts\"\nend\n")
        .write("app/models/special/part.rb", "class Special::Part < ApplicationRecord\nend\n")
        .write("app/models/owner.rb", "class Owner < ApplicationRecord\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

const GRANDCHILD: &str = r##"saved = Premium.create!(name: "p")
got = [
  Premium.new.type, Special.new.type, Premium.new(type: "Special").type, Premium.new("type" => "Special").type,
  saved.type, Item.find(saved.id).class.name, Special.create!(name: "s").type, *Item.counts
]
want = ["Premium", "Special", "Special", "Special", "Premium", "Premium", "Special", 2, 1]
raise "got #{got.inspect}" unless got == want
got = [Special::Part.table_name, Premium::Seal.table_name]
raise "tables #{got.inspect}" unless got == ["item_parts", "parts"]
puts "grandchild passed"
"##;

/// `Premium` ran the constructor it inherits, which wrote "Special" (#2261).
#[test]
fn a_subclass_of_a_subclass_stamps_its_own_name() {
    let run = app().run_ruby(GRANDCHILD);
    run.assert_passes();
    assert!(run.stdout.contains("grandchild passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_subclass_of_a_subclass_stamps_its_own_name_on_spinel() {
    let run = app().run_spinel_with_db(GRANDCHILD);
    run.assert_passes();
    assert!(run.stdout.contains("grandchild passed"), "{}", run.stdout);
}

/// An unsaved record's key is nil, so its column `IS NULL`: a String key read as "" (#2277).
#[test]
fn an_unsaved_record_in_a_condition_is_null() {
    let run = app().run_ruby(
        r##"none = Item.create!(name: nil)
blank = Item.create!(name: "")
kept = Item.create!(name: "k1")
owner = Owner.new
owner.id = "k1"
got = [Item.named(Owner.new), Item.named([Owner.new, "k1"]), Item.named(owner), Item.named(blank)]
want = [[none.id], [none.id, kept.id], [kept.id], []]
raise "got #{got.inspect}" unless got == want
puts "unsaved passed"
"##,
    );
    run.assert_passes();
    assert!(run.stdout.contains("unsaved passed"), "{}", run.stdout);
}

/// `current.update!(…)` over a method that loads the record on each call wrote one record and saved another (#2681).
#[test]
fn an_update_on_a_computed_record_is_saved() {
    let run = super::emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "  validates :title, presence: true\n",
            "  validates :title, presence: true\n\n  def latest\n    comments.last\n  end\n\n  def rename(name)\n    latest.update!(commenter: name)\n  end\n\n  def soften(text)\n    latest.update(body: text)\n  end\n",
        )
        .run_ruby(
            r##"article = Article.create!(title: "Title", body: "A body long enough")
Comment.create!(article_id: article.id, commenter: "one", body: "b")
article = Article.find(article.id)
answer = article.rename("two")
soft = article.soften("c")
stored = Comment.last
got = [answer.commenter, soft, stored.commenter, stored.body]
raise "got #{got.inspect}" unless got == ["two", true, "two", "c"]
puts "computed passed"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("computed passed"), "{}", run.stdout);
}

/// `request.patch?` after a form's `_method` override, as Rack::MethodOverride leaves it (#2028).
#[test]
fn an_overridden_verb_is_the_requests() {
    let run = super::emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  match \"verb\", to: \"verbs#show\", via: [:post, :patch]\n")
        .write(
            "app/controllers/verbs_controller.rb",
            "class VerbsController < ActionController::Base\n  skip_forgery_protection\n\n  def show\n    render plain: [request.post?, request.patch?, request.request_method].inspect\n  end\nend\n",
        )
        .run_ruby(
            r##"require "stringio"
def post(body)
  env = {
    "REQUEST_METHOD" => "POST", "PATH_INFO" => "/verb", "QUERY_STRING" => "", "HTTP_ACCEPT" => "text/html",
    "CONTENT_TYPE" => "application/x-www-form-urlencoded", "CONTENT_LENGTH" => body.bytesize.to_s
  }
  answer = Main.dispatch_core(env, StringIO.new(body))[1]
  answer.is_a?(Array) ? answer.join : answer.to_s
end
got = [post("a=1"), post("_method=patch")]
raise "got #{got.inspect}" unless got == ['[true, false, "POST"]', '[false, true, "PATCH"]']
puts "verb passed"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("verb passed"), "{}", run.stdout);
}

const FROM_OUTSIDE: &str = r##"[Item, Special, Premium, Item].zip(%w[i s p z]) { |klass, name| klass.create!(name: name) }
item = Item.find_by(name: "i")
premium = Item.find_by(name: "p")
got = [Special, Premium].map do |klass|
  missing = begin
    klass.find(item.id).name
  rescue ActiveRecord::RecordNotFound
    "not found"
  end
  [klass.count, klass.all.map(&:name), klass.first.name, klass.last.name, klass.exists?(item.id), klass.exists?(premium.id),
   klass.find_by(name: "z").nil?, missing, klass.pluck(:name), klass.any?]
end
want = [[2, ["s", "p"], "s", "p", false, true, true, "not found", ["s", "p"], true],
        [1, ["p"], "p", "p", false, true, true, "not found", ["p"], true]]
raise "got #{got.inspect}" unless got == want
got = [Premium.delete_all, Item.pluck(:name), Premium.any?, Special.destroy_all.map(&:name), Item.pluck(:name), Item.count]
raise "deleted #{got.inspect}" unless got == [1, ["i", "s", "z"], false, ["s"], ["i", "z"], 2]
puts "outside passed"
"##;

/// A script calls the subclass itself, with no call site for `sti_scope` to rewrite: `count` read the whole table and
/// `delete_all` emptied it.
#[test]
fn a_subclass_queried_from_outside_the_app_keeps_to_its_rows() {
    let run = app().run_ruby(FROM_OUTSIDE);
    run.assert_passes();
    assert!(run.stdout.contains("outside passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_subclass_queried_from_outside_the_app_keeps_to_its_rows_on_spinel() {
    let run = app().run_spinel_with_db(FROM_OUTSIDE);
    run.assert_passes();
    assert!(run.stdout.contains("outside passed"), "{}", run.stdout);
}

/// An update inside another's value bound the same local, so the outer one saved the inner record.
#[test]
fn an_update_inside_an_updates_value_saves_both() {
    let run = super::emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "  validates :title, presence: true\n",
            "  validates :title, presence: true\n\n  def oldest\n    comments.first\n  end\n\n  def latest\n    comments.last\n  end\n\n  def both(name)\n    oldest.update!(commenter: latest.update!(commenter: name).commenter + \"!\")\n  end\n",
        )
        .run_ruby(
            r##"article = Article.create!(title: "Title", body: "A body long enough")
%w[one two].each { |name| Comment.create!(article_id: article.id, commenter: name, body: "b") }
Article.find(article.id).both("new")
got = Comment.order(:id).map(&:commenter)
raise "got #{got.inspect}" unless got == ["new!", "new"]
puts "nested passed"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("nested passed"), "{}", run.stdout);
}
