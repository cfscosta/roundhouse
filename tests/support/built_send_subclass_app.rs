//! A module an abstract parent includes sends names its subclasses' columns spell, as solid_queue's
//! `Execution::JobAttributes` does for `ReadyExecution`. The parent has an accessor of its own, and no table.
//! Shared by `emit_and_run::built_send_subclass` (ruby) and `spinel_toolchain::built_send_subclass`.

use super::emit_and_run;

const MODULE: &str = r##"module TakesAttributes
  def take_from(other, names)
    names.each { |name| send("#{name}=", other.send(name)) }
    self
  end

  def takes?(name)
    respond_to?("#{name}=")
  end

  def told(name)
    send("#{name}_value")
  end

  def tells?(name)
    respond_to?("#{name}_value")
  end
end
"##;

pub const SCRIPT: &str = r##"from = Article.new(title: "Heading", body: "A body long enough")
from.note = "kept"
got = Article.new.take_from(from, %i[title body note])
raise "article #{[got.title, got.body, got.note].inspect}" unless [got.title, got.body, got.note] == ["Heading", "A body long enough", "kept"]
comment = Comment.new.take_from(Comment.new(commenter: "Ann", body: "Hello"), [:commenter, "body"])
raise "comment #{[comment.commenter, comment.body].inspect}" unless [comment.commenter, comment.body] == ["Ann", "Hello"]
takes = [got, comment].map { |r| %i[title commenter body note missing].map { |name| r.takes?(name) } }
raise "takes #{takes.inspect}" unless takes == [[true, false, true, true, false], [false, true, true, true, false]]
refused = begin
  got.take_from(from, [:plain_value])
  "not refused"
rescue NoMethodError => e
  e.message
end
raise "refused #{refused}" unless refused.include?("plain_value=")
special = SpecialArticle.new(title: "Heading", body: "A body long enough")
raise "special #{special.told(:special).inspect}" unless special.told(:special) == "special"
raise "plain #{special.told(:plain).inspect}" unless special.told(:plain) == "plain"
raise "tells" unless [special.tells?(:special), got.tells?(:special), got.tells?(:plain), got.tells?(:secret)] == [true, false, true, false]
raise "secret" unless got.told(:secret) == "secret"
reply = Comment.new(commenter: "Ann").copy_from_article(Article.new(title: "Heading", body: "A body long enough"), ["body"])
raise "reply #{[reply.commenter, reply.body].inspect}" unless [reply.commenter, reply.body] == ["Ann", "A body long enough"]
unanswered = begin
  reply.copy_from_article(Article.new(title: "Heading", body: "Another body"), [:body, :commenter])
  false
rescue NoMethodError
  true
end
raise "unanswered #{reply.body.inspect}" unless unanswered && [reply.commenter, reply.body] == ["Ann", "Another body"]
puts "built send subclass passed"
"##;

/// The value read off the `belongs_to` record by the same name, as `Execution::JobAttributes` reads its job.
const COPIES: &str = r##"module CopiesArticle
  def copy_from_article(from, names)
    self.article = from
    names.each { |name| send("#{name}=", article.send(name)) }
    self
  end
end
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/takes_attributes.rb", MODULE)
        .write("app/models/copies_article.rb", COPIES)
        .edit("app/models/comment.rb", "class Comment < ApplicationRecord\n", "class Comment < ApplicationRecord\n  include CopiesArticle\n")
        .write("app/models/special_article.rb", "class SpecialArticle < Article\n  def special_value\n    \"special\"\n  end\nend\n")
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  def plain_value\n    \"plain\"\n  end\n\n  private def secret_value\n    \"secret\"\n  end\n\n")
        .edit("app/models/application_record.rb", "  primary_abstract_class\n", "  primary_abstract_class\n  include TakesAttributes\n  attr_accessor :note\n")
}
