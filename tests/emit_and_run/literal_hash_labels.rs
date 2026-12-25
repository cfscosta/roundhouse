//! A quoted hash label and a `params` key that hold `#{` stay text (#2456).

use super::emit_and_run;
use super::literal_hash_labels_app as contract;

#[test]
fn a_quoted_label_and_the_lookups_of_it_keep_their_text() {
    let run = contract::app().run_ruby(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("literal hash labels passed"), "{}", run.stdout);
}

#[test]
fn a_params_lookup_keeps_the_text_of_its_symbol() {
    emit_and_run::real_blog()
        .write(
            "app/controllers/labels_controller.rb",
            r##"class LabelsController < ApplicationController
  def index
    render plain: [params.dig(:'#{2+2}'), params[:'#{2+2}'], params.fetch(:'#{2+2}', "none")].join(",")
  end
end
"##,
        )
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  get \"/labels\", to: \"labels#index\"\n")
        .write(
            "test/controllers/labels_controller_test.rb",
            r##"require "test_helper"

class LabelsControllerTest < ActionDispatch::IntegrationTest
  test "reads the literal key" do
    get "/labels", params: { '#{2+2}' => "nine", '4' => "five" }
    assert_equal "nine,nine,nine", response.body
  end
end
"##,
        )
        .run_test("test/controllers/labels_controller_test.rb")
        .assert_passes();
}
