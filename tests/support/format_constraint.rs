//! #1702: a route held to one format refuses a `.json` request, and the format a request asks for is `params[:format]`.

use super::emit_and_run::{real_blog, Overlay};

/// Each path, its status and `params[:format]`, as Rails 8.1.4 answers.
pub const ANSWERS: &[(&str, u16, &str)] = &[
    ("/exports/1/export.csv", 200, "fmt=csv"),
    ("/exports/1/export.json", 404, ""),
    ("/things/1.json", 200, "fmt=json"),
    ("/articles.json", 200, "["),
];

pub fn app() -> Overlay {
    real_blog()
        .write("app/controllers/widgets_controller.rb", "class WidgetsController < ApplicationController\n  def show\n    render plain: \"fmt=#{params[:format]}\"\n  end\nend\n")
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/exports/:id/export\", to: \"widgets#show\", constraints: { format: /csv/ }\n  get \"/things/:id\", to: \"widgets#show\"\n",
        )
}
