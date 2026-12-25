//! `support/has_many_find_or_create_bang_app.rs` on the Ruby target.

use super::has_many_find_or_create_bang_app::{SCRIPT, app};

#[test]
fn find_or_create_bang_on_a_has_many_maps_the_association_key() {
    app().run_ruby(SCRIPT).assert_passes();
}

/// What the relation's lookup and record cannot both be given stays an error, as does a target with no runtime relation.
#[test]
fn unmapped_find_or_create_bang_shapes_stay_errors() {
    for (label, call) in [
        ("a value that runs code", "scores.find_or_create_by!(act: Act.first)"),
        ("one column named twice", "scores.find_or_create_by!(act: act, act_id: 1)"),
        ("an owner that runs code", "Room.first.scores.find_or_create_by!(act: act)"),
        ("the owner's own key", "scores.find_or_create_by!(room_id: 1, points: 7)"),
        ("the owner under its name", "scores.find_or_create_by!(room: act)"),
        ("a through association", "acts.find_or_create_by!(name: \"x\")"),
        ("a block", "scores.find_or_create_by!(act: act) { |score| score.points = 1 }"),
    ] {
        let (_, errors) =
            app().edit("app/models/room.rb", "    scores.find_or_create_by!(act: act)\n", &format!("    {call}\n")).emit(roundhouse::project::BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("scoped find-or-create cannot be lowered safely")), "{label}: {errors:?}");
    }
}

/// `room.acts` is a through association though `Shelf` declares a plain has_many of that name.
#[test]
fn a_through_association_named_like_another_models_has_many_stays_an_error() {
    let (_, errors) = app()
        .edit("db/schema.rb", "  create_table :acts do |t|\n", "  create_table :acts do |t|\n    t.integer :shelf_id\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\n  has_many :acts\nend\n")
        .edit("db/schema.rb", "  create_table :rooms do |t|\n", "  create_table :shelves do |t|\n    t.string :name\n  end\n  create_table :rooms do |t|\n")
        .edit("app/models/room.rb", "    scores.find_or_create_by!(act: act)\n", "    acts.find_or_create_by!(name: \"x\")\n")
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("scoped find-or-create cannot be lowered safely")), "{errors:?}");
}
