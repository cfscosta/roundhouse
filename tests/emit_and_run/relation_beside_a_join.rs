//! Three relation calls: `order(:id)` beside a join names its own table
//! (`id` is a column of both), `from` takes a relation and the name it
//! goes by, and `owner.association.where.not(…)` stays a relation. The
//! tests pass unchanged in the generated blog on Rails 8.1
//! (`bin/rails test`).

use super::emit_and_run;

const FILE: &str = "test/models/comment_lists_test.rb";

#[test]
fn relation_calls_beside_a_join_run_as_on_rails() {
    let run = emit_and_run::real_blog()
        .write(
            "app/models/comment_lists.rb",
            r##"class CommentLists
  def self.said(relation)
    relation.map { |comment| "#{comment.commenter}/#{comment.article.title}" }
  end

  def self.by_id = Comment.joins(:article).order(:id).pluck(:commenter)
  def self.joined_later = Comment.order(:body, :id).joins(:article).pluck(:commenter)
  def self.by_title = Comment.joins(:article).select("comments.*, articles.title AS place").order("place DESC, commenter").map(&:commenter)
  def self.agreed = said(Comment.from(Comment.where(body: "Agreed."), :comments).order(:id))
  def self.agreed_of(model) = said(model.from(model.where(body: "Agreed."), model.table_name).order(:id))
  def self.others_on(article) = article.comments.where.not(commenter: "ann").order(:id).pluck(:commenter)
end
"##,
        )
        .write(
            FILE,
            r#"require "test_helper"

class CommentListsTest < ActiveSupport::TestCase
  setup do
    Comment.delete_all
    Article.delete_all
    @one = Article.create!(title: "One", body: "A body long enough.")
    @two = Article.create!(title: "Two", body: "A body long enough.")
    Comment.create!(article_id: @one.id, commenter: "ann", body: "Agreed.")
    Comment.create!(article_id: @one.id, commenter: "bob", body: "Agreed.")
    Comment.create!(article_id: @two.id, commenter: "ann", body: "Not so.")
  end

  test "a column an order names beside a join is the model's own" do
    assert_equal [ "ann", "bob", "ann" ], CommentLists.by_id
    assert_equal [ "ann", "bob", "ann" ], CommentLists.joined_later
  end

  test "a String order is read as written" do
    assert_equal [ "ann", "ann", "bob" ], CommentLists.by_title
  end

  test "from takes a relation and its name" do
    assert_equal [ "ann/One", "bob/One" ], CommentLists.agreed
    assert_equal [ "ann/One", "bob/One" ], CommentLists.agreed_of(Comment)
  end

  test "where.not on an association stays a relation" do
    assert_equal [ "bob" ], CommentLists.others_on(@one)
  end
end
"#,
        )
        .run_test(FILE);
    run.assert_passes();
}
