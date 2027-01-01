//! The Ruby lane of `support/solid_queue_store_app.rs`.

use super::emit_and_run;
use super::solid_queue_store_app::{APP_DATABASE, LIMITS, OWN_DATABASE, app_database, limited, own_database};

#[test]
fn jobs_are_kept_in_a_database_of_the_queues_own() {
    let run = own_database().run_ruby(OWN_DATABASE);
    run.assert_passes();
    assert!(run.stdout.contains("the queue's rows passed"), "{}", run.stdout);
}

#[test]
fn jobs_are_kept_in_the_apps_database() {
    let run = app_database().run_ruby(APP_DATABASE);
    run.assert_passes();
    assert!(run.stdout.contains("the queue's rows passed"), "{}", run.stdout);
}

#[test]
fn a_jobs_limit_blocks_or_discards_what_is_past_it() {
    let run = limited().run_ruby(LIMITS);
    run.assert_passes();
    assert!(run.stdout.contains("the limits passed"), "{}", run.stdout);
}

// Not on Spinel: its jobs are read back by the types of the calls it compiled.
#[test]
fn a_job_no_payload_was_planned_for_is_kept_in_the_tables() {
    let run = own_database()
        .write("app/jobs/several_job.rb", "class SeveralJob < ApplicationJob\n  def perform(title, times = 1)\n    times.times { Article.create!(title: title, body: \"written by a job\") }\n  end\nend\n")
        .write("app/models/several.rb", "class Several\n  def self.send_all\n    SeveralJob.perform_later(\"one\")\n    SeveralJob.perform_later(\"two\", 2)\n  end\nend\n")
        .run_ruby(
            r##"
class LocalJob < ApplicationJob
  def perform(title, loud: false)
    Article.create!(title: loud ? title.upcase : title, body: "written by a job")
  end
end
Several.send_all
LocalJob.perform_later("local", loud: true)
LocalJob.set(wait: 3600).perform_later("later")
db = SQLite3::Database.new("storage/queue.sqlite3")
rows = db.execute("SELECT class_name FROM solid_queue_jobs ORDER BY id").map { |row| row[0] }
raise rows.inspect unless rows == %w[SeveralJob SeveralJob LocalJob LocalJob]
raise "scheduled" unless db.get_first_value("SELECT COUNT(*) FROM solid_queue_scheduled_executions") == 1
ran = SolidQueueStore.current.drain
raise ran.to_s unless ran == 3
titles = Article.order(:id).last(4).map(&:title)
raise titles.inspect unless titles == %w[one two two LOCAL]
"##,
        );
    run.assert_passes();
}

#[test]
fn a_job_written_at_run_time_keeps_its_own_limit_and_count() {
    own_database()
        .run_ruby(
            r##"
class PairJob < ApplicationJob
  limits_concurrency to: 2, key: ->(name) { name }, on_conflict: :discard

  def initialize(*arguments)
    super
    @given = arguments.first
  end

  def perform(name)
    [@given, name]
  end
end
class AgainJob < ApplicationJob
  SEEN = []

  def perform(name)
    SEEN << executions
    retry_job if executions < 3
  end
end
3.times { PairJob.perform_later("x") }
db = SQLite3::Database.new("storage/queue.sqlite3")
raise "limit" unless db.get_first_value("SELECT COUNT(*) FROM solid_queue_ready_executions") == 2
raise "initialized" unless PairJob.perform_now("v") == ["v", "v"]
SolidQueueStore.current.drain
AgainJob.perform_later("x")
SolidQueueStore.current.drain
raise AgainJob::SEEN.inspect unless AgainJob::SEEN == [1, 2, 3]
begin
  AgainJob.perform_later({ 1 => "value" })
  raise "stored"
rescue ActiveJob::SerializationError
  nil
end
"##,
        )
        .assert_passes();
}

#[test]
fn a_limit_behind_a_condition_is_the_class_bodys_to_run() {
    const JOB: &str = "class MaybeJob < ApplicationJob\n  limits_concurrency key: ->(name) { name } if Rails.env.test?\n  limits_concurrency key: ->(name) { name + \"!\" } unless Rails.env.test?\n\n  def perform(name)\n    name\n  end\nend\n";
    let app = || own_database().write("app/jobs/maybe_job.rb", JOB).write("app/models/maybe.rb", "class Maybe\n  def self.go\n    MaybeJob.perform_later(\"m\")\n  end\nend\n");
    app()
        .run_ruby("Maybe.go\ndb = SQLite3::Database.new(\"storage/queue.sqlite3\")\nkey = db.get_first_value(\"SELECT concurrency_key FROM solid_queue_jobs\")\nraise key.inspect unless key == \"MaybeJob/m\"\n")
        .assert_passes();
    let warnings = app().emit_warnings(roundhouse::project::BuildTarget::Spinel);
    assert_eq!(warnings.iter().filter(|w| w.to_string().contains("this declaration is not read")).count(), 2, "{warnings:#?}");
}

#[test]
fn a_child_of_a_job_with_an_entry_point_of_its_own_keeps_it() {
    own_database()
        .write("app/jobs/entry_job.rb", "class EntryJob < ApplicationJob\n  def self.perform_now(name)\n    \"own \" + name\n  end\n\n  def perform(name)\n    name\n  end\nend\n")
        .write("app/jobs/entry_child_job.rb", "class EntryChildJob < EntryJob\nend\n")
        .write("app/models/entries.rb", "class Entries\n  def self.go\n    EntryChildJob.perform_now(\"x\")\n  end\nend\n")
        .run_ruby("raise Entries.go.inspect unless Entries.go == \"own x\"\n")
        .assert_passes();
}

#[test]
fn a_queue_that_cannot_be_read_is_said_to_stay_in_the_process() {
    const JOB: &str = "class HelloJob < ApplicationJob\n  def perform\n  end\nend\n";
    let warned = |app: emit_and_run::Overlay| app.ingest_diagnostics().iter().any(|d| d.to_string().contains("a restart loses them"));
    let blog = || emit_and_run::real_blog().write("app/jobs/hello_job.rb", JOB);
    let connects = "config.solid_queue.connects_to = { database: { writing: :queue } }";
    assert!(!warned(blog()));
    assert!(warned(blog().edit("config/environments/production.rb", connects, "config.solid_queue.connects_to = { database: { writing: :nowhere } }")));
    assert!(warned(blog().edit("config/environments/production.rb", connects, "")));
    assert!(!warned(blog().edit("config/environments/production.rb", connects, "").write("app/jobs/hello_job.rb", &JOB.replace("  def perform\n", "  self.queue_adapter = :inline\n\n  def perform\n"))));
    // An ApplicationJob on solid_queue is on it in every environment, and the test one keeps no such database.
    const BASE: &str = "class ApplicationJob < ActiveJob::Base\n  self.queue_adapter = :solid_queue\nend\n";
    assert!(warned(blog().write("app/jobs/application_job.rb", BASE)));
}

#[test]
fn a_job_with_entry_points_of_its_own_is_kept_and_run() {
    own_database()
        .write("app/jobs/loud_job.rb", "class LoudJob < ApplicationJob\n  def self.perform_later(title)\n    super(title.upcase)\n  end\n\n  def perform(title)\n    Article.create!(title: title, body: \"written by a job\")\n  end\nend\n")
        .write("app/jobs/quiet_job.rb", "class QuietJob < LoudJob\n  before_enqueue { throw :abort if arguments.first == \"stop\" }\n\n  def perform(title)\n    Article.create!(title: title, body: \"written by a job\")\n  end\nend\n")
        .write("app/models/louds.rb", "class Louds\n  def self.send_one\n    LoudJob.perform_later(\"compiled\")\n  end\n\n  def self.send_set\n    QuietJob.set(queue: :urgent).perform_later(\"as it is\")\n    QuietJob.set(queue: :urgent).perform_later(\"stop\")\n  end\nend\n")
        .run_ruby(
            r##"
SEEN = []
def try(name)
  SEEN << "#{name}: #{yield.inspect}"
rescue StandardError => e
  SEEN << "#{name}: #{e.class} #{e.message[0, 90]}"
end
db = SQLite3::Database.new("storage/queue.sqlite3")
store = SolidQueueStore.current
failed = -> { db.get_first_value("SELECT COUNT(*) FROM solid_queue_failed_executions") }
class QueueNameJob < ApplicationJob
  def perform = queue_name
end
class CustomJob < ApplicationJob
  def self.perform_later(title) = "custom #{title}"
  def perform(title) = nil
end
class PoliteJob < ApplicationJob
  before_enqueue { self.arguments = ["normalized"] }
  def perform(title) = Article.create!(title: title, body: "written by a job")
end
class InlineRetryJob < ApplicationJob
  self.queue_adapter = :inline
  retry_on ArgumentError, wait: 0, attempts: 2
  RUNS = []
  def perform(title:)
    RUNS << executions
    raise ArgumentError if executions < 2
  end
end
class LimitedRetryJob < ApplicationJob
  limits_concurrency key: ->(name) { queue_name + name }
  retry_on ArgumentError, wait: 3600, attempts: 3, queue: :retry
  def perform(name) = raise(ArgumentError)
end
try("compiled") { Louds.send_one; [store.drain, failed.call, Article.order(:id).last.title] }
try("set") { Louds.send_set; [db.get_first_value("SELECT class_name || ' ' || queue_name FROM solid_queue_jobs ORDER BY id DESC LIMIT 1"), store.drain, Article.order(:id).last.title] }
try("queue") { QueueNameJob.set(queue: :special).perform_now }
try("custom") { CustomJob.perform_later("x") }
try("polite") { PoliteJob.perform_later(Object.new); [store.drain, Article.order(:id).last.title] }
before = db.get_first_value("SELECT COUNT(*) FROM solid_queue_jobs")
try("inline") { InlineRetryJob.perform_later(title: "x"); ActiveJob.drain; [InlineRetryJob::RUNS, db.get_first_value("SELECT COUNT(*) FROM solid_queue_jobs") - before] }
try("limited") { LimitedRetryJob.perform_now("x"); db.get_first_value("SELECT concurrency_key FROM solid_queue_jobs ORDER BY id DESC LIMIT 1") }
want = ['compiled: [1, 0, "COMPILED"]', 'set: ["QuietJob urgent", 1, "as it is"]', 'queue: "special"', 'custom: "custom x"', 'polite: [1, "normalized"]', "inline: [[1, 2], 0]", 'limited: "LimitedRetryJob/retryx"']
raise SEEN.join("\n") unless SEEN == want
"##,
        )
        .assert_passes();
}

#[test]
fn a_limit_that_reads_a_local_of_the_class_body_is_not_read_on_spinel() {
    const JOB: &str = "class LocalKeyJob < ApplicationJob\n  stem = \"p\"\n  prefix = stem + \"-\"\n  limits_concurrency key: ->(name) { prefix + name }\n\n  def perform(name)\n    name\n  end\nend\n";
    let app = || own_database().write("app/jobs/local_key_job.rb", JOB).write("app/models/local_key.rb", "class LocalKey\n  def self.go\n    LocalKeyJob.perform_later(\"m\")\n  end\nend\n");
    app()
        .run_ruby("LocalKey.go\ndb = SQLite3::Database.new(\"storage/queue.sqlite3\")\nkey = db.get_first_value(\"SELECT concurrency_key FROM solid_queue_jobs\")\nraise key.inspect unless key == \"LocalKeyJob/p-m\"\n")
        .assert_passes();
    let warnings = app().emit_warnings(roundhouse::project::BuildTarget::Spinel);
    assert_eq!(warnings.iter().filter(|w| w.to_string().contains("this declaration is not read")).count(), 1, "{warnings:#?}");
}

#[test]
fn a_configured_enqueue_goes_past_a_perform_later_the_app_wrote() {
    const JOB: &str = "class ShoutJob < ApplicationJob\n  def self.perform_later(title)\n    new.perform(title.upcase)\n  end\n\n  def perform(title)\n    Article.create!(title: title, body: \"written by a job\")\n  end\nend\n";
    let app = || {
        own_database()
            .write("app/jobs/shout_job.rb", JOB)
            .write("app/models/shouts.rb", "class Shouts\n  def self.go\n    ShoutJob.perform_later(\"now\")\n    ShoutJob.set(queue: :urgent).perform_later(\"later\")\n  end\nend\n")
    };
    app()
        .run_ruby("Shouts.go\nstore = SolidQueueStore.current\nran = store.drain\ntitles = Article.order(:id).last(2).map(&:title)\nraise [ran, titles].inspect unless [ran, titles] == [1, %w[NOW later]]\n")
        .assert_passes();
    let warnings = app().emit_warnings(roundhouse::project::BuildTarget::Spinel);
    assert!(!warnings.iter().any(|w| w.to_string().contains("not the shape")), "{warnings:#?}");
}

#[test]
fn a_limit_whose_key_assigns_locals_of_its_own_is_read_on_spinel() {
    let warnings = own_database()
        .write("app/jobs/pair_key_job.rb", "class PairKeyJob < ApplicationJob\n  limits_concurrency key: ->(name) { first, _rest = [name, name]; first }\n\n  def perform(name)\n    name\n  end\nend\n")
        .write("app/models/pair_key.rb", "class PairKey\n  def self.go\n    PairKeyJob.perform_later(\"m\")\n  end\nend\n")
        .emit_warnings(roundhouse::project::BuildTarget::Spinel);
    assert!(!warnings.iter().any(|w| w.to_string().contains("this declaration is not read")), "{warnings:#?}");
}

#[test]
fn a_child_whose_perform_later_calls_super_is_queued_as_itself() {
    own_database()
        .write("app/jobs/louder_job.rb", "class LouderJob < TitleJob\n  def self.perform_later(title)\n    super(title.upcase)\n  end\n\n  def perform(title)\n    super(title + \"!\")\n  end\nend\n")
        .write("app/models/louder.rb", "class Louder\n  def self.go\n    TitleJob.perform_later(\"plain\")\n    LouderJob.perform_later(\"loud\")\n  end\nend\n")
        .run_ruby("Louder.go\ndb = SQLite3::Database.new(\"storage/queue.sqlite3\")\nnames = db.execute(\"SELECT class_name FROM solid_queue_jobs ORDER BY id\").flatten\nran = SolidQueueStore.current.drain\ntitles = Article.order(:id).last(2).map(&:title)\nraise [names, ran, titles].inspect unless [names, ran, titles] == [%w[TitleJob LouderJob], 2, %w[plain LOUD!]]\n")
        .assert_passes();
}
