//! #2293: a splatted key list is its first key and what follows, and `merge` runs no block, on a `params.permit(...)` result.
//! `tests/support/params_splat_lists_app.rs` holds the app and the script, `tests/spinel_toolchain/params_splat_lists.rs` its Spinel run.

use super::params_splat_lists_app::{app, SCRIPT};

#[test]
fn splatted_key_lists_and_merge_blocks_on_a_permit_answer_as_rails() {
    let run = app().run_ruby(&format!("require_relative \"app/controllers/splat_lists_controller\"\n{SCRIPT}"));
    run.assert_passes();
    assert!(run.stdout.contains("params splat lists passed"), "{}", run.stdout);
}

/// A list that may hold Strings or Symbols stays as written, and is reported.
#[test]
fn a_splatted_list_of_unknown_keys_is_reported() {
    let mut app = roundhouse::ingest::ingest_app_from_tree(std::collections::HashMap::from([
        ("config/routes.rb".into(), b"Rails.application.routes.draw do\n  get \"/a\", to: \"lists#a\"\nend\n".to_vec()),
        (
            "app/controllers/lists_controller.rb".into(),
            b"class ListsController < ActionController::Base\n  def a\n    known = %w[b]\n    @a = params.permit(:b).slice(*params[:keys])\n    @b = params.permit(:b).slice(*known)\n  end\nend\n".to_vec(),
        ),
    ]))
    .expect("ingest");
    let reported: Vec<String> = roundhouse::session::analyze_and_lower(&mut app)
        .into_iter()
        .filter(|d| d.message.contains("splatted keys"))
        .map(|d| d.message)
        .collect();
    assert!(matches!(reported.as_slice(), [one] if one.contains("`slice`")), "{reported:#?}");
}
