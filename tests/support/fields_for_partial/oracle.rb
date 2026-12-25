# Regenerates rails.html: what the Rails oracle (8.1.4 by default, `RH_RAILS_ORACLE`) renders of the templates beside it,
# a `fields_for` builder and a form's own handed to one partial, which hands it on.
#
#   ruby tests/support/fields_for_partial/oracle.rb
require_relative "../rails_oracle"
COMPONENTS = ["railties", "activerecord", "actionview"].freeze
abort "#{RailsOracle.label}: railties, activerecord, actionview, sqlite3: >= 2.9 not all installed" unless RailsOracle.available?(*COMPONENTS, sqlite3: ">= 2.9")
RailsOracle.activate(*COMPONENTS, sqlite3: ">= 2.9")
require "rails"
require "active_record"
require "action_view"
require "tmpdir"
# real-blog's `load_defaults 8.1`: a hidden field writes no autocomplete.
ActionView::Base.remove_hidden_field_autocomplete = true
ActionView::Helpers::FormHelper.form_with_generates_ids = true
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord.default_timezone = :utc
ActiveRecord::Schema.verbose = false
ActiveRecord::Schema.define do
  create_table(:articles) { |t| t.string :title; t.text :body; t.timestamps }
  create_table(:comments) { |t| t.integer :article_id; t.string :commenter; t.text :body; t.time :starts_at; t.date :due_on; t.timestamps }
end
class Article < ActiveRecord::Base
  has_many :comments
  accepts_nested_attributes_for :comments
end
class Comment < ActiveRecord::Base
  belongs_to :article
end
article = Article.create!(title: "T", body: "B")
article.comments.create!(commenter: "ann", body: "C <1>", starts_at: "2000-01-01 09:15:00", due_on: "2020-02-03")
article.comments.create!(commenter: "bo", body: "D", starts_at: "2000-01-01 21:05:00")
Dir.mktmpdir do |root|
  Dir.mkdir(File.join(root, "articles"))
  Dir[File.join(__dir__, "_*.erb")].each { |f| File.write(File.join(root, "articles", File.basename(f)), File.read(f)) }
  view = ActionView::Base.with_empty_template_cache.with_view_paths([root])
  html = view.render(partial: "articles/form", locals: { article: article })
  # Not the forms' own tags, which carry a token.
  File.write(File.join(__dir__, "rails.html"), html.scan(%r{<label.*?(?=</form>)}m).join("=====\n"))
end
