//! The app `tests/emit_and_run/controller_build_hash_var.rs` and its Spinel twin share: a has_many's `build` / `create` /
//! `create!` in a controller, given the attributes in a variable (#2705).

use super::emit_and_run;

const CONTROLLER: &str = r#"class BuildsController < ApplicationController
  before_action :set_article

  def block_parameter
    [{ commenter: "a", body: "1" }, { commenter: "b", body: "2" }].each do |attributes|
      @article.comments.new(attributes).save!
    end
    list
  end

  def reassigned
    attributes = { commenter: "x", body: "x" }
    attributes = { commenter: "y", body: "y" } if params[:other]
    @article.comments.create!(attributes)
    list
  end

  def copied
    attributes = { commenter: "q", body: "q" }
    copy = attributes
    extra = { commenter: "r" }
    @article.comments.create(copy)
    @article.comments.create!(attributes.merge(extra))
    add({ commenter: "m", body: "m" })
    list
  end

  def owner_wins
    other = Article.create!(title: "Other", body: "long enough body")
    by_key = { commenter: "k", body: "k", article_id: other.id }
    @article.comments.create!(by_key)
    by_record = { commenter: "o", body: "o", article: other }
    @article.comments.create!(by_record)
    @count = Comment.where(article_id: other.id).count
    list
  end

  private

  def add(attributes)
    @article.comments.create!(attributes)
  end

  def set_article
    @article = Article.create!(title: "Title", body: "long enough body")
  end

  def list
    commenters = Comment.where(article_id: @article.id).order(:id).pluck(:commenter)
    render plain: [commenters.join(","), @count].join(" ")
  end
end
"#;

/// What Rails 8.1.4 answers these requests.
pub const SCRIPT: &str = r##"
def probe(action, other)
  c = BuildsController.new
  c.params = other ? { "other" => "1" } : { "none" => "1" }
  c.process_action(action)
  c.response_body
end

def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end

check("a block parameter", probe(:block_parameter, false), "a,b ")
check("the first Hash", probe(:reassigned, false), "x ")
check("the second Hash", probe(:reassigned, true), "y ")
check("a copy, a merge and a method's parameter", probe(:copied, false), "q,r,m ")
check("the owner over the caller's", probe(:owner_wins, false), "k,o 0")
puts "controller build hash var passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    let routes: String = ["block_parameter", "reassigned", "copied", "owner_wins"]
        .map(|a| format!("  post \"/builds/{a}\", to: \"builds#{a}\"\n"))
        .concat();
    emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", &format!("  root \"articles#index\"\n{routes}"))
        .write("app/controllers/builds_controller.rb", CONTROLLER)
}
