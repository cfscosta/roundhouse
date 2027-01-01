//! Ruby's plain `attr`, and an accessor named by a String. Run on Rails 8.1.4 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/services/shelved.rb", "module Shelved\n  attr :shelf\nend\n")
        .write("app/services/loan_book.rb", LOANS)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("test/models/loan_book_test.rb", TEST)
}

const LOANS: &str = r##"class LoanBook
  include Shelved
  attr :titles, :names
  attr :desk, true
  attr_reader "room"
  if RUBY_VERSION >= "3.0"
    attr :row
    attr :lamp, true
  end
  alias all_titles titles

  class << self
    attr :opened

    def open(titles)
      @opened = (@opened || 0) + 1
      new(titles)
    end
  end

  def initialize(titles)
    @titles = titles
    @names = ["Ann"]
    @room = 3
    @row = 9
    @shelf = "B2"
  end

  def sealed? = [seal, stamp] == ["wax", "ink"]

  private

  attr :seal
  self.attr :stamp
end
"##;

const TEST: &str = r##"require "test_helper"

class LoanBookTest < ActiveSupport::TestCase
  test "attr reads, and writes only where it is told to" do
    book = LoanBook.open(["Emma"])
    assert_equal [["Emma"], ["Emma"], ["Ann"], 3, 9, "B2"], [book.titles, book.all_titles, book.names, book.room, book.row, book.shelf]
    assert_nil book.desk
    book.desk = "front"
    assert_equal "front", book.desk
    book.lamp = "lit"
    assert_equal "lit", book.lamp
    assert_equal [1, false], [LoanBook.opened, book.sealed?]
    assert_equal [false, true, false, false], [book.respond_to?(:titles=), book.respond_to?(:desk=), book.respond_to?(:seal), book.respond_to?(:stamp)]
  end
end
"##;
