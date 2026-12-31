require "fileutils"
require "open3"
require "tmpdir"
require_relative "fixtures"

def write_app(root, c)
  files = {
    "db/schema.rb" => RelationMatrix.schema(c),
    "config/routes.rb" => "Rails.application.routes.draw do\n  resources :articles, only: [:index]\nend\n",
    "config/importmap.rb" => "pin \"application\"\n",
    "app/controllers/articles_controller.rb" => c["controller"] ||
      "class ArticlesController < ActionController::Base\n  def index\n  end\nend\n",
    "app/views/articles/index.html.erb" => "<p>Articles</p>\n"
  }
  RelationMatrix.models(c).each { |name, body| files["app/models/#{name}.rb"] = body }
  files["app/services/article_filter.rb"] = c["service"] if c["service"]
  files.each do |name, body|
    path = File.join(root, name)
    FileUtils.mkdir_p(File.dirname(path))
    File.write(path, body)
  end
end
