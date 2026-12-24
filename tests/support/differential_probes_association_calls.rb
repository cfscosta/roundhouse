# frozen_string_literal: true
# How the association probes of tests/support/differential_probes_associations.rs seed their rows and
# ask their cells: the same calls under ActiveRecord (differential_probes_association_oracle.rb) and in
# the emitted Ruby (the driver the harness writes), so that only the models' code differs.

# Owner 1 of each class has books, a number of its own; owner 2 has none, owner 3 one.
FZ_BOOKS = {
  shelf_id: { 1 => { 1 => "b", 2 => "c", 5 => "a" }, 3 => { 14 => "s" } },
  crate_id: { 1 => { 3 => "e", 4 => "d", 6 => "g", 7 => "f" }, 3 => { 15 => "t" } },
  stand_id: { 1 => { 8 => "i", 9 => "h", 10 => "j", 11 => "l", 12 => "k" }, 3 => { 16 => "u" } },
}.freeze

def fz_seed
  [Shelf, Crate, Stand].each { |owner| [1, 2, 3].each { |id| owner.create!(id: id, name: "#{owner.name}#{id}") } }
  FZ_BOOKS.each do |key, owners|
    owners.each { |owner, books| books.each { |id, title| Book.create!(id: id, title: title, key => owner) } }
  end
  # A book of nobody's.
  Book.create!(id: 13, title: "z")
end

# An answer as text: a record by its id, its title and the owner it names, a list by its elements; a
# relation is not the list it would load.
def fz_show(value)
  case value
  when Book then "#{value.id.inspect}:#{value.title}#{FZ_BOOKS.each_key.map { |key| value[key] && "@#{key}=#{value[key]}" }.join}"
  when ActiveRecord::Relation then "relation [#{value.to_a.map { |v| fz_show(v) }.join(', ')}]"
  when Array then "[#{value.map { |v| fz_show(v) }.join(', ')}]"
  else value.inspect
  end
end

# The last of `asks` answers on the owner `reader` reads, and how many SELECTs the asks ran; what an ask
# raises is its answer (`raised …`, which no shown value begins with). The row a state writes (id 90) is
# gone afterwards.
def fz_ask(asks, reader)
  owner = reader.call
  selects = 0
  count = ->(*, payload) { selects += 1 if payload[:sql].lstrip.start_with?("SELECT") }
  answer = nil
  ActiveSupport::Notifications.subscribed(count, "sql.active_record") do
    asks.times { answer = yield(owner) }
    answer = fz_show(answer)
  end
  [answer, selects.to_s]
rescue StandardError, NotImplementedError => e
  ["raised #{e.class}: #{e.message.lines.first.to_s.strip[0, 160]}", selects.to_s]
ensure
  Book.where(id: 90).delete_all
end

# A cell's answers, one line (`FZ <id> <JSON array>`; `PANIC` when every ask raised), and under the id
# `selects` more, how many SELECTs each ran.
def fz_cell(id, selects)
  answers, counts = yield.transpose
  panic = answers.all? { |a| a.start_with?("raised ") }
  puts "FZ #{id} #{panic ? "PANIC #{answers.first}" : JSON.generate(answers)}"
  puts "FZ #{id + selects} #{JSON.generate(counts)}"
end
