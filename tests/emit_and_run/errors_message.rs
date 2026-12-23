//! `errors.add(:name, :invalid, message: "…")`: Rails keeps the type and shows the message in its text's place. The call
//! was left to an accumulator that has no `add`.

use super::errors_message_app::{SCRIPT, app};

#[test]
fn a_message_beside_a_type_replaces_its_text() {
    app().run_ruby(SCRIPT).assert_passes();
}
