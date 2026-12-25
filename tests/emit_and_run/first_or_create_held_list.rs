//! `first_or_create` and `first_or_create!` on a has_many held in a variable:
//! the second call finds what the first one created, as on Rails 8.1.4.1.

use super::emit_and_run;

#[test]
fn a_held_list_finds_the_record_it_created() {
    let run = emit_and_run::real_blog()
        .write(
            "app/models/held_list.rb",
            r##"class HeldList
  def self.counts(article, list)
    [ Comment.where(article_id: article.id).count, list.size, article.comments.size ]
  end

  def self.article
    Article.create!(title: "Held", body: "A body that is long enough")
  end

  def self.plain
    article = self.article
    list = article.comments
    one = list.first_or_create(commenter: "a", body: "b")
    two = list.first_or_create(commenter: "c", body: "d")
    counts(article, list) + [ one.id == two.id, two.commenter ]
  end

  def self.bang
    article = self.article
    list = article.comments
    list.to_a
    one = list.first_or_create!(commenter: "a", body: "b")
    two = list.first_or_create!(commenter: "c", body: "d")
    counts(article, list) + [ one.id == two.id, two.commenter ]
  end

  def self.block
    article = self.article
    list = article.comments
    2.times { list.first_or_create(body: "b") { |c| c.commenter = "from the block" } }
    counts(article, list) + [ list.first.commenter ]
  end

  def self.stored_since
    article = self.article
    list = article.comments
    Comment.create!(article_id: article.id, commenter: "elsewhere", body: "b")
    list.first_or_create(commenter: "a", body: "b").commenter
  end

  def self.invalid
    article = self.article
    list = article.comments
    record = list.first_or_create(commenter: "", body: "")
    [ record.persisted?, Comment.where(article_id: article.id).count ]
  end
end
"##,
        )
        .run_ruby(
            r##"{ plain: [1, 1, 1, true, "a"], bang: [1, 1, 1, true, "a"], block: [1, 1, 1, "from the block"], stored_since: "elsewhere", invalid: [false, 0] }.each do |name, want|
  got = HeldList.public_send(name)
  raise "#{name}: #{got.inspect}, not #{want.inspect}" unless got == want
end
puts "held lists answer as Rails"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("held lists answer as Rails"), "{}", run.stdout);
}
