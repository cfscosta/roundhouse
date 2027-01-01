//! `ActiveJob.perform_all_later`, and `touch` by more than one literal column. What they answer is Rails 8.1.4's.
//! Shared by `emit_and_run::bulk_jobs_and_touch` (ruby) and `spinel_toolchain::bulk_jobs_and_touch`.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|\n", "create_table \"articles\", force: :cascade do |t|\n    t.datetime \"seen_at\"\n")
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  def see(at)\n    touch(:seen_at, time: at)\n  end\n\n  def see_both\n    touch :seen_at, :created_at\n  end\n\n",
        )
        .write("app/jobs/titled_job.rb", "class TitledJob < ApplicationJob\n  def perform(title)\n    Article.create!(title: title, body: \"written by a job\")\n  end\nend\n")
        .write(
            "app/jobs/hooked_job.rb",
            "class HookedJob < ApplicationJob\n  SEEN = []\n  before_enqueue { SEEN << arguments.first }\n\n  def perform(title)\n    Article.create!(title: \"hooked \" + title, body: \"written by a job\")\n  end\nend\n",
        )
        .write(
            "app/models/bulk_probe.rb",
            r##"class BulkProbe
  OLD = Time.utc(2026, 1, 1)
  GIVEN = Time.utc(2020, 5, 5)

  def self.jobs
    jobs = %w[a b].map { |title| TitledJob.new(title) }
    answer = ActiveJob.perform_all_later(jobs)
    ActiveJob.perform_all_later(TitledJob.new("c"), HookedJob.new("d"))
    ActiveJob.perform_all_later(%w[e].map { |title| HookedJob.new(title) })
    HookedJob.perform_later("f")
    raise "not nil" unless ActiveJob.perform_all_later(%w[g].map { |title| TitledJob.new(title) }).nil?
    [answer, jobs.map(&:successfully_enqueued?), HookedJob::SEEN].inspect
  end

  def self.stale
    article = Article.create!(title: "t", body: "a body long enough")
    article.update_columns(created_at: OLD, updated_at: OLD, seen_at: OLD)
    article
  end

  def self.show(article)
    found = Article.find(article.id)
    [found.created_at, found.updated_at, found.seen_at].map { |at| at == OLD ? "old" : (at == GIVEN ? "given" : ((Time.now - at).abs < 60 ? "now" : "other")) }.join(" ")
  end

  def self.refused
    yield
    "touched"
  rescue ActiveRecord::ActiveRecordError
    "refused"
  rescue ActiveModel::MissingAttributeError => e
    e.message
  end

  def self.touches
    out = []
    article = stale
    answer = article.touch(time: GIVEN)
    out << "#{answer} #{show(article)}"
    article = stale
    article.touch(:seen_at, time: GIVEN)
    out << show(article)
    article = stale
    article.touch(:seen_at, :created_at)
    out << show(article)
    article = stale
    names = [:seen_at]
    article.touch(*names)
    out << show(article)
    article = stale
    article.see(GIVEN)
    out << show(article)
    article = stale
    article.see_both
    out << show(article)
    article = stale
    article.title = "pending"
    article.touch(:seen_at, time: GIVEN)
    out << "#{article.changed} #{Article.find(article.id).title}"
    article = stale
    options = { time: GIVEN }
    article.touch(:seen_at, **options)
    out << show(article)
    out << refused { Article.new(title: "t").touch }
    out << refused { Article.new(title: "t").touch(:seen_at, time: GIVEN) }
    missing = [:seen_at, :nope]
    out << refused { stale.touch(*missing) }
    out.join("|")
  end
end
"##,
        )
}

pub const SCRIPT: &str = r##"
def check(name, got, want)
  raise "#{name}: #{got}, not #{want}" unless got == want
end
check("touches", BulkProbe.touches, "true old given old|old given given|now now now|old now now|old given given|now now now|[\"title\"] t|old given given|refused|refused|can't write unknown attribute `nope`")
Article.delete_all
ActiveJob.register_drain
check("jobs", BulkProbe.jobs, "[nil, [true, true], [\"f\"]]")
ActiveJob.drain
check("performed", Article.order(:id).pluck(:title).join(" "), "a b c hooked d hooked e hooked f g")
puts "bulk jobs and touches passed"
"##;
