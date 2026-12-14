# The Rails side of the run-time names in tests/jbuilder_extract_attributes.rs:
# the same schema, row and templates rendered by Rails 8.1.4 + jbuilder 2.15.1.
# Run: ruby tests/support/jbuilder_extract_dynamic/oracle.rb
require_relative "../rails_oracle"
exit 77 unless RailsOracle.available?("railties", "actionpack", "activerecord", jbuilder: "2.15.1", sqlite3: ">= 2.9")
RailsOracle.activate("railties", "actionpack", "actionview", "activerecord", jbuilder: "2.15.1", sqlite3: ">= 2.9")
require "rails"
require "active_record"
require "action_controller/railtie"
require "jbuilder"
require "rack/mock"
require "tmpdir"

TEMPLATES = {
  "splat_params" => "json.call(@widget, *params[:fields])",
  "splat_const" => "json.extract!(@widget, *Widget::PUBLIC_ATTRS)",
  "splat_ivar" => "json.extract!(@widget, *@attrs)",
  "single_dynamic" => "json.call(@widget, params[:field])",
  "mixed" => "json.extract!(@widget, :id, *Widget::PUBLIC_ATTRS)",
  "splat_then_name" => "json.call(@widget, *params[:fields], :id)",
  "after_same_record" => "json.call(@widget, :id, :name)\njson.call(@widget, params[:field]) unless params[:field].nil?",
  "other_key" => "json.size 0\njson.call(@widget, params[:field])",
  "in_block" => "json.data do\n  json.call(@widget, @field.to_sym) if @field\nend",
  "literal_then_name" => "json.call(@widget, :id, params[:field])",
  "splat_nil" => "json.call(@widget, *@none)",
  "found_record" => "json.extract!(Widget.find(params[:id]), *@attrs)",
  "reassigned" => "w = @widget\njson.call(w, :name)\nw = Widget.new(name: \"other\")\njson.call(w, params[:field])",
  "guarded_merge" => "json.merge!({ \"size\" => 0 })\njson.call(@widget, params[:field]) if params[:field]",
  "repeated_literal" => "json.call(@widget, :id, :id, *@none)",
  "receiver_assigned" => "json.extract!(@widget, (@widget = Widget.new(name: \"name\")).name)",
}.freeze

root = Dir.mktmpdir("jbuilder-extract-dynamic")
at_exit { FileUtils.rm_rf(root) }
TEMPLATES.each do |action, line|
  file = File.join(root, "app/views/widgets/#{action}.json.jbuilder")
  FileUtils.mkdir_p(File.dirname(file))
  File.write(file, "json.title \"t\"\n#{line}\njson.done true\n")
end

class ExtractDynamicOracle < Rails::Application
  config.eager_load = false
  config.secret_key_base = "jbuilder-extract-dynamic-oracle"
  config.hosts.clear
  config.logger = Logger.new(File::NULL)
end
ExtractDynamicOracle.config.root = root
ExtractDynamicOracle.initialize!
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
ActiveRecord::Schema.define do
  create_table(:widgets) { |t| t.string :name; t.integer :size; t.date :due_on; t.timestamps }
end
class Widget < ActiveRecord::Base
  PUBLIC_ATTRS = %i[name size].freeze
end
class WidgetsController < ActionController::Base
  prepend_view_path File.join(Rails.root, "app/views")
  TEMPLATES.each_key do |action|
    define_method(action) do
      @widget = Widget.find(params[:id])
      @attrs = %i[name size]
      @field = params[:field]
      @none = nil
    end
  end
end
Widget.create!(name: "alpha", size: 3)

[
  ["splat_params", "fields[]=name&fields[]=size"],
  ["splat_const", ""],
  ["splat_ivar", ""],
  ["single_dynamic", "field=name"],
  ["single_dynamic", "field=nope"],
  ["mixed", ""],
  ["splat_params", "fields[]=name&fields[]=id&fields[]=name"],
  ["splat_then_name", "fields[]=id&fields[]=name"],
  ["after_same_record", "field=name"],
  ["after_same_record", "field=size"],
  ["after_same_record", ""],
  ["other_key", "field=name"],
  ["other_key", "field=size"],
  ["in_block", "field=size"],
  ["in_block", ""],
  ["literal_then_name", "field=id"],
  ["literal_then_name", "field=name"],
  ["splat_nil", ""],
  ["found_record", ""],
  ["reassigned", "field=name"],
  ["guarded_merge", ""],
  ["guarded_merge", "field=name"],
  ["guarded_merge", "field=size"],
  ["repeated_literal", ""],
  ["receiver_assigned", ""],
].each do |action, query|
  env = Rack::MockRequest.env_for("/widgets/1/#{action}.json?#{query}")
  env["action_dispatch.request.path_parameters"] = {controller: "widgets", action: action, id: "1", format: "json"}
  begin
    _, _, body = WidgetsController.action(action).call(env)
    out = +""
    body.each { |part| out << part }
    puts "#{action}?#{query}: #{out}"
  rescue => e
    cause = e.cause ? " (cause #{e.cause.class}: #{e.cause.message.lines.first.strip})" : ""
    puts "#{action}?#{query}: #{e.class}#{cause}"
  end
end
