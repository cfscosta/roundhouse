//! `includes(:assoc)` loads a has_many through its scope, as Rails' preload does: an `order` scope orders
//! each owner's rows, and a `where` scope keeps only its rows. lobsters' `/tags` preloads
//! `has_many :tags, -> { order("tag asc") }`, and the batch read them in id order. Shared by
//! `emit_and_run::preload_scope_order` (ruby) and `spinel_toolchain::preload_scope_order` (the Spinel lane).

use super::emit_and_run;

pub const TEST: &str = "test/controllers/scoped_preloads_controller_test.rb";

const CONTROLLER: &str = "class ScopedPreloadsController < ApplicationController\n  def index\n    @by_commenter = Article.order(title: :asc).includes(:by_commenter)\n    @by_body = Article.order(title: :asc).includes(:by_body)\n    @from_bea = Article.order(title: :asc).includes(:from_bea)\n    @by_qualified = Article.order(title: :asc).includes(:by_qualified)\n    @unordered = Article.order(title: :asc).includes(:unordered)\n  end\nend\n";

const VIEW: &str = "<% @by_commenter.each do |a| %><%= a.by_commenter.map(&:commenter).join(\",\") %>|<% end %><% @by_body.each do |a| %><%= a.by_body.map(&:body).join(\",\") %>|<% end %><% @from_bea.each do |a| %><%= a.from_bea.map(&:commenter).join(\",\") %>|<% end %><% @by_qualified.each do |a| %><%= a.by_qualified.map(&:body).join(\",\") %>|<% end %><% @unordered.each do |a| %><%= a.unordered.map(&:body).sort.join(\",\") %>|<% end %>\n";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "  has_many :comments, dependent: :destroy\n",
            "  has_many :comments, dependent: :destroy\n  has_many :by_commenter, -> { order(\"commenter desc\") }, class_name: \"Comment\"\n  has_many :by_body, -> { order(body: :asc) }, class_name: \"Comment\"\n  has_many :from_bea, -> { where(commenter: \"bea\") }, class_name: \"Comment\"\n  has_many :by_qualified, -> { order(:\"comments.body\") }, class_name: \"Comment\"\n  has_many :unordered, -> { order({}) }, class_name: \"Comment\"\n",
        )
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"/scoped_preloads\", to: \"scoped_preloads#index\"\n")
        .write("app/controllers/scoped_preloads_controller.rb", CONTROLLER)
        .write("app/views/scoped_preloads/index.html.erb", VIEW)
        .write(
            TEST,
            r#"require "test_helper"

class ScopedPreloadsControllerTest < ActionDispatch::IntegrationTest
  test "a preload keeps the association scope" do
    Comment.delete_all
    Article.delete_all
    a = Article.create!(title: "A scoped", body: "Body long enough.")
    b = Article.create!(title: "B second", body: "Body long enough.")
    a.comments.create!(commenter: "bea", body: "zz")
    a.comments.create!(commenter: "cal", body: "mm")
    a.comments.create!(commenter: "abe", body: "aa")
    b.comments.create!(commenter: "abe", body: "yy")
    b.comments.create!(commenter: "dan", body: "bb")
    get "/scoped_preloads"
    assert_response :success
    assert_includes response.body, "cal,bea,abe|dan,abe|aa,mm,zz|bb,yy|bea||aa,mm,zz|bb,yy|aa,mm,zz|bb,yy|"
  end
end
"#,
        )
}
