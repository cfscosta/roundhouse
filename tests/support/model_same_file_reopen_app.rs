//! A model reopened in its own file, and one reopened from `lib/` (#1000). The answers are Rails 8.1.4's.

use super::emit_and_run;

/// The second body redefines a method it aliased first, declares model DSL, and reads the first's private method and
/// constant. A class of another name stands between the bodies, and the third repeats the superclass.
pub const ARTICLE: &str = r##"class Article < ApplicationRecord
  LIMIT = 3
  has_many :comments, dependent: :destroy

  def label = "label-#{title}"
  def twice = "first"

  private

  def hidden = "hidden"
end

class ArticleNote
  def text = "note"
end

# Reopened.
class Article
  EXTRA = "ex"
  validates :title, presence: true
  scope :titled, ->(title) { where(title: title) }

  alias_method :old_twice, :twice
  def twice = "second-#{old_twice}"
  def extra = "extra-#{title}-#{LIMIT}-#{EXTRA}-#{hidden}"
  def self.kind = "article"
end

class Article < ApplicationRecord
  def third = "third"
end
"##;

pub const COMMENT_EXTRA: &str = r##"class Comment
  TAG = "t"

  def extra = "extra-#{commenter}-#{TAG}"
end
"##;

pub const ASSERTIONS: &str = r##"article = Article.create!(title: "one", body: "a body long enough")
comment = Comment.create!(article_id: article.id, commenter: "bob", body: "hi")
got = [article.label, article.twice, article.extra, article.third, Article.kind, Article.titled("one").count]
raise got.inspect unless got == ["label-one", "second-first", "extra-one-3-ex-hidden", "third", "article", 1]
raise "all" unless Article.all.map(&:extra) == ["extra-one-3-ex-hidden"]
raise "validates" if Article.new(title: "", body: "a body long enough").valid?
raise "comment" unless [comment.extra, comment.article.title, Comment.find(comment.id).commenter] == ["extra-bob-t", "one", "bob"]
puts "model reopen passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/article.rb", ARTICLE).write("lib/comment_extra.rb", COMMENT_EXTRA)
}
