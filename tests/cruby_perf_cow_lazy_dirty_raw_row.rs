//! Regression tests for copy-on-first-write lazy Dirty (`@__rh_raw_row = true`):
//! 1. Read-only full and partial-`select(...)` hydrations store `@__rh_raw_row = true`
//!    (no retained SQLite row Array or `@__rh_raw_cols`).
//! 2. First mutation via generated setter, `[]=`, `belongs_to=`, `update_columns`,
//!    `assign_attributes`, or in-place JSON column mutation materializes the
//!    original hydrated baseline cleanly before overwriting storage ivars.
//! 3. `dup`, `reload`, `restore_attribute!`, and `after_initialize` attribute
//!    writes preserve full Rails Dirty semantics.
//! 4. Models whose non-synthetic methods write a baseline column ivar directly
//!    fall back cleanly to `@__rh_raw_row = row` without losing Dirty tracking.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema.define(version: 1) do
  create_table :boards do |t|
    t.string :name, null: false
  end
  create_table :tasks do |t|
    t.integer :board_id, null: false
    t.string :title, null: false
    t.text :body
    t.integer :points, null: false, default: 0
    t.json :meta
    t.datetime :due_at
  end
  create_table :direct_ivar_tasks do |t|
    t.string :title, null: false
  end
  create_table :dynamic_ivar_tasks do |t|
    t.string :title, null: false
  end
  create_table :reopened_tasks do |t|
    t.string :title, null: false
  end
  create_table :param_default_tasks do |t|
    t.string :title, null: false
  end
  create_table :dup_hook_tasks do |t|
    t.string :title, null: false
  end
  create_table :dynamic_send_tasks do |t|
    t.string :title, null: false
  end
  create_table :splat_send_tasks do |t|
    t.string :title, null: false
  end
  create_table :bound_method_tasks do |t|
    t.string :title, null: false
  end
end
"#;

const APPLICATION_RECORD: &str =
    "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n";

const BOARD_MODEL: &str = r#"class Board < ApplicationRecord
  has_many :tasks
end
"#;

const TASK_MODEL: &str = r#"class Task < ApplicationRecord
  belongs_to :board
  attribute :scratch, :integer
  attribute :bonus, :integer, default: 5
  attribute :tag_label, :string

  def cached_note
    return @cached_note if defined?(@cached_note)
    instance_variable_set(:@cached_note, "note:#{title}")
  end

  def clear_cached_note
    remove_instance_variable(:@cached_note) if instance_variable_defined?(:@cached_note)
  end
end
"#;

const DIRECT_IVAR_MODEL: &str = r#"class DirectIvarTask < ApplicationRecord
  def sneak_overwrite(new_title)
    @title = new_title
  end
end
"#;

const DYNAMIC_IVAR_MODEL: &str = r#"class DynamicIvarTask < ApplicationRecord
  def sneak_set(ivar, val)
    instance_variable_set(ivar, val)
  end
end
"#;

const REOPENED_TASK_MODEL: &str = r#"class ReopenedTask < ApplicationRecord
end
"#;

const REOPENED_TASK_EXT: &str = r#"class ReopenedTask
  def sneak_reopen(new_title)
    @title = new_title
  end
end
"#;

const PARAM_DEFAULT_TASK_MODEL: &str = r#"class ParamDefaultTask < ApplicationRecord
  def overwrite(value = (@title = "FromDefault"))
    value
  end
end
"#;

const DUP_HOOK_TASK_MODEL: &str = r#"class DupHookTask < ApplicationRecord
  attr_reader :seen_id_was_in_after_init, :seen_id_changed_in_after_init

  after_initialize do
    if id.nil? && !@seen_id_was_in_after_init
      @seen_id_was_in_after_init = attribute_was("id")
      @seen_id_changed_in_after_init = attribute_changed?("id")
    end
  end
end
"#;

const DYNAMIC_SEND_TASK_MODEL: &str = r#"class DynamicSendTask < ApplicationRecord
  def overwrite(writer)
    send(writer, :@title, "ViaDynamicSend")
  end
end
"#;

const SPLAT_SEND_TASK_MODEL: &str = r#"class SplatSendTask < ApplicationRecord
  def overwrite(*pair)
    send(*pair, "ViaSplatSend")
  end
end
"#;

const BOUND_METHOD_TASK_MODEL: &str = r#"class BoundMethodTask < ApplicationRecord
  def overwrite(new_title)
    method(:instance_variable_set).call(:@title, new_title)
  end
end
"#;

#[test]
fn cruby_perf_cow_lazy_dirty_raw_row() {
    let run = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("app/models/application_record.rb", APPLICATION_RECORD)
        .write("app/models/board.rb", BOARD_MODEL)
        .write("app/models/task.rb", TASK_MODEL)
        .write("app/models/direct_ivar_task.rb", DIRECT_IVAR_MODEL)
        .write("app/models/dynamic_ivar_task.rb", DYNAMIC_IVAR_MODEL)
        .write("app/models/reopened_task.rb", REOPENED_TASK_MODEL)
        .write("lib/reopened_task_ext.rb", REOPENED_TASK_EXT)
        .write("app/models/param_default_task.rb", PARAM_DEFAULT_TASK_MODEL)
        .write("app/models/dup_hook_task.rb", DUP_HOOK_TASK_MODEL)
        .write("app/models/dynamic_send_task.rb", DYNAMIC_SEND_TASK_MODEL)
        .write("app/models/splat_send_task.rb", SPLAT_SEND_TASK_MODEL)
        .write("app/models/bound_method_task.rb", BOUND_METHOD_TASK_MODEL)
        .write(
            "test/models/perf_cow_lazy_dirty_test.rb",
            r##"require "test_helper"

class PerfCowLazyDirtyTest < ActiveSupport::TestCase
  test "CoW lazy dirty stores true without retaining row Arrays and captures exact baseline on first mutation" do
    b1 = Board.create!(name: "B1")
    b2 = Board.create!(name: "B2")
    t0 = Time.utc(2026, 8, 1, 12, 0, 0)
    task = Task.create!(board: b1, title: "Orig", body: "Detail", points: 5, meta: { "v" => 1 }, due_at: t0)

    assert Task._rh_cow_lazy_dirty?

    # 1. Read-only full hydration stores `@__rh_raw_row == true` (no retained row Array)
    loaded = Task.find(task.id)
    assert_equal true, loaded.instance_variable_get(:@__rh_raw_row)
    assert_nil loaded.instance_variable_get(:@__last_saved_attributes)
    assert_nil loaded.instance_variable_get(:@__rh_raw_cols)
    assert_equal "Orig", loaded.title
    assert_equal({ "v" => 1 }, loaded.meta)
    assert_equal true, loaded.instance_variable_get(:@__rh_raw_row), "reads must not materialize dirty baseline"

    # 2. Setter mutation captures original baseline BEFORE overwriting ivar
    loaded.title = "Edited"
    assert_nil loaded.instance_variable_get(:@__rh_raw_row)
    assert loaded.changed?
    assert_equal "Orig", loaded.title_was
    assert_equal({ "title" => ["Orig", "Edited"] }, loaded.changes)
    loaded.restore_attribute!("title")
    refute loaded.changed?
    assert_equal "Orig", loaded.title

    # 3. `[]=` mutation captures original baseline
    loaded2 = Task.find(task.id)
    assert_equal true, loaded2.instance_variable_get(:@__rh_raw_row)
    loaded2[:points] = 99
    assert_equal({ "points" => [5, 99] }, loaded2.changes)
    loaded2.save!
    assert_equal({ "points" => [5, 99] }, loaded2.saved_changes)

    # 4. `belongs_to=` setter captures original board_id baseline
    loaded3 = Task.find(task.id)
    assert_equal true, loaded3.instance_variable_get(:@__rh_raw_row)
    loaded3.board = b2
    assert_equal({ "board_id" => [b1.id, b2.id] }, loaded3.changes)

    # 5. In-place JSON mutation (alone and combined with setter write) is tracked accurately
    loaded4 = Task.find(task.id)
    assert_equal true, loaded4.instance_variable_get(:@__rh_raw_row)
    loaded4.meta["v"] = 2
    assert loaded4.changed?
    assert_equal([{ "v" => 1 }, { "v" => 2 }], loaded4.changes["meta"])
    loaded4.save!
    assert_equal({ "v" => 2 }, Task.find(task.id).meta)

    loaded4b = Task.find(task.id)
    loaded4b.meta["v"] = 3
    loaded4b.title = "WithJson"
    assert_equal({ "meta" => [{ "v" => 2 }, { "v" => 3 }], "title" => ["Orig", "WithJson"] }, loaded4b.changes)

    # 6. Partial select uses `@__rh_raw_row == true` (no retained raw row or cols) and tracks unloaded writes
    partial = Task.select(:id, :title).find(task.id)
    assert_equal true, partial.instance_variable_get(:@__rh_raw_row)
    assert_nil partial.instance_variable_get(:@__rh_raw_cols)
    partial.body = "Loaded later"
    assert partial.changed?
    assert_equal [nil, "Loaded later"], partial.changes["body"]
    partial.title = "PartialEdit"
    assert_equal ["Orig", "PartialEdit"], partial.changes["title"]

    # 7. `dup` isolates copy without materializing or mutating source
    src = Task.find(task.id)
    copy = src.dup
    assert_equal true, src.instance_variable_get(:@__rh_raw_row)
    assert_nil copy.instance_variable_get(:@__rh_raw_row)
    assert copy.new_record?
    refute src.changed?

    # 8. Non-column `attribute` writers capture baseline before mutating
    attr_rec = Task.find(task.id)
    assert_equal true, attr_rec.instance_variable_get(:@__rh_raw_row)
    attr_rec.scratch = 7
    assert_nil attr_rec.instance_variable_get(:@__rh_raw_row)
    assert_equal({ "scratch" => [nil, 7] }, attr_rec.changes)

    attr_rec2 = Task.find(task.id)
    assert_equal true, attr_rec2.instance_variable_get(:@__rh_raw_row)
    attr_rec2.bonus = 9
    assert_nil attr_rec2.instance_variable_get(:@__rh_raw_row)
    assert_equal({ "bonus" => [5, 9] }, attr_rec2.changes)

    attr_rec3 = Task.find(task.id)
    assert_equal 5, attr_rec3.bonus
    attr_rec3.bonus = 11
    assert_equal({ "bonus" => [5, 11] }, attr_rec3.changes)

    # 9. `dup` preserves original primary-key Dirty baseline through `after_initialize`
    dh_orig = DupHookTask.find(DupHookTask.create!(title: "DupOrig").id)
    assert DupHookTask._rh_cow_lazy_dirty?
    assert_equal true, dh_orig.instance_variable_get(:@__rh_raw_row)
    dh_copy = dh_orig.dup
    assert_equal true, dh_orig.instance_variable_get(:@__rh_raw_row)
    assert_equal dh_orig.id, dh_copy.seen_id_was_in_after_init
    assert_equal true, dh_copy.seen_id_changed_in_after_init
    assert_nil dh_copy.instance_variable_get(:@__rh_raw_row)
    assert_nil dh_copy.instance_variable_get(:@__last_saved_attributes)
    assert dh_copy.new_record?
    refute dh_orig.changed?

    # 10. Coerced text (SQLite BLOB or selected Integer under text column) falls back to retained row so in-place edits stay tracked
    ActiveRecord::Base.connection.execute("UPDATE tasks SET body = CAST('BlobText' AS BLOB) WHERE id = #{task.id}")
    blob_rec = Task.find(task.id)
    assert_instance_of Array, blob_rec.instance_variable_get(:@__rh_raw_row)
    blob_rec.body << "!"
    assert blob_rec.changed?
    assert_equal ["BlobText", "BlobText!"], blob_rec.changes["body"]

    int_text_rec = Task.select("id, 42 AS title").find(task.id)
    assert_instance_of Array, int_text_rec.instance_variable_get(:@__rh_raw_row)
    int_text_rec.title << "x"
    assert int_text_rec.changed?
    assert_equal ["42", "42x"], int_text_rec.changes["title"]

    decl_blob_rec = Task.select("id, CAST('BlobLabel' AS BLOB) AS tag_label").find(task.id)
    assert_instance_of Array, decl_blob_rec.instance_variable_get(:@__rh_raw_row)
    decl_blob_rec.tag_label << "!"
    assert decl_blob_rec.changed?
    assert_equal ["BlobLabel", "BlobLabel!"], decl_blob_rec.changes["tag_label"]

    decl_int_rec = Task.select("id, 42 AS tag_label").find(task.id)
    assert_instance_of Array, decl_int_rec.instance_variable_get(:@__rh_raw_row)
    decl_int_rec.tag_label << "!"
    assert decl_int_rec.changed?
    assert_equal ["42", "42!"], decl_int_rec.changes["tag_label"]

    # 11. `reload` resets cleanly; non-column memoization ivar_set does not disqualify CoW
    assert_equal "note:Orig", loaded.cached_note
    loaded.clear_cached_note
    loaded3.reload
    refute loaded3.changed?
    assert_equal b1.id, loaded3.board_id
  end

  test "model with non-synthetic, reopened, param-default, or dynamic column ivar write falls back cleanly to raw row Array" do
    rec = DirectIvarTask.create!(title: "Start")
    refute DirectIvarTask._rh_cow_lazy_dirty?

    loaded = DirectIvarTask.find(rec.id)
    assert_instance_of Array, loaded.instance_variable_get(:@__rh_raw_row)
    loaded.sneak_overwrite("Sneaky")
    assert loaded.changed?
    assert_equal ["Start", "Sneaky"], loaded.changes["title"]

    drec = DynamicIvarTask.create!(title: "DynStart")
    refute DynamicIvarTask._rh_cow_lazy_dirty?
    dloaded = DynamicIvarTask.find(drec.id)
    assert_instance_of Array, dloaded.instance_variable_get(:@__rh_raw_row)
    dloaded.sneak_set(:@title, "DynEdited")
    assert dloaded.changed?
    assert_equal ["DynStart", "DynEdited"], dloaded.changes["title"]

    srec = DynamicSendTask.create!(title: "SendStart")
    refute DynamicSendTask._rh_cow_lazy_dirty?
    sloaded = DynamicSendTask.find(srec.id)
    assert_instance_of Array, sloaded.instance_variable_get(:@__rh_raw_row)
    sloaded.overwrite(:instance_variable_set)
    assert sloaded.changed?
    assert_equal ["SendStart", "ViaDynamicSend"], sloaded.changes["title"]

    sprec = SplatSendTask.create!(title: "SplatStart")
    refute SplatSendTask._rh_cow_lazy_dirty?
    sploaded = SplatSendTask.find(sprec.id)
    assert_instance_of Array, sploaded.instance_variable_get(:@__rh_raw_row)
    sploaded.overwrite(:instance_variable_set, :@title)
    assert sploaded.changed?
    assert_equal ["SplatStart", "ViaSplatSend"], sploaded.changes["title"]

    brec = BoundMethodTask.create!(title: "BoundStart")
    refute BoundMethodTask._rh_cow_lazy_dirty?
    bloaded = BoundMethodTask.find(brec.id)
    assert_instance_of Array, bloaded.instance_variable_get(:@__rh_raw_row)
    bloaded.overwrite("ViaMethodRef")
    assert bloaded.changed?
    assert_equal ["BoundStart", "ViaMethodRef"], bloaded.changes["title"]

    require "reopened_task_ext"
    rrec = ReopenedTask.create!(title: "ReopenStart")
    refute ReopenedTask._rh_cow_lazy_dirty?
    rloaded = ReopenedTask.find(rrec.id)
    refute_equal true, rloaded.instance_variable_get(:@__rh_raw_row)
    rloaded.sneak_reopen("ReopenEdited")
    assert rloaded.changed?
    assert_equal ["ReopenStart", "ReopenEdited"], rloaded.changes["title"]

    prec = ParamDefaultTask.create!(title: "ParamStart")
    refute ParamDefaultTask._rh_cow_lazy_dirty?
    ploaded = ParamDefaultTask.find(prec.id)
    assert_instance_of Array, ploaded.instance_variable_get(:@__rh_raw_row)
    ploaded.overwrite
    assert ploaded.changed?
    assert_equal ["ParamStart", "FromDefault"], ploaded.changes["title"]
  end
end
"##,
        )
        .run_test("test/models/perf_cow_lazy_dirty_test.rb");

    run.assert_passes();
}
