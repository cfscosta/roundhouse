use super::paginate_limits_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_relation_keeps_kaminaris_limits() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn an_app_with_no_limit_carries_no_file_for_them() {
    let plain = || app()
        .write("config/initializers/kaminari_config.rb", "")
        .write("config/initializers/z_kaminari.rb", "")
        .write("app/models/concerns/paged.rb", "module Paged\nend\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\nend\n")
        .write("app/controllers/shelves_controller.rb", "class ShelvesController < ApplicationController\n  def index\n    @shelves = Shelf.page(params[:page])\n  end\nend\n")
        .write(TEST, "");
    let (emitted, _errors) = plain().emit(BuildTarget::Ruby);
    assert!(!emitted.join("runtime/gems/kaminari/relation.rb").exists());
    let (emitted, _errors) = plain().write("app/models/plant.rb", "class Plant < ApplicationRecord\n  def self.size\n    default_per_page\n  end\nend\n").emit(BuildTarget::Ruby);
    assert!(emitted.join("runtime/gems/kaminari/relation.rb").exists());
}

#[test]
fn strict_targets_report_them() {
    let (_emitted, errors) = app().emit(BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("kaminari's page limits")), "{errors:#?}");
}

#[test]
fn a_size_known_only_at_run_time_is_reported() {
    let (_emitted, errors) = app()
        .write("app/models/plant.rb", "class Plant < ApplicationRecord\n  paginates_per ENV.fetch(\"PLANTS\", 5).to_i\nend\n")
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("paginates_per")), "{errors:#?}");
}

#[test]
fn an_initializers_value_from_elsewhere_is_reported() {
    for body in ["{ |config| config.max_pages = Limits::MOST }", "do |config|\n  config.default_per_page = 5\n  config.max_pages = Limits::MOST\nend"] {
        let warned = app().write("config/initializers/z_kaminari.rb", &format!("Kaminari.configure {body}\n")).ingest_warnings();
        assert!(warned.iter().any(|w| w.contains("max_pages")), "{body}: {warned:#?}");
    }
}
