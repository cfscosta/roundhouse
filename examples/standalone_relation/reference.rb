# Run the same closed read directly on the original Ruby source.
require "set"
require_relative "../../runtime/ruby/active_record/relation"

module ActiveRecord
  def self.adapter = self
  def self.escape_value(value) = Integer(value).to_s
  def self.quote_column_name(name) = %("#{name.gsub('"', '""')}")
end

class Article
  def self.primary_key = "id"
  def self._table_sql = "entries"
  def self._sti_type_names = []
  def self._columns_sql = "id, title, subtitle, published, rank"

  def self.quiet! = @quiet = true

  def self._hydrate_all(sql)
    puts sql unless @quiet
    rows = IO.popen(["sqlite3", "-batch", "entries.db", sql], &:readlines)
    raise sql unless $?.success?
    rows
  end
end

visited = Set.new
TracePoint.new(:call) do |event|
  visited << event.method_id if event.defined_class == ActiveRecord::Relation
end.enable do
  root = ActiveRecord::Relation.new(Article, false)
  filtered = root.where("id = ?", 7)
  scoped = filtered.where("rank >= ? AND rank < ?", -1, 1)
  raise unless scoped.first
  missing = root.where("id = ?", 9)
  raise if missing.first
  raise unless missing.to_a.empty?
  raise if missing.first
  rows = root.where("id >= ?", 7)
  raise unless rows.first.start_with?("7|")
  rows.to_a.clear
  raise unless rows.first && rows.to_a.length == 2
  system("sqlite3", "entries.db", "UPDATE entries SET title='edited' WHERE id=7", exception: true)
  raise unless filtered.first.include?("edited")
  raise unless root.where("id = ?", 7).first.include?("edited")
  raise unless scoped.first.include?("edited")
end
File.write("trace.txt", visited.to_a.sort.join(" "))

# Beyond the original trace, check that reversing a read leaves both its
# order and a sibling's order intact, including after loading a window.
Article.quiet!
root = ActiveRecord::Relation.new(Article, false)
unordered_sibling = root.limit(1)
raise unless root.last.start_with?("8|")
raise unless unordered_sibling.first.start_with?("7|")
ordered = root.order_sql(root.key_order("ASC"))
sibling = ordered.limit(1)
raise unless ordered.last.start_with?("8|")
raise unless ordered.first.start_with?("7|")
raise unless sibling.last.start_with?("7|")
raise unless ordered.offset(1).second.nil?
raise unless ordered.limit(-(2**63)).second.nil?
raise unless ordered.limit(2).second.start_with?("8|")
raise unless ordered.limit(1).bound_exists_sql(2).end_with?("LIMIT 1")
raise unless ordered.offset(1).bound_exists_sql(2).end_with?("LIMIT 2 OFFSET 1")

# A quoted dot inside one stored name differs from a table qualifier.
require_relative "../../runtime/ruby/active_support_ext"
class Article
  def self.table_name = "entries"
  def self.schema_columns = [:"a.b", :published]
  def self.schema_boolean_columns = schema_columns
  def self.decode_plucked(_column, value) = value
end
row = { "__rh_group_0" => 1 }
raise unless root.group(:"a.b").send(:grouped_key, row) == true
raise unless root.group(:"other.published").send(:grouped_key, row) == 1
