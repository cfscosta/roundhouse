# Regenerates rails.html: what the Rails oracle (8.1.4 by default, `RH_RAILS_ORACLE`) renders of the template beside it.
#
#   ruby tests/support/grouped_collection_select/oracle.rb
require_relative "../rails_oracle"
COMPONENTS = ["railties", "activerecord", "actionview"].freeze
abort "#{RailsOracle.label}: railties, activerecord, actionview, sqlite3: >= 2.9 not all installed" unless RailsOracle.available?(*COMPONENTS, sqlite3: ">= 2.9")
RailsOracle.activate(*COMPONENTS, sqlite3: ">= 2.9")
require "rails"
require "active_record"
require "action_view"
require "tmpdir"
ActionView::Helpers::FormHelper.form_with_generates_ids = true
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
ActiveRecord::Schema.define do
  create_table(:articles) { |t| t.string :title; t.text :body; t.timestamps }
  create_table(:comments) { |t| t.integer :article_id; t.string :commenter; t.text :body; t.timestamps }
end
class Article < ActiveRecord::Base
  has_many :comments
end
class Comment < ActiveRecord::Base
  belongs_to :article
end
load File.join(__dir__, "records.rb")
Dir.mktmpdir do |root|
  Dir.mkdir(File.join(root, "articles"))
  File.write(File.join(root, "articles", "_form.html.erb"), File.read(File.join(__dir__, "_form.html.erb")))
  view = ActionView::Base.with_empty_template_cache.with_view_paths([root])
  html = view.render(partial: "articles/form", locals: { article: Article.find_by!(title: "ann") })
  # Not the form's own tag, which carries a token.
  File.write(File.join(__dir__, "rails.html"), html[%r{<label.*(?=</form>)}m])
end
