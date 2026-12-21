//! `params.expect(:title)` answers what was sent under a key that names no
//! record. Every one-symbol `expect` was read as a record's id
//! (`….to_i`), so the title below became "0". Only a scalar is expected: a
//! Hash or an Array under the key is a bad request, as is nothing at all.
//! What a record is found by, or a key column is compared with on another
//! table, stays an id, also when a local or a method holds it in between. The
//! tests pass unchanged in the generated
//! blog on Rails 8.1 (`bin/rails test`).

use super::emit_and_run;

const FILE: &str = "test/controllers/renamings_controller_test.rb";

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "    t.string \"commenter\"\n", "    t.string \"commenter\"\n    t.string \"mail_id\"\n")
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  patch \"/renaming\", to: \"renamings#update\"\n  get \"/renaming\", to: \"renamings#show\"\n  get \"/renaming/by_title\", to: \"renamings#by_title\"\n  post \"/renaming\", to: \"renamings#move\"\n  post \"/renaming/all\", to: \"renamings#move_all\"\n",
        )
        .write(
            "app/controllers/renamings_controller.rb",
            r##"class RenamingsController < ApplicationController
  before_action(only: :update) { response.headers["X-Reason"] = params.expect(:reason) }
  before_action(only: :by_title) { @article = Article.find_by!(title: params.expect(:title)) }
  before_action :note_the_title, only: :by_title, if: -> { Article.exists?(title: params.expect(:title)) }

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

  def by_title = render(plain: "#{@article.id} #{@noted}")

  def move
    Comment.where(commenter: "Ann").update_all(article_id: params.expect(:to), body: params.expect(:comment), mail_id: params.expect(:mail))
    now = Time.current
    Comment.insert_all([{ article_id: params.expect(:to), commenter: "Bob", body: params.expect(:comment), mail_id: params.expect(:mail), created_at: now, updated_at: now }])
    there = Article.joins(:comments).where(comments: { article_id: [ params.expect(:to) ], body: params.expect(:comment), mail_id: params.expect(:mail) })
    there = there.where("comments.article_id" => params.expect(:to))
    render plain: there.pluck(:title).join(", ")
  end

  def move_all
    to = params.expect(:to)
    Comment.where(commenter: "Ann").update_all("article_id" => to)
    Comment.where(commenter: "Bob").update_all(article_id: target)
    @there = params.expect(:to)
    render plain: "#{Article.find(to).title}, #{Article.joins(:comments).where(comments: { article_id: @there }).count}"
  end

  private

  def target = @target ||= params.expect(:to)
  def note_the_title = @noted = "noted"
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

  test "a filter finds a record by a String as an action does" do
    article = Article.order(:id).last
    get "/renaming/by_title", params: { title: article.title }
    assert_response :success
    assert_equal "#{article.id} noted", response.body
  end

  test "a foreign key is an id on another table and in a bulk write, and a text beside it is not" do
    from, to = Article.order(:id).first(2)
    [ to.id.to_s, "#{to.id}-a-slug" ].each do |key|
      Comment.delete_all
      from.comments.create!(commenter: "Ann", body: "Nice")
      post "/renaming", params: { to: key, comment: "Moved", mail: "m-42" }
      assert_response :success
      assert_equal "#{to.title}, #{to.title}", response.body
      moved = Comment.order(:id).pluck(:commenter, :article_id, :body, :mail_id)
      assert_equal [ [ "Ann", to.id, "Moved", "m-42" ], [ "Bob", to.id, "Moved", "m-42" ] ], moved
    end
  end

  test "so it is when a local, an instance variable or a method holds it" do
    from, to = Article.order(:id).first(2)
    [ to.id.to_s, "#{to.id}-a-slug" ].each do |key|
      Comment.delete_all
      from.comments.create!(commenter: "Ann", body: "Nice")
      from.comments.create!(commenter: "Bob", body: "Nicer")
      post "/renaming/all", params: { to: key }
      assert_response :success
      assert_equal "#{to.title}, 2", response.body
      assert_equal [ to.id, to.id ], Comment.pluck(:article_id)
    end
  end

  test "a bulk write, a condition or a find without one is a bad request" do
    comment = Article.order(:id).first.comments.create!(commenter: "Ann", body: "Nice")
    post "/renaming", params: { comment: "Moved", mail: "m-42" }
    assert_response :bad_request
    assert_equal comment.article_id, Comment.find(comment.id).article_id
    get "/renaming/by_title"
    assert_response :bad_request
    get "/renaming", params: { title: "A title" }
    assert_response :bad_request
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

const SEARCHES: &str = "test/controllers/searches_controller_test.rb";

/// What was sent goes to an enum, a boolean, a SQL condition, a status and a String key.
fn searches() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "db/schema.rb",
            "    t.string \"commenter\"\n",
            "    t.string \"commenter\"\n    t.integer \"votes\"\n    t.integer \"mood\", default: 0, null: false\n    t.boolean \"pinned\", default: false, null: false\n",
        )
        .edit(
            "db/schema.rb",
            "  add_foreign_key \"comments\", \"articles\"\n",
            "  create_table \"passes\", primary_key: \"code\", id: :string, force: :cascade do |t|\n    t.string \"label\"\n  end\n\n  add_foreign_key \"comments\", \"articles\"\n",
        )
        .edit("app/models/comment.rb", "  belongs_to :article\n", "  belongs_to :article\n  enum :mood, { glad: 0, sad: 1 }\n")
        .write("app/models/pass.rb", "class Pass < ApplicationRecord\n  self.primary_key = \"code\"\nend\n")
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/search\", to: \"searches#index\"\n  patch \"/search\", to: \"searches#update\"\n  get \"/search/pass\", to: \"searches#pass\"\n",
        )
        .edit(
            "app/controllers/application_controller.rb",
            "  stale_when_importmap_changes\n",
            "  stale_when_importmap_changes\n\n  private\n\n  def wanted = asked\n\n  def asked\n    sent = params.expect(:to)\n    sent\n  end\n",
        )
        .write(
            "app/controllers/searches_controller.rb",
            r##"class SearchesController < ApplicationController
  def index
    comments = Comment.where(mood: params.expect(:mood), pinned: params.expect(:pinned)).where("comments.pinned" => params.expect(:pinned))
    articles = Article.where("title = ?", params.expect(:title)).or(Article.where("title = :title", title: params.expect(:title)))
    render plain: "#{comments.pluck(:commenter)} #{articles.count}", status: params.expect(:code)
  end

  def update
    changes = { mood: params.expect(:mood), pinned: params.expect(:pinned), article_id: wanted }
    Comment.where(commenter: "Ann").update_all(changes)
    render plain: Article.joins(:comments).where(comments: { article_id: wanted }).pluck(:title).join(", ")
  end

  def pass
    label = Pass.find(params.expect(:id)).label
    case label
    when params.expect(:but) then head(:no_content)
    else render(plain: label)
    end
  end
end
"##,
        )
        .write(
            SEARCHES,
            r##"require "test_helper"

class SearchesControllerTest < ActionDispatch::IntegrationTest
  setup do
    Comment.delete_all
    @from, @to = Article.order(:id).first(2)
    @from.comments.create!(commenter: "Ann", body: "Nice", mood: "glad", pinned: false)
    @from.comments.create!(commenter: "Bob", body: "Nicer", mood: "sad", pinned: true)
  end

  test "a label, a boolean, a bind and a status are read as Rails reads them" do
    get "/search", params: { mood: "sad", pinned: "true", title: @from.title, code: "203" }
    assert_response 203
    assert_equal "[\"Bob\"] 1", response.body
    get "/search", params: { mood: "glad", pinned: "false", title: "none", code: "200" }
    assert_equal "[\"Ann\"] 0", response.body
  end

  test "a bulk write casts them by the column" do
    patch "/search", params: { mood: "sad", pinned: "true", to: "#{@to.id}-a-slug" }
    assert_response :success
    assert_equal @to.title, response.body
    ann = Comment.find_by!(commenter: "Ann")
    assert_equal [ "sad", true, @to.id ], [ ann.mood, ann.pinned, ann.article_id ]
    assert_equal 2, Comment.where(pinned: true).count
  end

  test "a bulk write reads a text for an integer as Rails does" do
    [ [ "5-a-slug", 5 ], [ "1e2", 1 ], [ "none", 0 ], [ " ", nil ] ].each do |text, votes|
      Comment.update_all(votes: text)
      assert_equal [ votes, votes ], Comment.pluck(:votes), text
    end
  end

  test "a record with a String key is found by what was sent" do
    pass = Pass.new(label: "Monday")
    pass.id = "7-mon"
    pass.save!
    get "/search/pass", params: { id: "7-mon", but: "Friday" }
    assert_equal "Monday", response.body
    get "/search/pass", params: { id: "7-mon", but: "Monday" }
    assert_response :no_content
  end
end
"##,
        )
}

#[test]
fn it_is_cast_by_the_column_it_goes_to() {
    searches().run_test(SEARCHES).assert_passes();
}
