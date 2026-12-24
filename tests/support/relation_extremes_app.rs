//! `maximum` and `minimum` on a relation whose groups the analysis cannot see: a scope's, or a class method's.

use super::emit_and_run::{Overlay, real_blog};

pub fn app() -> Overlay {
    real_blog()
        .edit(
            "app/models/comment.rb",
            "class Comment < ApplicationRecord\n",
            r#"class Comment < ApplicationRecord
  scope :by, ->(name) { where(commenter: name) }
  scope :per_commenter, -> { group(:commenter) }

  def self.written_by(name)
    where(commenter: name)
  end

"#,
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            r#"class Article < ApplicationRecord
  def next_after(name)
    comments.by(name).maximum(:id).to_i + 1
  end

  def first_of(name)
    comments.written_by(name).minimum(:id) || 0
  end

  def last_per_commenter
    comments.per_commenter.maximum(:body)
  end

"#,
        )
}

pub const SCRIPT: &str = r#"article = Article.create!(title: "extremes", body: "long enough a body")
ids = [["a", "x"], ["b", "y"], ["a", "z"]].map { |name, text| Comment.create!(article_id: article.id, commenter: name, body: text).id }
raise "maximum: #{article.next_after("a")}" unless article.next_after("a") == ids[2] + 1
raise "none: #{article.next_after("zz")}" unless article.next_after("zz") == 1
raise "minimum: #{article.first_of("a")}" unless article.first_of("a") == ids[0]
raise "none: #{article.first_of("zz")}" unless article.first_of("zz") == 0
got = article.last_per_commenter
raise "grouped: #{got.inspect}" unless got == { "a" => "z", "b" => "y" }
puts "relation extremes passed"
"#;
