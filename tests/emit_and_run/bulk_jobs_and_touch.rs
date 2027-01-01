//! The Ruby lane of `support/bulk_jobs_and_touch.rs`.

use super::bulk_jobs_and_touch_app::{SCRIPT, app};

#[test]
fn bulk_enqueues_run_no_callback_and_touch_takes_a_time() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("bulk jobs and touches passed"), "{}", run.stdout);
}

#[test]
fn an_apps_own_touch_is_called_as_written() {
    app()
        .edit("app/models/comment.rb", "class Comment < ApplicationRecord\n", "class Comment < ApplicationRecord\n  def touch(name = nil)\n    \"own #{name}\"\n  end\n\n  def reach\n    touch(\"seen_at\")\n  end\n\n")
        .run_ruby("raise Comment.new.reach.inspect unless Comment.new.reach == \"own seen_at\"\n")
        .assert_passes();
}

#[test]
fn a_touch_with_nothing_to_write_writes_nothing() {
    app()
        .edit("db/schema.rb", "  create_table \"articles\", force: :cascade do |t|\n", "  create_table \"plains\", force: :cascade do |t|\n    t.integer \"lock_version\", default: 0\n    t.string \"title\"\n  end\n\n  create_table \"articles\", force: :cascade do |t|\n")
        .write("app/models/plain.rb", "class Plain < ApplicationRecord\n  def see(at)\n    touch(time: at)\n  end\nend\n")
        .run_ruby("plain = Plain.create!(title: \"t\")\nanswer = plain.see(Time.now)\nraise [answer, plain.reload.lock_version].inspect unless [answer, plain.lock_version] == [true, 0]\n")
        .assert_passes();
}
