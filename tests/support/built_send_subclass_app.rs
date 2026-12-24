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
  got.take_from(from, [:missing])
  false
rescue NoMethodError
  true
end
raise "missing" unless refused
puts "built send subclass passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/takes_attributes.rb", MODULE)
        .edit("app/models/application_record.rb", "  primary_abstract_class\n", "  primary_abstract_class\n  include TakesAttributes\n  attr_accessor :note\n")
}
