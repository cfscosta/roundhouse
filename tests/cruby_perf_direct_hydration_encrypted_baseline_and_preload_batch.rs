//! Regression tests for CRuby direct hydration of replayed class-body models,
//! lazy encrypted Dirty baselines, and level-wise cross-branch preloader batching:
//! 1. A model with a replayed class-body macro (registering `after_commit` via
//!    runtime callbacks) uses direct row hydration (`_hydrate_from_row`), lazy
//!    Dirty baseline, and performs 0 `ActiveRecord::Encryption.decrypt_column`
//!    calls when hydrating and reading unencrypted columns, while preserving full
//!    decryption, Dirty tracking (`changed?`, `*_changed?`, `*_was`), and save
//!    re-encryption on mutated encrypted columns.
//! 2. A replayed class-body macro that registers runtime `after_initialize`,
//!    overrides a column writer, or prepends a custom module automatically blocks
//!    direct hydration and falls back cleanly to `_from_stmt_fallback`.
//! 3. Cross-branch nested `includes(from_node: { parent: :items }, to_node: { parent: :items })`
//!    uses `bt_group` `_hydrate_all` and level-wise `ActiveRecord::PreloaderBatch.run`
//!    to issue 1 query per table (`nodes`, `parents`, `items`) instead of duplicating
//!    queries across sibling branches, while preserving already-loaded associations
//!    and reading FKs via direct column getters (`r.<fk>`).

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema.define(version: 1) do
  create_table :parents do |t|
    t.string :name, null: false
  end
  create_table :items do |t|
    t.integer :parent_id, null: false
    t.string :label, null: false
  end
  create_table :nodes do |t|
    t.integer :parent_id, null: false
    t.string :title, null: false
    t.text :secret_token
    t.json :meta
  end
  create_table :links do |t|
    t.integer :from_node_id, null: false
    t.integer :to_node_id, null: false
    t.string :kind, null: false
  end
  create_table :guarded_after_init_records do |t|
    t.string :name, null: false
  end
  create_table :guarded_writer_records do |t|
    t.string :name, null: false
  end
end
"#;

const APPLICATION_RECORD: &str =
    "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n";

const AUDIT_MACRO_CONCERN: &str = r##"module AuditMacro
  extend ActiveSupport::Concern

  class_methods do
    def audited_commits(label: :default)
      @audit_label = label
      send(:after_commit, :record_audit_ping)
    end

    def attach_runtime_after_init(enabled: true)
      @after_init_enabled = enabled
      after_initialize :mark_runtime_init if enabled
    end
  end

  def record_audit_ping
    @audit_pinged = true
  end

  def mark_runtime_init
    @runtime_init_ran = true
  end

  def runtime_init_ran?
    @runtime_init_ran == true
  end
end
"##;

const PARENT_MODEL: &str = r#"class Parent < ApplicationRecord
  has_many :items
end
"#;

const ITEM_MODEL: &str = r#"class Item < ApplicationRecord
  belongs_to :parent
end
"#;

const NODE_MODEL: &str = r#"class Node < ApplicationRecord
  include AuditMacro
  audited_commits(label: :node)

  belongs_to :parent
  encrypts :secret_token
end
"#;

const LINK_MODEL: &str = r#"class Link < ApplicationRecord
  belongs_to :from_node, class_name: "Node"
  belongs_to :to_node, class_name: "Node"
end
"#;

const GUARDED_AFTER_INIT_MODEL: &str = r#"class GuardedAfterInitRecord < ApplicationRecord
  include AuditMacro
  attach_runtime_after_init(enabled: true)
end
"#;

const GUARDED_WRITER_MODEL: &str = r#"class GuardedWriterRecord < ApplicationRecord
  include AuditMacro
  audited_commits(label: :writer)
end
"#;

const ENCRYPTION_INIT: &str = r#"ActiveRecord::Encryption.configure(
  primary_key: "0123456789abcdef0123456789abcdef",
  deterministic_key: "abcdef0123456789abcdef0123456789",
  key_derivation_salt: "salt-for-direct-hydration-tests"
)
"#;

#[test]
fn cruby_direct_hydration_encrypted_baseline_and_preload_batch() {
    let run = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("config/initializers/encryption.rb", ENCRYPTION_INIT)
        .write("app/models/application_record.rb", APPLICATION_RECORD)
        .write("app/models/concerns/audit_macro.rb", AUDIT_MACRO_CONCERN)
        .write("app/models/parent.rb", PARENT_MODEL)
        .write("app/models/item.rb", ITEM_MODEL)
        .write("app/models/node.rb", NODE_MODEL)
        .write("app/models/link.rb", LINK_MODEL)
        .write("app/models/guarded_after_init_record.rb", GUARDED_AFTER_INIT_MODEL)
        .write("app/models/guarded_writer_record.rb", GUARDED_WRITER_MODEL)
        .write(
            "test/models/direct_hydration_preload_batch_test.rb",
            r##"require "test_helper"

class DirectHydrationPreloadBatchTest < ActiveSupport::TestCase
  test "replayed class-body model with encrypts uses direct hydration and lazy encrypted Dirty baseline" do
    p1 = Parent.create!(name: "P1")
    n1 = Node.create!(parent: p1, title: "Alpha", secret_token: "top-secret-1", meta: { "v" => 1 })
    n2 = Node.create!(parent: p1, title: "Beta", secret_token: "top-secret-2", meta: { "v" => 2 })

    assert Node.method_defined?(:_hydrate_from_row), "expected Node (replayed class body) to emit direct hydration"
    refute Node._rh_direct_hydration_blocked?, "expected after_commit-only macro not to block direct hydration"

    decrypt_calls = 0
    orig_decrypt = ActiveRecord::Encryption.method(:decrypt_column)
    ActiveRecord::Encryption.define_singleton_method(:decrypt_column) do |*args|
      decrypt_calls += 1
      orig_decrypt.call(*args)
    end

    fallback_calls = 0
    orig_fallback = Node.method(:_from_stmt_fallback)
    Node.define_singleton_method(:_from_stmt_fallback) do |*args|
      fallback_calls += 1
      orig_fallback.call(*args)
    end

    begin
      loaded = Node.where(id: [n1.id, n2.id]).order(:id).to_a
      assert_equal ["Alpha", "Beta"], loaded.map(&:title)
      assert_equal 0, fallback_calls, "expected direct hydration without _from_stmt_fallback"
      assert_equal 0, decrypt_calls, "expected 0 decrypt_column calls when hydrating and reading unencrypted columns"

      # Lazy Dirty snapshot on _attributes_snapshot still skips eager decryption
      snap = loaded[0]._attributes_snapshot
      assert_kind_of RoundhouseJsonColumn::RawBaseline, snap["secret_token"]
      assert_equal 0, decrypt_calls, "expected _attributes_snapshot to keep secret_token lazy"

      # Reading secret_token decrypts on demand; unchanged record reports changed? == false
      assert_equal "top-secret-1", loaded[0].secret_token
      assert_operator decrypt_calls, :>=, 1
      refute loaded[0].changed?

      # Mutating secret_token tracks dirty changes and persists encrypted value
      loaded[0].secret_token = "rotated-secret"
      assert loaded[0].changed?
      assert_equal ["top-secret-1", "rotated-secret"], loaded[0].changes["secret_token"]
      loaded[0].save!
      reloaded = Node.find(n1.id)
      assert_equal "rotated-secret", reloaded.secret_token
    ensure
      ActiveRecord::Encryption.define_singleton_method(:decrypt_column, orig_decrypt)
      Node.define_singleton_method(:_from_stmt_fallback, orig_fallback)
    end
  end

  test "replayed macro adding runtime after_initialize or overriding column writer falls back cleanly" do
    g1 = GuardedAfterInitRecord.create!(name: "InitCheck")
    assert GuardedAfterInitRecord._rh_direct_hydration_blocked?,
      "expected runtime after_initialize macro to block direct hydration"
    loaded_g1 = GuardedAfterInitRecord.find(g1.id)
    assert loaded_g1.runtime_init_ran?, "expected runtime after_initialize callback to run on loaded record"

    g2 = GuardedWriterRecord.create!(name: "Raw")
    refute GuardedWriterRecord._rh_direct_hydration_blocked?,
      "expected audited_commits-only model to start eligible for direct hydration"
    # Overriding a column writer at runtime bumps the epoch and immediately blocks direct hydration.
    GuardedWriterRecord.define_method(:name=) { |v| @name = "wrapped:#{v}" }
    assert GuardedWriterRecord._rh_direct_hydration_blocked?,
      "expected runtime writer override to block direct hydration"
    loaded_g2 = GuardedWriterRecord.find(g2.id)
    assert loaded_g2.name.start_with?("wrapped:"),
      "expected overridden writer to run during fallback hydration, got #{loaded_g2.name.inspect}"
  end

  test "cross-branch nested includes batches sibling branches into one query per table" do
    p1 = Parent.create!(name: "ParentA")
    p2 = Parent.create!(name: "ParentB")
    Item.create!(parent: p1, label: "A1")
    Item.create!(parent: p1, label: "A2")
    Item.create!(parent: p2, label: "B1")
    n1 = Node.create!(parent: p1, title: "N1", secret_token: "s1")
    n2 = Node.create!(parent: p2, title: "N2", secret_token: "s2")
    n3 = Node.create!(parent: p1, title: "N3", secret_token: "s3")
    Link.create!(from_node: n1, to_node: n2, kind: "forward")
    Link.create!(from_node: n2, to_node: n3, kind: "return")

    queries = []
    sub = ActiveSupport::Notifications.subscribe("sql.active_record") do |_n, _s, _f, _id, payload|
      queries << payload[:sql]
    end
    decrypt_calls = 0
    orig_decrypt = ActiveRecord::Encryption.method(:decrypt_column)
    ActiveRecord::Encryption.define_singleton_method(:decrypt_column) do |*args|
      decrypt_calls += 1
      orig_decrypt.call(*args)
    end
    each_row_calls = 0
    orig_each_row = SqliteAdapter.method(:each_row)
    SqliteAdapter.define_singleton_method(:each_row) do |sql, &blk|
      each_row_calls += 1
      orig_each_row.call(sql, &blk)
    end

    begin
      links = Link.order(:id).includes(
        from_node: { parent: :items },
        to_node: { parent: :items }
      ).to_a

      assert_equal 2, links.length
      assert_equal 0, decrypt_calls, "expected 0 decrypt_column calls during cross-branch preload"
      assert_equal 0, each_row_calls, "expected bt_group preload to use _hydrate_all instead of adapter.each_row"

      # Exactly 4 SQL queries total: links, nodes (batched from_node+to_node), parents (merged), items (merged).
      assert_equal 4, queries.length, "expected 4 queries (links, nodes, parents, items), got #{queries.length}:\n#{queries.join("\n")}"

      # Verify zero additional queries when reading all preloaded associations
      before_read = queries.length
      assert_equal ["N1", "N2"], [links[0].from_node.title, links[0].to_node.title]
      assert_equal ["ParentA", "ParentB"], [links[0].from_node.parent.name, links[0].to_node.parent.name]
      assert_equal ["A1", "A2"], links[0].from_node.parent.items.map(&:label).sort
      assert_equal ["B1"], links[0].to_node.parent.items.map(&:label)
      assert_equal ["A1", "A2"], links[1].to_node.parent.items.map(&:label).sort
      assert_equal before_read, queries.length, "expected 0 N+1 queries reading preloaded tree"

      # Verify already-loaded association on one owner is preserved without re-querying it
      held_node = Node.new(title: "Preseated", parent: p1)
      l_fresh = Link.order(:id).to_a
      l_fresh[0]._preload_from_node(held_node)
      Link.preload_associations(l_fresh, [{ from_node: :parent, to_node: :parent }])
      assert_same held_node, l_fresh[0].from_node
      assert_equal "N2", l_fresh[0].to_node.title
      assert_equal "ParentB", l_fresh[0].to_node.parent.name

      # Branch-scoped nested specs: only from_node's parent loads :items, while
      # to_node's distinct parent does NOT load unrequested :items (and Parent
      # query is still merged into 1 query across both branches).
      links_split = Link.where(id: links[0].id).includes(
        from_node: { parent: :items },
        to_node: :parent
      ).to_a
      assert links_split[0].from_node.parent.items_loaded?, "from_node parent should have items loaded"
      refute links_split[0].to_node.parent.items_loaded?, "to_node parent must not preload unrequested items"

      # Failed decryption in RawBaseline(:decrypt_json) returns raw ciphertext directly without JSON parsing
      raw_env = '{"p":"invalid","h":{"iv":"AAAA","at":"BBBB"}}'
      bad_json_baseline = RoundhouseJsonColumn.raw_encrypted_json_baseline(raw_env, false, false, :load)
      assert_equal raw_env, bad_json_baseline.decode

      # Tableless subclass inheriting preload_associations does not recurse in PreloaderBatch fallback
      special_cls = Class.new(Link)
      special_rec = special_cls.new(from_node_id: links[0].from_node_id, to_node_id: links[0].to_node_id, kind: "special")
      assert_instance_of special_cls, special_rec
      special_cls.preload_associations([special_rec], [{ from_node: :parent }])
      assert_equal "N1", special_rec.from_node.title
      assert_equal "ParentA", special_rec.from_node.parent.name

      mixed_base = Link.find(links[0].id)
      mixed_sub = special_cls.new(from_node_id: links[1].from_node_id, to_node_id: links[1].to_node_id, kind: "special2")
      assert_instance_of special_cls, mixed_sub
      Link.preload_associations([mixed_base, mixed_sub], [{ from_node: :parent, to_node: :parent }])
      assert_equal "ParentA", mixed_base.from_node.parent.name
      assert_equal "ParentB", mixed_sub.from_node.parent.name

      # Runtime-overridden foreign-key reader does not divert belongs_to preload key lookup
      overridden = Link.find(links[0].id)
      overridden.define_singleton_method(:from_node_id) { 0 }
      Link.preload_associations([overridden], [{ from_node: :parent, to_node: :parent }])
      assert_equal "N1", overridden.from_node.title
      assert_equal "N2", overridden.to_node.title
    ensure
      ActiveSupport::Notifications.unsubscribe(sub)
      ActiveRecord::Encryption.define_singleton_method(:decrypt_column, orig_decrypt)
      SqliteAdapter.define_singleton_method(:each_row, orig_each_row)
    end
  end
end
"##,
        )
        .run_test("test/models/direct_hydration_preload_batch_test.rb");

    run.assert_passes();
}
