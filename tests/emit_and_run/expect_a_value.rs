//! `params.expect(:title)` answers what was sent under a key that names no
//! record. Every one-symbol `expect` was read as a record's id
//! (`….to_i`), so the title below became "0". Only a scalar is expected: a
//! Hash or an Array under the key is a bad request, as is nothing at all.
//! A key a record is found by stays an id, also when a local holds it in
//! between. The tests pass unchanged in the generated blog on Rails 8.1
//! (`bin/rails test`).

use super::emit_and_run;

const FILE: &str = "test/controllers/renamings_controller_test.rb";

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  patch \"/renaming\", to: \"renamings#update\"\n  get \"/renaming\", to: \"renamings#show\"\n",
        )
        .write(
            "app/controllers/renamings_controller.rb",
            r##"class RenamingsController < ApplicationController
  before_action(only: :update) { response.headers["X-Reason"] = params.expect(:reason) }

  def show
    key = params.expect(:article)
    title = params.expect(:title)
    comments = Comment.where(article_id: key).count
    render plain: "#{Article.find(key).title}, #{comments}, #{Article.find_by(title: title)&.id == Article.find(key).id}"
  end

  def update
    article = Article.find(params.expect(:article))
    article.update!(title: params.expect(:title))
    render plain: "renamed to #{params.expect(:title)}"
  end
end
"##,
        )
        .write(
            FILE,
            r##"require "test_helper"

class RenamingsControllerTest < ActionDispatch::IntegrationTest
  test "an expected value is what was sent" do
    article = Article.order(:id).last
    patch "/renaming", params: { article: article.id, title: "A new title", reason: "typo" }
    assert_response :success
    assert_equal "typo", response.headers["X-Reason"]
    assert_equal "renamed to A new title", response.body
    assert_equal "A new title", Article.find(article.id).title
  end

  test "a local that a record is found by holds its id" do
    article = Article.order(:id).last
    article.comments.create!(commenter: "Ann", body: "Nice")
    [ article.id.to_s, "#{article.id}-a-slug" ].each do |key|
      get "/renaming", params: { article: key, title: article.title }
      assert_response :success
      assert_equal "#{article.title}, #{article.comments.count}, true", response.body
    end
  end

  test "one that was not sent, or is no scalar, is a bad request" do
    article = Article.order(:id).last
    [ {}, { title: { a: "b" } }, { title: [ "a" ] } ].each do |sent|
      patch "/renaming", params: { article: article.id, reason: "typo", **sent }
      assert_response :bad_request
      assert_equal article.title, Article.find(article.id).title
    end
  end
end
"##,
        )
}

#[test]
fn an_expected_value_is_what_was_sent() {
    app().run_test(FILE).assert_passes();
}
