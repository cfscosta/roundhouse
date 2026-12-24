//! End-to-end CRuby regression suite for:
//! 1. `class << self; include M; end` / `send(:include, M)` hoisting `extend M`
//!    to the enclosing class body (never double-wrapped inside `class << self`).
//! 2. `Array[Hash]#pluck(:key)` / untyped `Array#pluck(:key)` lowering through
//!    indexed `[]` access instead of `assoc_pluck` reader dispatch, while typed
//!    `Array[Model]#pluck(:col)` keeps reader dispatch.
//! 3. Nested classes/Structs defined inside shared `test/support/*.rb` helper
//!    modules carried onto test classes that reference them.
//! 4. Bare top-level constants in spliced test helpers rooted to `::Const` when
//!    shadowed by a test class's own local constant/Struct.
//! 5. Fixture calls in helper parameter defaults, included per-test helper
//!    modules, and CRuby `TestBase` dynamic fixture accessors.
//! 6. `super` chaining across reopened `ActionDispatch::IntegrationTest` ->
//!    `ActiveSupport::TestCase` helpers (including constants referenced by the
//!    farther definition and implicit block forwarding).

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "owners", force: :cascade do |t|
    t.string "name", null: false
  end

  create_table "items", force: :cascade do |t|
    t.integer "owner_id", null: false
    t.string "name", null: false
  end
end
"#;

const OWNER_RB: &str = r#"class Owner < ApplicationRecord
  has_many :items
end
"#;

const ITEM_RB: &str = r#"class Item < ApplicationRecord
  belongs_to :owner

  def self.extract_codes(rows)
    rows.pluck(:code)
  end

  def self.item_names
    records = order(:name).to_a
    records.pluck(:name)
  end
end
"#;

const MIXIN_A_RB: &str = r#"module SingletonMixinA
  def from_include
    "included_on_singleton"
  end
end
"#;

const MIXIN_B_RB: &str = r#"module SingletonMixinB
  def from_send_include
    "sent_on_singleton"
  end
end
"#;

const SERVICE_RB: &str = r##"class GreetingService
  class << self
    include SingletonMixinA
    send(:include, SingletonMixinB)

    def combined
      "#{from_include}:#{from_send_include}"
    end
  end
end
"##;

const OWNERS_YML: &str = r#"alice:
  name: Alice
bob:
  name: Bob
"#;

const SAMPLE_HELPERS_RB: &str = r#"module SampleHelpers
  StubClient = Struct.new(:reply) do
    def fetch
      reply.respond_to?(:call) ? reply.call : reply
    end
  end

  def fetch_with_stub(value)
    StubClient.new(value).fetch
  end

  def create_sample_item(name: "Widget", owner: owners(:alice))
    Item.create!(name: name, owner: owner)
  end
end
"#;

const WALK_SUPPORT_RB: &str = r#"module WalkSupport
  def owner_pair
    [ owners(:alice).name, owners(:bob).name ]
  end

  def dynamic_owner(label)
    send(:owners, label).name
  end
end
"#;

const TEST_HELPER_RB: &str = r##"ENV["RAILS_ENV"] ||= "test"
require_relative "../config/environment"
require "rails/test_help"
require_relative "support/sample_helpers"
require_relative "support/walk_support"

module ActiveSupport
  class TestCase
    include SampleHelpers
    fixtures :all

    BASE_MARKER = "from_test_case".freeze

    def setup_context(prefix = "ctx")
      res = "#{prefix}:#{BASE_MARKER}"
      block_given? ? yield(res) : res
    end
  end
end

class ActionDispatch::IntegrationTest
  def setup_context(prefix = "ctx")
    base = super
    "#{base}:integration"
  end
end
"##;

const CORE_TEST_RB: &str = r##"require "test_helper"

class CoreParityTest < ActionDispatch::IntegrationTest
  include WalkSupport

  test "singleton include, hash pluck, shared nested struct, fixtures, and reopened super" do
    # 1. class << self; include M; send(:include, M2); end
    assert_equal "included_on_singleton", GreetingService.from_include
    assert_equal "sent_on_singleton", GreetingService.from_send_include
    assert_equal "included_on_singleton:sent_on_singleton", GreetingService.combined

    # 2. Array[Hash]#pluck and untyped Array#pluck vs typed Array[Model]#pluck
    hashes = [ { code: "c1" }, { code: "c2" } ]
    assert_equal [ "c1", "c2" ], hashes.pluck(:code)
    assert_equal [ "c1", "c2" ], Item.extract_codes(hashes)

    created = create_sample_item(name: "Alpha")
    assert_equal "Alice", created.owner.name
    assert_equal [ "Alpha" ], Item.item_names

    # 3. Nested Struct inside shared helper module (both via helper and qualified)
    assert_equal "pong", fetch_with_stub("pong")
    assert_equal "direct", SampleHelpers::StubClient.new(-> { "direct" }).fetch

    # 5. Included per-test helper module fixture calls + dynamic TestBase accessor
    assert_equal [ "Alice", "Bob" ], owner_pair
    assert_equal "Bob", dynamic_owner(:bob)
    assert_equal [ "Alice", "Bob" ], Array(send(:owners, :alice, :bob)).map(&:name)

    # 6. Reopened ActionDispatch::IntegrationTest#setup_context calling super into TestCase
    assert_equal "ok:from_test_case:integration", setup_context("ok")
    assert_equal "[ok:from_test_case]:integration", setup_context("ok") { |v| "[#{v}]" }
  end
end
"##;

const SHADOWED_CONST_TEST_RB: &str = r#"require "test_helper"

class ShadowedConstTest < ActiveSupport::TestCase
  Item = Struct.new(:label, keyword_init: true)

  test "local Struct named after a model does not shadow ::Item in spliced helpers" do
    local = Item.new(label: "local-only")
    assert_equal "local-only", local.label

    record = create_sample_item(name: "Persisted")
    assert_equal "Persisted", record.name
    assert_equal 1, ::Item.where(name: "Persisted").count
  end
end
"#;

#[test]
fn cruby_singleton_class_include_hash_pluck_and_test_helpers_pass() {
    let app = || {
        emit_and_run::empty_app()
            .write("db/schema.rb", SCHEMA)
            .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
            .write(
                "app/controllers/application_controller.rb",
                "class ApplicationController < ActionController::Base\nend\n",
            )
            .write(
                "app/models/application_record.rb",
                "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
            )
            .write("app/models/owner.rb", OWNER_RB)
            .write("app/models/item.rb", ITEM_RB)
            .write("app/models/singleton_mixin_a.rb", MIXIN_A_RB)
            .write("app/models/singleton_mixin_b.rb", MIXIN_B_RB)
            .write("app/models/greeting_service.rb", SERVICE_RB)
            .write("test/fixtures/owners.yml", OWNERS_YML)
            .write("test/support/sample_helpers.rb", SAMPLE_HELPERS_RB)
            .write("test/support/walk_support.rb", WALK_SUPPORT_RB)
            .write("test/test_helper.rb", TEST_HELPER_RB)
            .write("test/models/core_parity_test.rb", CORE_TEST_RB)
            .write("test/models/shadowed_const_test.rb", SHADOWED_CONST_TEST_RB)
    };

    let errors = app().check_errors();
    assert!(errors.is_empty(), "unexpected check errors: {errors:#?}");
    app()
        .run_tests(&[
            "test/models/core_parity_test.rb",
            "test/models/shadowed_const_test.rb",
        ])
        .assert_passes();
}
