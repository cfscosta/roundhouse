//! `eager_load(:comments).where("comments.body <> 'spam'")`: Rails reads the articles and their comments in one
//! query, so whatever narrows or orders it does both. Only the Hash conditions the chain writes reached the comments:
//! with SQL text the right articles came, each with every comment it has (lobsters' filters page listed the inactive
//! tags). A chain on an article's comments is a query of its own, which asks for all of them.

#[path = "../support/prerequisite.rs"]
mod prerequisite;

use super::emit_and_run;

const BOARD: &str = r##"class Board
  def self.show(articles)
    articles.map { |article| "#{article.title}: #{article.comments.map { |comment| comment.commenter }.join(",")}" }.join(" | ")
  end

  def self.kept
    show(Article.all.order("title asc, comments.commenter desc").eager_load(:comments).references(:comments).where("comments.body <> 'spam'"))
  end

  def self.bound
    show(Article.eager_load(:comments).where("comments.body = ? OR comments.commenter IN (?)", "first", ["Dan"]).order("comments.id"))
  end

  def self.named
    show(Article.includes(:comments).references(:comments).where("comments.commenter <> :name", name: "Ann").order("comments.id"))
  end

  def self.negated
    show(Article.eager_load(:comments).where.not("comments.body = 'spam'").order("comments.id"))
  end

  def self.beside_a_hash
    show(Article.eager_load(:comments).where(comments: { commenter: ["Ann", "Bob"] }).where("articles.title <> 'a.b' AND comments.body <> 'spam'").order("comments.id DESC"))
  end

  def self.unqualified
    show(Article.eager_load(:comments).where("commenter <> 'Ann'").order("comments.id"))
  end

  def self.read_again(filter)
    show(Article.eager_load(:comments).where("comments.commenter = ?", filter[:name]).order("comments.id"))
  end

  def self.asked_once(filter)
    Article.eager_load(:comments).where("comments.commenter = ?", filter.delete(:name)).order("articles.id").map { |article| article.title }.join(",")
  end

  def self.aliased
    Article.select("articles.*, LENGTH(articles.title) AS size").eager_load(:comments).order("size DESC, articles.id").map { |article| article.title }.join(",")
  end

  def self.either
    show(Article.eager_load(:comments).where("comments.body = 'first'").or(Article.eager_load(:comments).where("comments.body = 'kept'")).order("comments.id"))
  end

  def self.widened
    show(Article.eager_load(:comments).where("comments.body <> 'spam'").unscope(:where).order("comments.id"))
  end

  def self.latest
    show([Article.eager_load(:comments).where("comments.body <> 'spam'").order("articles.id, comments.id").last])
  end

  def self.quietest
    Article.eager_load(:comments).order("COUNT(comments.id), articles.id").group("articles.id").map { |article| article.title }.join(",")
  end

  def self.asked_again
    Article.eager_load(:comments).where("comments.body <> 'spam'").order("articles.id").map { |article| article.comments.order(:id).map { |comment| comment.commenter }.join(",") }.join(" | ")
  end

  def self.beside_another_list
    Article.eager_load(:comments, :notes).where("comments.body = 'kept'").order("comments.id").map { |article| "#{article.comments.size} of #{article.notes.size}" }.join(" | ")
  end

  def self.of_a_third_table
    show(Article.eager_load(:comments).joins("INNER JOIN comments others ON others.article_id = articles.id").where("others.commenter <> 'Dan' AND articles.title <> 'First'").order("comments.id"))
  end
end
"##;

const SEED: &str = r#"[["First", [["Ann", "first"], ["Bob", "spam"], ["Cy", "kept"]]], ["Second", [["Bob", "kept"], ["Ann", "spam"], ["Dan", "kept"]]], ["Third", [["Ann", "spam"]]]].each do |title, comments|
  article = Article.create!(title: title, body: "An article body long enough")
  comments.each { |commenter, body| Comment.create!(article: article, commenter: commenter, body: body) }
end
"#;

const ANSWERS: &str = "puts Board.kept, Board.bound, Board.named, Board.negated, Board.beside_a_hash, Board.unqualified, Board.read_again({ name: 'Dan' }), Board.asked_once({ name: 'Bob' }), Board.aliased, Board.either, Board.widened, Board.latest, Board.quietest, Board.asked_again, Board.beside_another_list, Board.of_a_third_table\n";

const NOTES: &str = "  has_many :notes, class_name: \"Comment\"\n";

/// What Rails answers (`rails_answers_the_boards_so`).
const EXPECTED: &str = "First: Cy,Ann | Second: Dan,Bob
First: Ann | Second: Dan
First: Bob,Cy | Second: Bob,Dan
First: Ann,Cy | Second: Bob,Dan
Second: Bob | First: Ann
First: Bob,Cy | Second: Bob,Dan
Second: Dan
First,Second
Second,First,Third
First: Ann,Cy | Second: Bob,Dan
First: Ann,Bob,Cy | Second: Bob,Ann,Dan | Third: Ann
Second: Dan,Bob
Third,First,Second
Ann,Bob,Cy | Bob,Ann,Dan
1 of 3 | 2 of 3
Second: Bob,Ann,Dan | Third: Ann
";

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/models/article.rb", "  validates :title, presence: true\n", &format!("{NOTES}  validates :title, presence: true\n"))
        .write("app/models/board.rb", BOARD)
}

#[test]
fn sql_text_filters_the_eager_loaded_rows() {
    let run = app().run_ruby(&format!("Comment.delete_all\nArticle.delete_all\n{SEED}{ANSWERS}"));
    run.assert_passes();
    assert_eq!(run.stdout, EXPECTED);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn sql_text_filters_the_eager_loaded_rows_on_spinel() {
    let run = app().run_spinel_with_db(&format!("Comment.delete_all\nArticle.delete_all\n{SEED}{ANSWERS}"));
    run.assert_passes();
    assert!(run.stdout.contains(EXPECTED), "{}", run.stdout);
}

#[test]
fn rails_answers_the_boards_so() {
    let helper = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/rails_oracle.rb");
    let script = format!(
        r##"require {helper:?}
unless RailsOracle.available?("activerecord")
  warn "skipping the eager load oracle: #{{RailsOracle.label}} needs activerecord"
  exit 77
end
RailsOracle.activate("activerecord")
require "active_record"
ActiveRecord::Base.logger = nil
ActiveRecord::Migration.verbose = false
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.define do
  create_table(:articles) {{ |t| t.string :title; t.text :body }}
  create_table(:comments) {{ |t| t.integer :article_id; t.string :commenter; t.text :body }}
end
class Article < ActiveRecord::Base
  has_many :comments
{NOTES}end
class Comment < ActiveRecord::Base
  belongs_to :article
end
{BOARD}{SEED}{ANSWERS}"##
    );
    let output = std::process::Command::new("ruby").args(["-e", &script]).output().expect("Rails oracle");
    if output.status.code() == Some(77) {
        prerequisite::missing(String::from_utf8_lossy(&output.stderr).trim());
        return;
    }
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), EXPECTED);
}
