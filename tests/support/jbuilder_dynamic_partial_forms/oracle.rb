# The Rails side of tests/jbuilder_dynamic_partial_forms.rs: the same
# schema and rows, and the test's templates rendered by Rails 8.1.4 +
# jbuilder 2.15.1. The test sends the templates and the actions on stdin
# as JSON ({"views" => {file => source}, "cases" => [[action, model]]})
# and compares each printed line with its table (`RAILS`). Run it with
#   cargo test --test jbuilder_dynamic_partial_forms match_rails
require_relative "../rails_oracle"
exit 77 unless RailsOracle.available?("railties", "actionpack", "activerecord", jbuilder: "2.15.1", sqlite3: ">= 2.9")
RailsOracle.activate("railties", "actionpack", "actionview", "activerecord", jbuilder: "2.15.1", sqlite3: ">= 2.9")
require "rails"
require "active_record"
require "action_controller/railtie"
require "jbuilder"
require "rack/mock"
require "tmpdir"
require "json"

root = Dir.mktmpdir("jbuilder-dynamic-partial-forms")
at_exit { FileUtils.rm_rf(root) }
views = File.join(root, "app/views")
input = JSON.parse($stdin.read)
input.fetch("views").each do |file, source|
  FileUtils.mkdir_p(File.dirname(File.join(views, file)))
  File.write(File.join(views, file), source)
end
CASES = input.fetch("cases")

class DynamicPartialFormsOracle < Rails::Application
  config.eager_load = false
  config.secret_key_base = "jbuilder-dynamic-partial-forms-oracle"
  config.hosts.clear
  config.logger = Logger.new(File::NULL)
end
DynamicPartialFormsOracle.config.root = root
DynamicPartialFormsOracle.initialize!
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
ActiveRecord::Schema.define do
  create_table("widgets") { |t| t.string "name"; t.integer "size" }
  create_table("gadgets") { |t| t.string "name"; t.integer "size" }
  create_table("sprockets") { |t| t.string "name" }
end
class Widget < ActiveRecord::Base; end
class Gadget < ActiveRecord::Base; end
class Sprocket < ActiveRecord::Base; end
class ThingsController < ActionController::Base
  prepend_view_path File.join(Rails.root, "app/views")
  CASES.each do |action, model|
    define_method(action) { @thing = model.constantize.find(params[:id]) } if model
  end
  def listed = (@things = Widget.order(:id).to_a)
end
Widget.create!(name: "alpha", size: 3)
Gadget.create!(name: "beta", size: 5)
Sprocket.create!(name: "gamma")

CASES.each do |action, model|
  env = Rack::MockRequest.env_for("/things/1/#{action}.json")
  env["action_dispatch.request.path_parameters"] = {controller: "things", action: action, id: "1", format: "json"}
  label = action
  begin
    _, _, body = ThingsController.action(action).call(env)
    out = +""
    body.each { |part| out << part }
    puts "#{label}: #{out}"
  rescue => e
    cause = e.cause ? " (cause #{e.cause.class}: #{e.cause.message.lines.first.strip})" : ""
    puts "#{label}: #{e.class}#{cause}"
  end
end
