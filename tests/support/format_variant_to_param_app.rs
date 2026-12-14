//! A controller's `format:` route helper call given a record whose model overrides `to_param` fills the segment with
//! `to_param`, as the plain helper does: lobsters' `domain_url(@domain, format: :rss)` linked the feed by the domain's
//! id, where Rails writes its name. A written `x.id` stays the id. Shared by `emit_and_run::format_variant_to_param` (ruby) and
//! `spinel_toolchain::format_variant_to_param` (the Spinel lane).

use super::emit_and_run;

pub const TEST: &str = "test/controllers/feed_links_controller_test.rb";

const CONTROLLER: &str = "class FeedLinksController < ApplicationController\n  def show\n    @article = Article.find(params[:id])\n    @links = { feed: article_path(@article, format: :rss), page: article_path(@article), by_id: article_path(@article.id) }\n    render plain: \"#{@links[:feed]} #{@links[:page]} #{@links[:by_id]}\"\n  end\nend\n";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "  has_many :comments, dependent: :destroy\n",
            "  has_many :comments, dependent: :destroy\n\n  def to_param\n    \"a#{id}x\"\n  end\n",
        )
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"/feed_links/:id\", to: \"feed_links#show\"\n")
        .write("app/controllers/feed_links_controller.rb", CONTROLLER)
        .write(
            TEST,
            r#"require "test_helper"

class FeedLinksControllerTest < ActionDispatch::IntegrationTest
  test "a format variant fills its segment with to_param" do
    article = Article.create!(title: "Feeds", body: "Body long enough.")
    get "/feed_links/#{article.id}"
    assert_response :success
    assert_equal "/articles/a#{article.id}x.rss /articles/a#{article.id}x /articles/#{article.id}", response.body
  end
end
"#,
        )
}
