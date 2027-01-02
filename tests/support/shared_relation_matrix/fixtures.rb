# The Rails oracle and the compiler see the same synthetic app and seed data.
require "json"

module RelationMatrix
  def self.cases
    rows = File.readlines(File.join(__dir__, "cases.jsonl"), encoding: "UTF-8").map { |line| JSON.parse(line) }
    keys = rows.map { |c| c.fetch("key") }
    raise "duplicate case key" unless keys.uniq == keys
    examples = rows.flat_map { |c| c.fetch("examples") }
    raise "expected 78 cases and 216 inputs" unless rows.size == 78 && examples.size == 216
    raise "case without inputs" if rows.any? { |c| c.fetch("examples").empty? }
    examples.each do |example|
      raise "expected [arguments, result]" unless example.is_a?(Array) && example.size == 2 && example.first.is_a?(Array)
    end
    rows
  end

  # Keep the original Rust comparison independent of the additional
  # application regressions exercised by the other drivers.
  def self.extended_cases
    rows = cases + File.readlines(File.join(__dir__, "regressions.jsonl"), encoding: "UTF-8").map { |line| JSON.parse(line) }
    raise "expected 85 distinct cases" unless rows.map { |c| c.fetch("key") }.uniq.size == rows.size && rows.size == 85
    raise "case without inputs" if rows.any? { |c| c.fetch("examples").empty? }
    rows
  end

  def self.models(c)
    sources = {
      "application_record" => "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
      "article" => c.fetch("model")
    }
    if c.fetch("notes")
      replies = "  has_many :replies\n" if c.fetch("replies")
      validation = "  validates :flagged, presence: true\n" if c["validate_flag"]
      name = c.fetch("child", "Note")
      sources[name.downcase] = "class #{name} < ApplicationRecord\n  belongs_to :article\n#{replies}#{validation}end\n"
    end
    sources["reply"] = "class Reply < ApplicationRecord\n  belongs_to :note\nend\n" if c.fetch("replies")
    sources
  end

  def self.child_table(c)
    c.fetch("child", "Note").downcase + "s"
  end

  def self.schema(c)
    tables = +<<~RUBY
      create_table "articles" do |t|
        t.boolean "lol", null: false, default: false
        t.string "name"
        t.integer "score"
        t.integer "group_id"
      end
    RUBY
    tables << <<~RUBY if c.fetch("notes")
      create_table "#{child_table(c)}" do |t|
        t.integer "article_id"
        t.boolean "flagged", null: false, default: false
      end
    RUBY
    tables << <<~RUBY if c.fetch("replies")
      create_table "replies" do |t|
        t.integer "note_id"
      end
    RUBY
    "ActiveRecord::Schema[8.1].define(version: 1) do\n#{tables}end\n"
  end

  def self.seed(c)
    # Insert out of order. An unordered first must still return the lowest primary key.
    inserts = { "articles" => <<~SQL.strip }
      INSERT INTO articles (id, lol, name, score, group_id) VALUES
      (4,1,'Beta',15,2),(2,1,NULL,-1,1),(3,0,'Echo',5,2),
      (1,1,'Alpha',5,1),(5,0,NULL,0,3),(6,1,'O''Hare',10,2)
    SQL
    if c["float_titles"]
      inserts["articles"] = <<~SQL.strip
        INSERT INTO articles (id, lol, name) VALUES
        (1,1,'1.0e+20'),(2,1,'1.0e-05'),(3,1,'-2.35e-07'),
        (4,1,'0.0001'),(5,1,'1.23456789'),(6,1,'123')
      SQL
    end
    if c.fetch("notes")
      inserts[child_table(c)] = "INSERT INTO #{child_table(c)} (id, article_id, flagged) VALUES (10,1,1),(11,1,0),(12,4,1),(13,4,1)"
    end
    if c.fetch("replies")
      inserts["replies"] = "INSERT INTO replies (id, note_id) VALUES (20,10),(21,10),(22,12),(23,13),(24,13)"
    end
    inserts.keys.reverse.map { |table| "DELETE FROM #{table}" } + inserts.values
  end
end
