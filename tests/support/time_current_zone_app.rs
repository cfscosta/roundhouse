//! `Time.current` is `Time.zone.now`: in the app's `config.time_zone`, in a controller and in a view alike. lobsters'
//! comments feed falls back to `Time.current.rfc822` and wrote `+0000` where Rails writes the Central offset. Shared
//! by `emit_and_run::time_current_zone` (ruby) and `spinel_toolchain::time_current_zone` (the Spinel lane).

use super::emit_and_run;

pub const TEST: &str = "test/controllers/clock_readings_controller_test.rb";

const CONTROLLER: &str = "class ClockReadingsController < ApplicationController\n  def show\n    @controller_offset = Time.current.utc_offset\n    @zone_offset = Time.zone.now.utc_offset\n  end\nend\n";

const VIEW: &str = "OFFSETS <%= @controller_offset %> <%= Time.current.utc_offset %> <%= @zone_offset %>\n";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/application.rb",
            "    # config.time_zone = \"Central Time (US & Canada)\"\n",
            "    config.time_zone = \"Central Time (US & Canada)\"\n",
        )
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"/clock_reading\", to: \"clock_readings#show\"\n")
        .write("app/controllers/clock_readings_controller.rb", CONTROLLER)
        .write("app/views/clock_readings/show.html.erb", VIEW)
        .write(
            TEST,
            r#"require "test_helper"

class ClockReadingsControllerTest < ActionDispatch::IntegrationTest
  test "Time.current reads in the app's zone" do
    get "/clock_reading"
    assert_response :success
    offsets = response.body[/OFFSETS (\S+) (\S+) (\S+)/] ? [$1, $2, $3] : []
    assert_equal 3, offsets.size
    assert_includes ["-21600", "-18000"], offsets[2]
    assert_equal [offsets[2]] * 3, offsets
  end
end
"#,
        )
}
