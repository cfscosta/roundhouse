//! `as_json` on a params helper that ends in `.reverse_merge(...)`.
//!
//! Ingest spells `<chain>.reverse_merge(defaults)` as
//! `defaults.merge(<chain>)`. The analyzer typed that call as the
//! defaults literal's Hash, so `helper.as_json` was rewritten to
//! `ActiveSupport::JSON.jsonable(helper)` before the params lowering
//! saw it, and the helper's params struct raised at request time
//! ("values are not supported yet"). Rails answers a `Parameters`: the
//! permitted keys the request sent plus the defaults.
//!
//! The merge the reverse_merge lowers to used to count as a write on the
//! params class, which kept the class off its value map: `as_json` and
//! `to_h` then listed every permitted key, with `""` for one the request
//! neither sent nor defaulted, on that helper and on every other helper
//! sharing the class.

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

use roundhouse::project::BuildTarget;

#[path = "support/params_reverse_merge_app.rs"]
mod params_reverse_merge_app;
use params_reverse_merge_app::app;

#[test]
fn as_json_on_a_reverse_merged_helper_answers_the_keys_on_ruby() {
    app().run_test("test/controllers/gadgets_controller_test.rb").assert_passes();
}

/// The call stays on the helper for the params lowering to read, on the
/// Ruby and Spinel targets alike.
#[test]
fn the_call_is_not_lowered_to_jsonable() {
    for target in [BuildTarget::Ruby, BuildTarget::Spinel] {
        let (emitted, _) = app().emit(target);
        let controller = std::fs::read_to_string(emitted.join("app/controllers/gadgets_controller.rb")).expect("emitted controller");
        assert!(!controller.contains("jsonable(self.merged_params)"), "{target:?}:\n{controller}");
    }
}
