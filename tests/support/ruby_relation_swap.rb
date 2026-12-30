# frozen_string_literal: true

require "digest"
require "json"
require "open3"
require "rbconfig"

SLOT = "runtime/active_record/relation.rb"
FIELDS = %i[id title published score group_id].freeze
SEED = <<~SQL
  INSERT INTO articles (id, title, published, score, group_id) VALUES
  (1, 'Excluded', 1, 10, 4), (2, 'Draft', 0, 20, 4),
  (3, 'Ruby', 1, 30, NULL), (4, NULL, 1, 40, 5)
SQL

# Each run boots a new process and seeds its own database. No class or
# prepared statement can survive from one implementation to the other.
def observe(provider)
  if provider == "rails"
    require "active_record"
    ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
    ActiveRecord::Schema.verbose = false
    load "db/schema.rb"
    load "app/models/article.rb"
    connection = ActiveRecord::Base.connection.raw_connection
  else
    # Compare the shared Ruby methods without the CRuby-only extensions.
    require "set"
    $LOADED_FEATURES << File.expand_path("runtime/active_record_relation_ext.rb")
    require File.expand_path("boot.rb")
    Db.configure(":memory:", pool_size: 1)
    Schema.statements.each { |sql| Db.exec(sql) }
    ActiveRecord.adapter = SqliteAdapter
    connection = Db.current_dbh
    %i[where not first to_a count].each do |name|
      file, = ActiveRecord::Relation.instance_method(name).source_location
      raise "unexpected #{name} implementation: #{file}" unless file == File.expand_path(SLOT)
    end
  end
  connection.execute(SEED)
  article = Article.new
  article.id = 1
  binds = []
  if provider != "rails"
    trace = TracePoint.new(:call) do |call|
      next unless call.method_id == :bind_value && call.self.equal?(Db)
      binds << [:idx, :value].map { |key| call.binding.local_variable_get(key) }
    end
    trace.enable
  end
  sql = []
  connection.trace { |statement| sql << statement if statement.match?(/\bSELECT\b/i) }
  rows = Article.published_rows.where.not(id: 1)
  raise "eager filter: #{sql}" unless sql.empty?
  fields = ->(record) { record && [record.class.name, record.persisted?, *FIELDS.map { |key| record.public_send(key) }] }
  results = {}
  { scalar: 3, list: [1, 2, 3], excluded: 1, hidden: 2, empty: [], absent: nil, null_column: 4 }.each do |name, ids|
    results[name] = fields.call(article.get_first(ids))
  end
  results[:count] = rows.count
  results[:records] = rows.order(:id).to_a.map(&fields)
  connection.execute("UPDATE articles SET title = 'Updated' WHERE id = 3")
  results[:fresh] = fields.call(article.get_first(3))
  raise "missing read" if sql.empty? || results[:fresh][3] != "Updated"
  trace&.disable
  puts JSON.generate(results: results, sql: sql, binds: binds, sqlite: SQLite3::SQLITE_VERSION)
end

if ARGV.first
  ENV["RAILS_ENV"] = "test"
  observe(ARGV.first)
  exit
end

def run(provider)
  stdout, stderr, status = Open3.capture3(RbConfig.ruby, __FILE__, provider, chdir: provider == "rails" ? "rails" : "app")
  raise "#{provider} failed: #{stderr}" unless status.success?
  JSON.parse(stdout.lines.last)
end

def application_digest
  files = Dir["app/app/**/*.rb"].sort
  raise "missing emitted model" unless files.include?("app/app/models/article.rb")
  Digest::SHA256.hexdigest(files.map { |file| [file, Digest::SHA256.file(file).hexdigest] }.to_json)
end

before = application_digest
rails = run("rails")
actual = %w[original regenerated].map do |provider|
  File.binwrite("app/#{SLOT}", File.binread("#{provider}.rb"))
  result = run(provider)
  raise "different SQLite versions" unless result["sqlite"] == rails["sqlite"]
  raise "changed caller" unless before == application_digest
  raise "#{provider} differs: #{result['results']} vs #{rails['results']}" unless result["results"] == rails["results"]
  puts "#{provider}: #{result['results'].size} Rails matches, #{result['sql'].size} SELECTs, #{result['binds'].size} binds"
  result
end
raise "different SQL: #{actual}" unless actual[0]["sql"] == actual[1]["sql"]
raise "no bind values observed" if actual[0]["binds"].empty?
raise "different binds" unless actual[0]["binds"] == actual[1]["binds"]
puts "Identical SQL, binds and application code (SHA-256 #{before})"

# Negative control. If optimization or an overlay bypasses the selected file,
# a deliberately broken first would go unnoticed.
slot = "app/#{SLOT}"
clean = File.binread(slot)
marker = "swap control reached first"
broken = clean.sub(/^    def first$/, "\\0\n      raise '#{marker}'")
raise "missing first" if broken == clean
begin
  File.binwrite(slot, broken)
  _, error, status = Open3.capture3(RbConfig.ruby, __FILE__, "control", chdir: "app")
  raise "control missed first: #{error}" unless !status.success? && error.include?(marker)
  puts "Confirmed that the caller reaches first in the swapped file"
ensure
  File.binwrite(slot, clean)
end
