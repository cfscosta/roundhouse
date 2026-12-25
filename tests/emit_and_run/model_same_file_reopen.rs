//! #1000: a second `class Article` in the model's file adds to the model, as one in `lib/` does. The native half is
//! `spinel_toolchain::model_same_file_reopen`.

use super::model_same_file_reopen_app as contract;

#[test]
fn a_model_reopened_in_its_own_file_and_in_lib_keeps_both_bodies() {
    let run = contract::app().run_ruby(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("model reopen passed"), "{}", run.stdout);
}

/// The methods stay public after a `private` that ended with the body above, and a reopening in another lexical scope
/// is reported: `RATE` there is the top-level one.
#[test]
fn a_reopening_in_another_scope_is_reported_and_the_model_stands() {
    let app = super::emit_and_run::real_blog().write(
        "app/models/shop/item.rb",
        "module Shop\n  class Item < ApplicationRecord\n    self.table_name = \"articles\"\n\n    private\n\n    def hidden = 1\n  end\nend\n\nmodule Shop\n  class Item\n    def price = \"price-#{hidden}\"\n  end\nend\n\nclass Shop::Item\n  def rate = RATE\nend\n",
    );
    let run = app.run_ruby("raise \"price\" unless Shop::Item.new.price == \"price-1\"\nputs \"scoped reopen passed\"\n");
    run.assert_runs_reporting("`class Shop::Item` reopens the model above it from another lexical scope");
    assert_eq!(run.errors.len(), 1, "{}", run.errors.join("\n"));
    assert!(run.stdout.contains("scoped reopen passed"), "{}", run.stdout);
}
