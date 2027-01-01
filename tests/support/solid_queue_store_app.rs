//! An app on solid_queue that names none of its classes: its jobs are rows of solid_queue's tables. What the rows hold is
//! solid_queue 1.7.2's on Rails 8.1. Shared by `emit_and_run::solid_queue_store` (ruby) and `spinel_toolchain::solid_queue_store`.

use super::emit_and_run;

const TITLE_JOB: &str = "class TitleJob < ApplicationJob\n  queue_as :titles\n\n  def perform(title)\n    raise ArgumentError, \"no \" + title if title == \"bad\"\n    Article.create!(title: title, body: \"written by a job\")\n  end\nend\n";
const SENDER: &str = "class Sender\n  def self.now(title)\n    TitleJob.perform_later(title.to_s)\n  end\n\n  def self.hour_later\n    TitleJob.set(wait: 1.hour).perform_later(\"later\")\n  end\n\n  def self.rolled_back\n    Article.transaction do\n      TitleJob.perform_later(\"rolled back\")\n      raise ActiveRecord::Rollback\n    end\n  end\nend\n";

fn base(connects: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/jobs/title_job.rb", TITLE_JOB)
        .write("app/models/sender.rb", SENDER)
        .edit("config/application.rb", "    config.load_defaults 8.1\n", &format!("    config.load_defaults 8.1\n    config.active_job.queue_adapter = :solid_queue\n{connects}"))
        .edit("config/environments/production.rb", "  config.solid_queue.connects_to = { database: { writing: :queue } }\n", "")
}

/// A database of the queue's own, as Rails' template sets production.
pub fn own_database() -> emit_and_run::Overlay {
    let env = |name: &str| format!("{name}:\n  primary:\n    <<: *default\n    database: storage/{name}.sqlite3\n  queue:\n    <<: *default\n    database: storage/queue.sqlite3\n    migrations_paths: db/queue_migrate\n\n");
    base("    config.solid_queue.connects_to = { database: { writing: :queue } }\n")
        .write("config/database.yml", &format!("default: &default\n  adapter: sqlite3\n  timeout: 5000\n\n{}{}{}", env("development"), env("test"), env("production")))
}

pub const OWN_DATABASE: &str = r##"
def check(name, got, want)
  raise "#{name}: #{got.inspect}" unless got == want
end
store = SolidQueueStore.current
db = nil
count = ->(table) { db.get_first_value("SELECT COUNT(*) FROM solid_queue_" + table).to_i }

# No server has started: what is sent is stored, and not run here.
Sender.now("o'ne")
Sender.hour_later
Sender.rolled_back
db = SQLite3::Database.new("storage/queue.sqlite3")
check("stored", [count.call("jobs"), count.call("ready_executions"), count.call("scheduled_executions"), Article.count], [3, 2, 1, 0])
row = db.get_first_row("SELECT queue_name, class_name, priority, arguments FROM solid_queue_jobs ORDER BY id LIMIT 1")
check("row", [row[0].to_s, row[1].to_s, row[2].to_i, JSON.parse(row[3].to_s)["arguments"]], ["titles", "TitleJob", 0, ["o'ne"]])

check("ran", store.drain, 2)
check("notes", Article.order(:id).map(&:title), ["o'ne", "rolled back"])
check("kept", [count.call("jobs WHERE finished_at IS NOT NULL"), count.call("ready_executions"), count.call("claimed_executions"), count.call("processes")], [2, 0, 0, 1])

db.execute("UPDATE solid_queue_scheduled_executions SET scheduled_at = '2026-01-01 00:00:00.000000'")
check("due", [store.drain, count.call("scheduled_executions"), Article.count], [1, 0, 3])

Sender.now("bad")
store.drain
error = JSON.parse(db.get_first_value("SELECT error FROM solid_queue_failed_executions").to_s)
check("failed", [error["exception_class"], error["message"]], ["ArgumentError", "no bad"])

# What a process that died had claimed is failed, and what one that stops had is another's to run.
Sender.now("lost")
store.claim(["*"])
db.execute("UPDATE solid_queue_processes SET last_heartbeat_at = '2026-01-01 00:00:00.000000'")
other = SolidQueueStore.configured
other.beat
check("pruned", [other.prune, count.call("failed_executions"), count.call("claimed_executions"), count.call("processes")], [1, 2, 0, 1])
db.execute("INSERT INTO solid_queue_pauses (queue_name, created_at) VALUES ('titles', '2026-01-01 00:00:00.000000')")
Sender.now("paused")
check("paused", [other.drain, count.call("ready_executions")], [0, 1])
db.execute("DELETE FROM solid_queue_pauses")

store.start
60.times do
  break if count.call("ready_executions") == 0 && count.call("claimed_executions") == 0
  sleep 0.1
end
check("served", Article.last.title, "paused")
store.release
Sender.now("after")
sleep 0.3
check("stopped", count.call("ready_executions"), 1)
db.execute("UPDATE solid_queue_jobs SET finished_at = '2026-01-01 00:00:00.000000' WHERE finished_at IS NOT NULL")
store.clear_finished
check("cleared", count.call("jobs"), 3)
puts "the queue's rows passed"
"##;

/// The tables in the app's own schema, where a transaction takes the jobs sent in it with it.
pub fn app_database() -> emit_and_run::Overlay {
    let queue = std::fs::read_to_string(roundhouse::fixtures::real_blog().join("db/queue_schema.rb")).unwrap();
    let (_, tables) = queue.split_once(" do\n").unwrap();
    base("").edit("db/schema.rb", "  create_table \"articles\"", &format!("{}\n  create_table \"articles\"", tables.trim_end().trim_end_matches("end")))
}

pub const APP_DATABASE: &str = r##"
def count(table)
  ActiveRecord::Base.connection.select_value("SELECT COUNT(*) FROM solid_queue_" + table).to_i
end
Sender.now("one")
Sender.rolled_back
Sender.hour_later
raise "stored: #{count("jobs")}" unless [count("jobs"), count("ready_executions"), count("scheduled_executions")] == [2, 1, 1]
ran = SolidQueueStore.current.drain
raise "ran: #{ran}" unless ran == 1 && Article.first.title == "one" && count("jobs WHERE finished_at IS NOT NULL") == 1
puts "the queue's rows passed"
"##;

/// Jobs with `limits_concurrency`, in each form of key, a job that leaves `perform` to its parent, and finished jobs not kept.
pub fn limited() -> emit_and_run::Overlay {
    own_database()
        .write("config/queue.yml", "default: &default\n  workers:\n    - queues: [second, \"fi*\", mail*box]\n      threads: 1\n    - queues: \"*\"\n      threads: 2\n      processes: 2\n\ndevelopment:\n  <<: *default\n\ntest:\n  <<: *default\n\nproduction:\n  <<: *default\n")
        .edit("config/application.rb", "    config.solid_queue.connects_to", "    config.solid_queue.preserve_finished_jobs = false\n    config.solid_queue.clear_finished_jobs_after = 90.days\n    config.solid_queue.connects_to")
        .write("app/jobs/path_job.rb", "class PathJob < ApplicationJob\n  limits_concurrency to: 1, key: ->(path) { path }, on_conflict: :discard\n\n  def perform(path)\n    Article.create!(title: path, body: \"written by a job\")\n  end\nend\n")
        .write("app/jobs/card_job.rb", "class CardJob < ApplicationJob\n  limits_concurrency to: 2, key: ->(article) { article }, duration: 5.minutes, group: \"cards\"\n\n  def perform(article)\n    Article.create!(title: \"card of \" + article.title, body: \"written by a job\")\n  end\nend\n")
        .write("app/jobs/named_job.rb", "class NamedJob < ApplicationJob\n  limits_concurrency key: ->(name:, **) { name }\n\n  def perform(name:, loud: false)\n    raise ArgumentError, \"too loud\" if loud\n    Article.create!(title: prefix + name, body: \"written by a job\")\n  end\n\n  def prefix\n    \"named \"\n  end\nend\n")
        .write("app/jobs/child_job.rb", "class ChildJob < NamedJob\n  def prefix\n    \"child \"\n  end\nend\n")
        .write("app/jobs/direct_job.rb", "class DirectJob < PathJob\n  def self.perform_now(path)\n    \"direct \" + path\n  end\nend\n")
        // Named as a class of the runtime's own module.
        .write("app/jobs/worker.rb", "class Worker < ApplicationJob\n  limits_concurrency to: 2, key: ->(name) { @tag = name; name }, group: ->(*) { @tag.upcase }, on_conflict: :discard\n\n  def perform(name)\n    Article.create!(title: name, body: \"written by a job\")\n  end\nend\n")
        .write(
            "app/models/limits.rb",
            "class Limits\n  def self.bulk\n    ActiveJob.perform_all_later(%w[/b /b /c].map { |path| PathJob.new(path) })\n  end\n\n  def self.direct\n    raise \"not its own\" unless DirectJob.perform_now(\"/d\") == \"direct /d\"\n    DirectJob.perform_later(\"/d\")\n  end\n\n  def self.workers\n    Worker.perform_later(\"w\")\n    Worker.perform_later(\"w\")\n    Worker.perform_later(\"w\")\n  end\n\n  def self.discarded\n    PathJob.perform_later(\"/1\")\n    PathJob.perform_later(\"/1\")\n    PathJob.perform_later(\"/2\")\n  end\n\n  def self.cards\n    article = Article.create!(title: \"A\", body: \"a body long enough\")\n    CardJob.perform_later(article)\n    CardJob.perform_later(article)\n    CardJob.perform_later(article)\n    article.id\n  end\n\n  def self.named\n    NamedJob.perform_later(name: \"n\", loud: true)\n    NamedJob.perform_later(name: \"n\")\n    ChildJob.perform_later(name: \"n\")\n    NamedJob.set(wait: 1.hour).perform_later(name: \"n\")\n  end\nend\n",
        )
}

pub const LIMITS: &str = r##"
def check(name, got, want)
  raise "#{name}: #{got.inspect}" unless got == want
end
store = SolidQueueStore.current
Limits.discarded
db = SQLite3::Database.new("storage/queue.sqlite3")
count = ->(table) { db.get_first_value("SELECT COUNT(*) FROM solid_queue_" + table).to_i }
column = ->(sql) { db.execute(sql).map { |row| row[0].to_s }.join(" ") }
check("discarded", column.call("SELECT concurrency_key FROM solid_queue_jobs ORDER BY id"), "PathJob//1 PathJob//2")
check("lock", JSON.parse(db.get_first_value("SELECT arguments FROM solid_queue_jobs ORDER BY id LIMIT 1").to_s)["solid_queue_concurrency_lock"]["limit"], 1)
check("not kept", [store.drain, count.call("jobs"), column.call("SELECT value FROM solid_queue_semaphores ORDER BY id")], [2, 0, "1 1"])

id = Limits.cards
check("blocked", [count.call("ready_executions"), count.call("blocked_executions")], [2, 1])
check("record key", column.call("SELECT concurrency_key FROM solid_queue_blocked_executions"), "cards/Article/#{id}")
check("unblocked", [store.drain, count.call("blocked_executions"), Article.where(title: "card of A").count], [3, 0, 3])

Limits.named
check("keys", column.call("SELECT concurrency_key FROM solid_queue_jobs ORDER BY id"), "NamedJob/n NamedJob/n ChildJob/n NamedJob/n")
check("waiting", [count.call("ready_executions"), count.call("blocked_executions"), count.call("scheduled_executions")], [2, 1, 1])
check("after a failure", [store.drain, count.call("failed_executions"), count.call("blocked_executions")], [3, 1, 0])
check("inherited", Article.order(:id).to_a.last(2).map(&:title).sort, ["child n", "named n"])

Limits.workers
check("a job named Worker", column.call("SELECT concurrency_key FROM solid_queue_jobs WHERE class_name = 'Worker'"), "W/w W/w")
check("workers ran", [store.drain, count.call("failed_executions"), Article.order(:id).to_a.last(2).map(&:title)], [2, 1, %w[w w]])
Limits.direct
check("a child with a perform_now of its own", column.call("SELECT class_name || ' ' || concurrency_key FROM solid_queue_jobs WHERE class_name = 'DirectJob'"), "DirectJob DirectJob//d")
check("its job ran", [store.drain, count.call("failed_executions")], [1, 1])
Limits.bulk
check("sent together", column.call("SELECT concurrency_key FROM solid_queue_jobs WHERE class_name = 'PathJob'"), "PathJob//b PathJob//c")
check("sent together ran", [store.drain, count.call("failed_executions")], [2, 1])

# A slot that was never given back is free once its duration has passed.
db.execute("UPDATE solid_queue_semaphores SET value = 0, expires_at = '2026-01-01 00:00:00.000000'")
NamedJob.perform_later(name: "n")
check("held", [store.drain, count.call("blocked_executions")], [0, 1])
db.execute("UPDATE solid_queue_blocked_executions SET expires_at = '2026-01-01 00:00:00.000000'")
store.unblock_expired
check("expired", [count.call("blocked_executions"), store.drain], [0, 1])

# A worker takes the queues it names, in their order, and leaves the rest.
named = {}
["other", "first", "fifth", "second"].each do |queue|
  named[queue] = store.enqueue(0.0, queue, JSON.generate({ "job_class" => "PathJob", "job_id" => queue, "arguments" => ["/" + queue] }))
end
workers = store.workers
check("workers", workers.map { |w| w.queues.join(",") + " " + w.threads.to_s }, ["second,fi*,mail*box 1", "* 4"])
taken = []
4.times { taken.push(store.claim(workers[0].queues)) }
check("named queues", taken, [named["second"], named["fifth"], named["first"], 0])
check("every queue", store.claim(workers[1].queues), named["other"])
puts "the limits passed"
"##;
