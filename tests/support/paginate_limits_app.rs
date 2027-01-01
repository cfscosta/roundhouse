//! Kaminari's limits (`paginates_per`, `max_paginates_per`, `max_pages`, the initializer's), `padding` and
//! `without_count` on a relation. The test passes on Rails 8.1.4 with kaminari 1.2.2.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/shelves_controller_test.rb";
const LOCK: &str = "GEM\n  remote: https://rubygems.org/\n  specs:\n    kaminari (1.2.2)\n      kaminari-core (= 1.2.2)\n    kaminari-core (1.2.2)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  kaminari\n";

pub fn app() -> Overlay {
    empty_app()
        .write("Gemfile.lock", LOCK)
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/shelves\", to: \"shelves#index\"\nend\n")
        .write("config/application.rb", "require_relative \"boot\"\nrequire \"rails/all\"\n\nmodule Shelves\n  class Application < Rails::Application\n  end\nend\n")
        .write("config/initializers/kaminari_config.rb", CONFIG)
        .write("config/initializers/z_kaminari.rb", "Kaminari.configure { |config| config.max_pages = nil }\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/concerns/paged.rb", "module Paged\n  extend ActiveSupport::Concern\n\n  included do\n    paginates_per 3\n    max_pages 2\n  end\nend\n")
        .write("app/models/limits.rb", "module Limits\n  PER_PAGE = 4\nend\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\n  paginates_per Limits::PER_PAGE\n  max_paginates_per 6\nend\n")
        .write("app/models/tall_shelf.rb", "class TallShelf < Shelf\nend\n")
        .write("app/models/low_shelf.rb", "class LowShelf < Shelf\n  def self.default_per_page\n    7\n  end\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\n  include Paged\nend\n")
        .write("app/models/plant.rb", "class Plant < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/shelves_controller.rb", "class ShelvesController < ApplicationController\n  def index\n    @shelves = Shelf.order(:id).page(params[:page]).without_count\n  end\nend\n")
        .write("app/views/shelves/index.html.erb", INDEX)
        .write(TEST, ANSWERS)
}

const CONFIG: &str = "Kaminari.configure do |config|\n  config.default_per_page = 10\n  config.max_per_page = ENV.fetch(\"MAX_PER_PAGE\", \"12\").to_i\n  config.max_pages = 1\n  # config.window = 4\nend\n";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "shelves" do |t|
    t.string "type"
    t.string "name"
  end
  create_table "books" do |t|
    t.string "name"
  end
  create_table "plants" do |t|
    t.string "name"
  end
end
"##;

const INDEX: &str = r##"<% @shelves.each do |shelf| %>
<b><%= shelf.name %></b>
<% end %>
<%= link_to_next_page @shelves, "More" %>
"##;

const ANSWERS: &str = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  setup do
    9.times { |i| Shelf.create!(name: "s#{i}") }
    9.times { |i| Book.create!(name: "b#{i % 3}") }
    30.times { |i| Plant.create!(name: "p#{i}") }
  end

  test "a model's own sizes" do
    assert_equal [4, 4], [Shelf.default_per_page, Shelf.page(1).limit_value]
    assert_equal [6, 6, 2], [Shelf.max_per_page, Shelf.page(1).per(50).limit_value, Shelf.page(1).per("2").limit_value]
    second = Shelf.order(:id).page(2).per(50)
    assert_equal [%w[s6 s7 s8], 2, 2], [second.map(&:name), second.current_page, second.total_pages]
  end

  test "not its subclass's" do
    assert_equal [7, 7], [LowShelf.default_per_page, LowShelf.page(1).limit_value]
    assert_equal [10, 12, 10], [TallShelf.default_per_page, TallShelf.max_per_page, TallShelf.page(1).limit_value]
  end

  test "the initializer's" do
    assert_equal [10, 12, 12], [Plant.default_per_page, Plant.max_per_page, Plant.page(1).per(100).limit_value]
    assert_nil Plant.max_pages
    assert_equal 15, Plant.page(1).max_paginates_per(15).per(100).limit_value
    assert_equal 7, Plant.page(1).per(50, max_per_page: 7).limit_value
  end

  test "the most pages" do
    books = Book.page(1)
    assert_equal [2, 6, 2], [books.total_pages, books.total_count, Book.max_pages]
    last = Book.page(2)
    assert last.last_page?
    assert_nil last.next_page
    assert_equal 3, Book.group(:name).page(1).total_count
  end

  test "padding" do
    page = Plant.order(:id).page(2).per(5).padding("3")
    assert_equal [%w[p8 p9 p10 p11 p12], 2, 6, 3], [page.map(&:name), page.current_page, page.total_pages, page.next_page]
    raised = assert_raises(ArgumentError) { Plant.page(1).padding(-1) }
    assert_equal "padding must not be negative", raised.message
  end

  test "without a count" do
    first = Plant.order(:id).page(1).without_count
    assert_equal [false, 10, 2, "p9"], [first.last_page?, first.to_a.size, first.next_page, first.to_a.last.name]
    last = Plant.page(3).without_count
    assert_equal [10, true, nil, 2], [last.to_a.size, last.last_page?, last.next_page, last.prev_page]
    past = Plant.page(4).without_count
    assert_equal [true, false, nil], [past.out_of_range?, past.last_page?, past.next_page]
    assert_raises(RuntimeError) { Plant.page(1).without_count.total_count }
  end

  test "a view links to the next page alone" do
    get "/shelves"
    assert_equal %w[s0 s1 s2 s3], response.body.scan(/<b>(\w+)<\/b>/).flatten
    assert_includes response.body, %(href="/shelves?page=2")
    get "/shelves", params: { page: "3" }
    assert_equal %w[s8], response.body.scan(/<b>(\w+)<\/b>/).flatten
    assert_not_includes response.body, "More"
  end

  test "no rows a page" do
    assert_raises(Kaminari::ZeroPerPageOperation) { Plant.page(1).per(0).total_pages }
    assert_equal [], Plant.page(1).per(0).to_a
  end

  test "groups are counted once each, distinct or not" do
    assert_equal [3, 3], [Plant.group("id % 3").page(1).total_count, Plant.distinct.group("id % 3").page(1).total_count]
  end
end
"##;
