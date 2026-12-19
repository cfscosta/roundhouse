//! What a helper keeps in an instance variable is the request's. Rails
//! gives each request a view of its own; `@reader_line ||= …` was kept on
//! the helper module's singleton, so the first reader's answer was given
//! to everyone after them. A variable the controller set is read from it
//! even where another controller has a method of that name, and one named
//! like the response's own state (`@status`) is not that state.
//!
//! Also: a private helper that another helper calls, and a concern whose
//! bare call names a method or a column of the model including it, where a
//! helper has the same name. The tests pass unchanged in the generated blog
//! on Rails 8.1 (`bin/rails test`).

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/helpers/readers_helper.rb",
            r##"module ReadersHelper
  def reader_line
    @reader_line ||= "read by #{reader_name}"
  end

  def status_line
    @status ||= "status for #{reader_name}"
  end

  def shout_count(article)
    @shout_counts ||= {}
    @shout_counts[article.id] = (@shout_counts[article.id] || 0) + 1
    @shout_counts.size
  end

  def tagged = "tags: #{@tags.join(", ")}"

  def headline
    "the helper's headline"
  end

  def body = "the helper's body"

  private
    def reader_name
      params[:reader].to_s
    end
end
"##,
        )
        .write(
            "app/models/concerns/headlined.rb",
            r##"module Headlined
  extend ActiveSupport::Concern

  def announced
    "now: #{headline}, #{body}"
  end
end
"##,
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  include Headlined\n\n  def headline\n    \"the model's #{title}\"\n  end\n\n",
        )
        .edit(
            "app/views/articles/show.html.erb",
            "<% content_for :title, \"Showing article\" %>\n",
            "<% content_for :title, \"Showing article\" %>\n<p><%= reader_line %>, <%= reader_line %>, <%= status_line %>, <%= shout_count(@article) %>, <%= tagged %>, <%= headline %>, <%= @article.announced %></p>\n",
        )
        .edit(
            "app/controllers/articles_controller.rb",
            "  def show\n",
            "  def show\n    @tags = [ \"new\", \"long\" ]\n",
        )
        .write(
            "app/controllers/labels_controller.rb",
            "class LabelsController < ApplicationController\n  def index\n    render plain: tags\n  end\n\n  private\n    def tags = \"none\"\nend\n",
        )
        .write(
            "test/controllers/readers_controller_test.rb",
            r##"require "test_helper"

class ReadersControllerTest < ActionDispatch::IntegrationTest
  test "each request has its own answer" do
    one = Article.create!(title: "First", body: "A body long enough.")
    two = Article.create!(title: "Second", body: "A body long enough.")
    get "/articles/#{one.id}?reader=ann"
    assert_includes response.body, "read by ann, read by ann, status for ann, 1, tags: new, long, the helper"
    assert_includes response.body, "s First, A body long enough."
    get "/articles/#{two.id}?reader=bob"
    assert_includes response.body, "read by bob, read by bob, status for bob, 1, tags: new, long, the helper"
    assert_not_includes response.body, "read by ann"
  end
end
"##,
        )
}

#[test]
fn a_helper_keeps_nothing_from_one_request_to_the_next() {
    app().run_test("test/controllers/readers_controller_test.rb").assert_passes();
}

#[test]
fn a_mail_sent_with_no_request_behind_it_has_what_a_helper_keeps() {
    app()
        .write(
            "app/helpers/signed_helper.rb",
            "module SignedHelper\n  def signature = @signature ||= \"the \" + \"editors\"\nend\n",
        )
        .write(
            "app/mailers/reader_mailer.rb",
            "class ReaderMailer < ApplicationMailer\n  helper SignedHelper\n\n  def welcome\n    mail(to: \"reader@example.com\", subject: \"Welcome\")\n  end\nend\n",
        )
        .write("app/views/reader_mailer/welcome.text.erb", "Welcome from <%= signature %>\n")
        .write(
            "test/models/reader_mailer_test.rb",
            r##"require "test_helper"

class ReaderMailerTest < ActiveSupport::TestCase
  test "a helper of the mail" do
    assert_includes ReaderMailer.welcome.body.to_s, "Welcome from the editors"
  end
end
"##,
        )
        .run_test("test/models/reader_mailer_test.rb")
        .assert_passes();
}
