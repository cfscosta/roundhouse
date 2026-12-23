//! `private` / `protected` inside a concern's `included do … end` block
//! are applied, not rejected as dynamic.
//!
//! `included do … end` runs under `class_eval` on the includer, so
//! `private` there is as static as a `private` written directly in a
//! class body — but `reject_dynamic_declarations` flagged ANY marker
//! call found below the class body (an `included do` block is a call's
//! block), which failed the whole file's ingest: `conditional or
//! dynamic visibility declarations are not modeled`, cascading into
//! `include not supported (all targets): Gadget includes unresolved
//! GadgetTools`. The module was dropped whole, not because of anything
//! `polish`/`shine` do, but because `private` appears below the class
//! body at all.
//!
//! Splicing `included do`'s defs onto the includer's emitted body (with
//! visibility) is covered by `included_do_defs_are_spliced_into_the_model_body`
//! and `emit_and_run::defs_in_an_included_block_run_on_the_includer`. The
//! regression proof in the marker tests here is ingest succeeding where it
//! used to fail loud, which is what `src/ingest/visibility.rs` controls.

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::ingest::ingest_app_from_tree;

fn tree(files: &[(&str, &str)]) -> HashMap<PathBuf, Vec<u8>> {
    files.iter().map(|(p, c)| (PathBuf::from(*p), c.as_bytes().to_vec())).collect()
}

const SCHEMA: &str =
    "ActiveRecord::Schema.define do\n  create_table \"gadgets\", force: :cascade do |t|\n  end\nend\n";

fn gadget_tools(included_body: &str) -> String {
    format!(
        "module GadgetTools\n  extend ActiveSupport::Concern\n\n  included do\n{included_body}\n  end\nend\n"
    )
}

fn gadget_app(
    included_body: &str,
) -> Result<roundhouse::App, roundhouse::ingest::IngestError> {
    ingest_app_from_tree(tree(&[
        ("db/schema.rb", SCHEMA),
        (
            "app/models/gadget.rb",
            "class Gadget < ApplicationRecord\n  include GadgetTools\nend\n",
        ),
        ("app/models/concerns/gadget_tools.rb", &gadget_tools(included_body)),
    ]))
}

/// The bare-marker form: `private` with no arguments switches the
/// default for the defs that follow it, same as in an ordinary class
/// body.
#[test]
fn included_do_bare_private_is_applied_not_rejected() {
    gadget_app("    def polish = \"#{shine}!\"\n\n    private\n\n    def shine = \"shiny\"\n")
        .expect("GadgetTools ingests: `private` inside `included do` is applied, not rejected");
}

/// The named-argument form: `private :x` after the fact.
#[test]
fn included_do_named_private_is_applied_not_rejected() {
    gadget_app("    def polish = \"#{shine}!\"\n    def shine = \"shiny\"\n    private :shine\n")
        .expect(
            "GadgetTools ingests: `private :shine` inside `included do` is applied, not rejected",
        );
}

/// `protected`, the third marker the task calls out alongside `private`.
#[test]
fn included_do_protected_is_applied_not_rejected() {
    gadget_app("    def polish = \"#{shine}!\"\n\n    protected\n\n    def shine = \"shiny\"\n")
        .expect("GadgetTools ingests: `protected` inside `included do` is applied, not rejected");
}

/// Thor's command-annotation DSL (`desc`, `long_desc`, `option`, …)
/// describes the next command and defines no methods — a bare marker
/// is still applied alongside one, the same as alongside a plain `def`.
/// This is the Mastodon shape (`lib/mastodon/cli/federation.rb`:
/// `included do; desc …; long_desc …; def self_destruct; …; private;
/// def domain_match_confirmed?; …; end; end`) `marker_mixed_with_unmodeled_call`
/// otherwise rejected: not because `desc`/`long_desc` generate
/// anything, just because they weren't on its allowlist. Like the three
/// `included_do_*_is_applied_not_rejected` tests above, the regression
/// proof available today is ingest succeeding where it used to fail loud.
#[test]
fn included_do_marker_coexists_with_bare_thor_annotations() {
    gadget_app(
        "    desc \"polish\", \"Polish it\"\n    long_desc \"explains polishing in depth\"\n    \
         option :force, type: :boolean\n    def polish = shine\n\n    private\n\n    def shine = \"shiny\"\n",
    )
    .expect("GadgetTools ingests: Thor annotations beside `private` are not an unmodeled call");
}

/// Other dynamic or conditional visibility inside `included do … end`
/// still fails loud — this fix only recognizes the static `private` /
/// `protected` forms, not a marker guarded by a runtime condition.
#[test]
fn included_do_dynamic_visibility_stays_rejected() {
    let err = gadget_app(
        "    def polish = \"#{shine}!\"\n\n    if Rails.env.test?\n      private\n    end\n\n    def shine = \"shiny\"\n",
    )
    .expect_err("conditional visibility inside included do stays rejected");
    assert!(
        format!("{err:?}").contains("not modeled"),
        "expected a not-modeled visibility error, got: {err:?}"
    );
}

/// A marker coexisting with some OTHER call this file's visibility
/// tracking does not itself attribute a method to (`delegate`, here)
/// stays rejected too: accepting it silently would risk shipping the
/// delegated method PUBLIC once something downstream splices it onto
/// the includer, since nothing here verifies `delegate`'s visibility.
/// Same shape `tests/attachment_model_lowering.rs`'s
/// `a_private_delegate_in_an_included_block_is_rejected_at_ingest`
/// already covers on a real concern; this is the generic-fixture
/// companion.
#[test]
fn included_do_marker_mixed_with_an_untracked_call_stays_rejected() {
    let err = gadget_app("    private\n\n    delegate :shine, to: :tool\n")
        .expect_err("a marker mixed with an untracked declaration stays rejected");
    assert!(
        format!("{err:?}").contains("not modeled"),
        "expected a not-modeled visibility error, got: {err:?}"
    );
}

/// An explicit `self.` receiver is the includer, same as no receiver at
/// all — `self.delegate` must be caught exactly like a bare `delegate`
/// call. Fails on b6379ca9 (the receiver check skipped it, so this
/// ingested and would have shipped `shine` public once something
/// downstream splices the delegate onto the includer).
#[test]
fn included_do_marker_mixed_with_a_self_qualified_untracked_call_stays_rejected() {
    let err = gadget_app("    private\n\n    self.delegate :shine, to: :tool\n")
        .expect_err("a marker mixed with a self-qualified untracked declaration stays rejected");
    assert!(
        format!("{err:?}").contains("not modeled"),
        "expected a not-modeled visibility error, got: {err:?}"
    );
}

/// An includer guard (`if`/`unless`) around the untracked call is no
/// safer than writing it directly in the block. Fails on b6379ca9 (the
/// walker only looked at direct, receiverless top-level statements, so
/// a `delegate` nested inside an `if` passed through unseen).
#[test]
fn included_do_marker_mixed_with_an_untracked_call_inside_a_conditional_stays_rejected() {
    let err = gadget_app(
        "    private\n\n    if true\n      delegate :shine, to: :tool\n    end\n",
    )
    .expect_err("a marker mixed with a conditionally-guarded untracked declaration stays rejected");
    assert!(
        format!("{err:?}").contains("not modeled"),
        "expected a not-modeled visibility error, got: {err:?}"
    );
}

/// `included do`'s plain defs land on the includer's own emitted body,
/// with their visibility. That they run is
/// `emit_and_run::defs_in_an_included_block_run_on_the_includer`.
#[test]
fn included_do_defs_are_spliced_into_the_model_body() {
    use roundhouse::emit::ruby;

    let app = gadget_app("    def polish = \"#{shine}!\"\n\n    private\n\n    def shine = \"shiny\"\n")
        .expect("ingest");
    let files = ruby::emit_lowered_models(&app);
    let gadget_rb = files
        .iter()
        .find(|f| f.path.to_string_lossy().ends_with("app/models/gadget.rb"))
        .map(|f| f.content.clone())
        .expect("gadget.rb");
    assert!(gadget_rb.contains("def polish") && gadget_rb.contains("def shine"), "{gadget_rb}");
    assert!(gadget_rb.contains("private :shine") && !gadget_rb.contains("private :polish"), "{gadget_rb}");
}

/// Named visibility (`private :parts=, :part_ids=`) inside `included do`
/// targeting association writers generated by `has_many` (including a constant
/// association name `ASSOCIATION_NAME = :parts`) is carried to every including
/// model as `INHERITED_VISIBILITY` rather than dropping the whole concern.
#[test]
fn included_do_named_private_for_has_many_writers_is_carried_and_enforced() {
    use roundhouse::analyze::{diagnose, Analyzer, DiagnosticKind};
    use roundhouse::emit::ruby;

    let schema = r#"ActiveRecord::Schema.define do
  create_table "gadgets", force: :cascade do |t|
  end
  create_table "parts", force: :cascade do |t|
    t.integer "gadget_id"
  end
end
"#;
    let concern = r#"module GadgetAttachable
  extend ActiveSupport::Concern

  ASSOCIATION_NAME = :parts

  included do
    has_many ASSOCIATION_NAME, class_name: "Part", dependent: :destroy

    private :parts=, :part_ids

    before_validation :normalize_parts
  end

  def normalize_parts
    nil
  end

  def assign_internally(list)
    self.parts = list
  end
end
"#;
    let app_tree = tree(&[
        ("db/schema.rb", schema),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n"),
        ("app/models/part.rb", "class Part < ApplicationRecord\n  belongs_to :gadget\nend\n"),
        ("app/models/gadget.rb", "class Gadget < ApplicationRecord\n  include GadgetAttachable\nend\n"),
        ("app/models/concerns/gadget_attachable.rb", concern),
        (
            "app/lib/external_caller.rb",
            "class ExternalCaller\n  #: (Gadget) -> void\n  def break_encapsulation(g)\n    g.parts = []\n  end\nend\n",
        ),
    ]);

    let mut app = ingest_app_from_tree(app_tree).expect("concern with named private on has_many ingests");
    assert!(
        app.library_classes.iter().any(|c| c.name.0.as_str() == "GadgetAttachable"),
        "GadgetAttachable must be ingested"
    );
    let gadget_model = app.models.iter().find(|m| m.name.0.as_str() == "Gadget").expect("Gadget model");
    assert!(
        gadget_model.associations().any(|a| a.name().as_str() == "parts"),
        "has_many ASSOCIATION_NAME must resolve and splice onto Gadget"
    );

    Analyzer::new(&app).analyze(&mut app);
    let diags = diagnose(&app);
    assert!(
        !diags.iter().any(|d| matches!(&d.kind, DiagnosticKind::Unsupported { construct, .. } if construct.as_str() == "include")),
        "include GadgetAttachable must resolve cleanly: {diags:#?}"
    );
    assert!(
        diags.iter().any(|d| matches!(&d.kind, DiagnosticKind::SendDispatchFailed { method, .. } if method.as_str() == "parts=")
            && d.message.contains("private method")),
        "external call to private `parts=` must be refused by check: {diags:#?}"
    );

    let files = ruby::emit_lowered_models(&app);
    let gadget_rb = files
        .iter()
        .find(|f| f.path.to_string_lossy().ends_with("app/models/gadget.rb"))
        .map(|f| f.content.clone())
        .expect("gadget.rb");
    assert!(
        gadget_rb.contains("private :part_ids"),
        "lowered Gadget must mark synthesized `part_ids` private:\n{gadget_rb}"
    );
    assert!(
        !gadget_rb.contains("private :parts\n"),
        "reader `parts` must remain public:\n{gadget_rb}"
    );
}

#[test]
fn included_do_forward_ref_and_nested_singleton_named_markers_stay_rejected() {
    let forward = gadget_app("    private :shine\n    def shine = \"shiny\"\n")
        .expect_err("forward reference to a later def in included do stays rejected");
    assert!(format!("{forward:?}").contains("not modeled"), "{forward:?}");

    let nested = gadget_app("    class << self\n      private :parts=\n    end\n")
        .expect_err("named marker inside nested class << self in included do stays rejected");
    assert!(format!("{nested:?}").contains("not modeled"), "{nested:?}");
}

#[test]
fn included_do_visibility_review_regressions() {
    use roundhouse::analyze::{diagnose, Analyzer, DiagnosticKind};
    use roundhouse::emit::ruby;

    let schema = r#"ActiveRecord::Schema.define do
  create_table "gadgets", force: :cascade do |t|
  end
  create_table "parts", force: :cascade do |t|
    t.integer "gadget_id"
  end
  create_table "spares", force: :cascade do |t|
    t.integer "gadget_id"
  end
end
"#;

    // 1. Association constant assigned AFTER has_many must bind to the earlier
    // enclosing Catalog::ASSOCIATION_NAME (:parts), not the later local :spares,
    // and without an enclosing binding must remain unbound.
    let late_const = ingest_app_from_tree(tree(&[
        ("db/schema.rb", schema),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n"),
        (
            "app/models/gadget.rb",
            "module Catalog\n  ASSOCIATION_NAME = :parts\n\n  class Gadget < ApplicationRecord\n    has_many ASSOCIATION_NAME\n    ASSOCIATION_NAME = :spares\n  end\nend\n",
        ),
        (
            "app/models/orphan_gadget.rb",
            "class OrphanGadget < ApplicationRecord\n  self.table_name = \"gadgets\"\n  has_many ASSOCIATION_NAME\n  ASSOCIATION_NAME = :spares\nend\n",
        ),
    ]))
    .expect("ingest late const");
    let gadget = late_const.models.iter().find(|m| m.name.0.as_str() == "Catalog::Gadget").unwrap();
    assert!(
        gadget.associations().any(|a| a.name().as_str() == "parts"),
        "has_many must bind to enclosing Catalog::ASSOCIATION_NAME (:parts)"
    );
    assert!(
        !gadget.associations().any(|a| a.name().as_str() == "spares"),
        "later constant assignment must not bind has_many to :spares"
    );
    let orphan = late_const.models.iter().find(|m| m.name.0.as_str() == "OrphanGadget").unwrap();
    assert!(
        !orphan.associations().any(|a| a.name().as_str() == "spares"),
        "later constant assignment with no enclosing binding must not bind has_many"
    );

    // 2. Repeated include, include A, B hook order, concern-only target,
    // ancestor-only model target, and later def redefinition.
    let app_tree = tree(&[
        ("db/schema.rb", schema),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n"),
        (
            "app/lib/hide_token.rb",
            "module HideToken\n  extend ActiveSupport::Concern\n  included do\n    private :token\n  end\nend\n",
        ),
        (
            "app/lib/show_token.rb",
            "module ShowToken\n  extend ActiveSupport::Concern\n  included do\n    public :token\n  end\nend\n",
        ),
        (
            "app/lib/concern_owned.rb",
            "module ConcernOwned\n  extend ActiveSupport::Concern\n  included do\n    private :secret_helper\n  end\n  def secret_helper\n    \"shh\"\n  end\nend\n",
        ),
        // Superclass includes HideToken; subclass repeats it after defining public `token`.
        (
            "app/lib/parent_tool.rb",
            "class ParentTool\n  def token\n    \"p\"\n  end\n  include HideToken\nend\n",
        ),
        (
            "app/lib/child_tool.rb",
            "class ChildTool < ParentTool\n  def token\n    \"c\"\n  end\n  include HideToken\nend\n",
        ),
        // `include HideToken, ShowToken`: ShowToken's hook runs first, then HideToken -> private.
        (
            "app/lib/ordered_tool.rb",
            "class OrderedTool\n  def token\n    \"o\"\n  end\n  include HideToken, ShowToken\nend\n",
        ),
        // Later `def token` after `include HideToken` stays public.
        (
            "app/lib/redefined_tool.rb",
            "class RedefinedTool\n  def token\n    \"first\"\n  end\n  include HideToken\n  def token\n    \"second\"\n  end\nend\n",
        ),
        // Concern-only method made private locally on includer.
        (
            "app/lib/uses_concern_owned.rb",
            "class UsesConcernOwned\n  include ConcernOwned\nend\n",
        ),
        // Model ancestor-only target: Base#token stays public, Gadget#token becomes private.
        (
            "app/models/base_gadget.rb",
            "class BaseGadget < ApplicationRecord\n  self.abstract_class = true\n  def token\n    \"base\"\n  end\nend\n",
        ),
        (
            "app/models/gadget.rb",
            "class Gadget < BaseGadget\n  include HideToken\nend\n",
        ),
        (
            "app/lib/probe.rb",
            concat!(
                "class Probe\n",
                "  #: (ChildTool, OrderedTool, RedefinedTool, UsesConcernOwned, BaseGadget, Gadget) -> void\n",
                "  def check(child, ordered, redefined, uses_concern, base_g, sub_g)\n",
                "    child.token\n",
                "    ordered.token\n",
                "    redefined.token\n",
                "    uses_concern.secret_helper\n",
                "    base_g.token\n",
                "    sub_g.token\n",
                "  end\n",
                "end\n",
            ),
        ),
    ]);

    let mut app = ingest_app_from_tree(app_tree).expect("ingest review regressions");
    Analyzer::new(&app).analyze(&mut app);
    let diags = diagnose(&app);
    let priv_error = |class: &str, method: &str| {
        diags.iter().any(|d| {
            matches!(&d.kind, DiagnosticKind::SendDispatchFailed { method: m, .. } if m.as_str() == method)
                && d.message.contains("private method")
                && d.message.contains(class)
        })
    };

    assert!(!priv_error("ChildTool", "token"), "repeated include must not re-run hook on ChildTool: {diags:#?}");
    assert!(priv_error("OrderedTool", "token"), "include HideToken, ShowToken must end private: {diags:#?}");
    assert!(!priv_error("RedefinedTool", "token"), "later def after include must stay public: {diags:#?}");
    assert!(priv_error("UsesConcernOwned", "secret_helper"), "concern-only target must be private on includer: {diags:#?}");
    assert!(!priv_error("BaseGadget", "token"), "ancestor BaseGadget#token must stay public: {diags:#?}");
    assert!(priv_error("Gadget", "token"), "subclass Gadget#token must be private: {diags:#?}");

    let model_files = ruby::emit_lowered_models(&app);
    let gadget_rb = model_files
        .iter()
        .find(|f| f.path.to_string_lossy().ends_with("app/models/gadget.rb"))
        .map(|f| f.content.clone())
        .expect("gadget.rb");
    assert!(
        gadget_rb.contains("private :token"),
        "emitted Gadget subclass must emit `private :token` for ancestor-only target:\n{gadget_rb}"
    );
    let base_rb = model_files
        .iter()
        .find(|f| f.path.to_string_lossy().ends_with("app/models/base_gadget.rb"))
        .map(|f| f.content.clone())
        .expect("base_gadget.rb");
    assert!(
        !base_rb.contains("private :token"),
        "emitted BaseGadget ancestor must remain public:\n{base_rb}"
    );
}

#[test]
fn included_do_visibility_second_round_regressions() {
    use roundhouse::analyze::{diagnose, Analyzer, DiagnosticKind};
    use roundhouse::emit::ruby;

    let schema = r#"ActiveRecord::Schema.define do
  create_table "gadgets", force: :cascade do |t|
    t.integer "status"
  end
  create_table "parts", force: :cascade do |t|
    t.integer "gadget_id"
  end
end
"#;

    let app_tree = tree(&[
        ("db/schema.rb", schema),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n"),
        ("app/models/part.rb", "class Part < ApplicationRecord\n  belongs_to :gadget\nend\n"),
        (
            "app/lib/hide_token.rb",
            "module HideToken\n  extend ActiveSupport::Concern\n  included do\n    private :token\n  end\nend\n",
        ),
        (
            "app/lib/show_token.rb",
            "module ShowToken\n  extend ActiveSupport::Concern\n  included do\n    public :token\n  end\nend\n",
        ),
        // [12] Plain module whose self.included hook includes HideToken
        (
            "app/lib/loader.rb",
            "module Loader\n  def self.included(base)\n    base.include(HideToken)\n  end\nend\n",
        ),
        // [13] Concern declaring module-body dependency `include HideToken`
        (
            "app/lib/outer_concern.rb",
            "module OuterConcern\n  extend ActiveSupport::Concern\n  include HideToken\n  included do\n    def extra\n      1\n    end\n  end\nend\n",
        ),
        // [11] Mixed visibility marker: `helper` resolved public, only `base_helper` carried
        (
            "app/lib/mixed_marker.rb",
            "module MixedMarker\n  extend ActiveSupport::Concern\n  included do\n    def helper\n      1\n    end\n    private :helper, :base_helper\n    public :helper\n  end\nend\n",
        ),
        // [10] Class-method visibility narrowing observed by class-body constants
        (
            "app/lib/hide_build.rb",
            "module HideBuild\n  extend ActiveSupport::Concern\n  included do\n    private_class_method :build\n  end\nend\n",
        ),
        (
            "app/lib/base_builder.rb",
            "class BaseBuilder\n  def self.build\n    1\n  end\nend\n",
        ),
        (
            "app/lib/sub_builder.rb",
            "class SubBuilder < BaseBuilder\n  BEFORE = respond_to?(:build)\n  include HideBuild\n  HAS_BUILD = respond_to?(:build)\nend\n",
        ),
        // [14] Reopened subclass: superclass already included HideToken
        (
            "app/lib/parent_tool.rb",
            "class ParentTool\n  def token\n    \"parent\"\n  end\n  include HideToken\nend\n",
        ),
        (
            "app/lib/a_reopened_child.rb",
            "class ReopenedChild < ParentTool\nend\n",
        ),
        (
            "app/lib/b_reopened_child.rb",
            "class ReopenedChild\n  def token\n    \"public\"\n  end\n  include HideToken\nend\n",
        ),
        // [12] Synthetic include from Loader stays at Loader's position (after ShowToken)
        (
            "app/lib/hook_order_tool.rb",
            "class HookOrderTool\n  def token\n    \"x\"\n  end\n  include ShowToken\n  include Loader\nend\n",
        ),
        // [13] Module-body dependency HideToken runs when OuterConcern is included
        (
            "app/lib/dep_tool.rb",
            "class DepTool\n  def token\n    \"x\"\n  end\n  include OuterConcern\nend\n",
        ),
        // [15] Local `public :token` after `include HideToken` on a library class
        (
            "app/lib/override_tool.rb",
            "class OverrideTool\n  def token\n    \"x\"\n  end\n  include HideToken\n  public :token\nend\n",
        ),
        // [16] Deferred concern association constant defined AFTER `included do`
        (
            "app/models/concerns/deferred_assoc.rb",
            "module DeferredAssoc\n  extend ActiveSupport::Concern\n  included do\n    has_many ASSOCIATION_NAME, class_name: \"Part\"\n  end\n  ASSOCIATION_NAME = :parts\nend\n",
        ),
        // [17] HideActive concern + enum after/before include
        (
            "app/models/concerns/hide_active.rb",
            "module HideActive\n  extend ActiveSupport::Concern\n  included do\n    private :active?\n  end\nend\n",
        ),
        (
            "app/models/base_gadget.rb",
            "class BaseGadget < ApplicationRecord\n  self.abstract_class = true\n  def base_helper\n    \"b\"\n  end\n  def active?\n    false\n  end\nend\n",
        ),
        // [8] Model `include HideToken, ShowToken`: ShowToken first, HideToken last -> private
        (
            "app/models/ordered_model.rb",
            "class OrderedModel < BaseGadget\n  self.table_name = \"gadgets\"\n  def token\n    \"m\"\n  end\n  include HideToken, ShowToken\nend\n",
        ),
        // [9] Model local `public :token` after `include HideToken` -> public
        (
            "app/models/override_model.rb",
            "class OverrideModel < BaseGadget\n  self.table_name = \"gadgets\"\n  def token\n    \"m\"\n  end\n  include HideToken\n  public :token\nend\n",
        ),
        // [11] & [16] Mixed marker + deferred association constant
        (
            "app/models/mixed_model.rb",
            "class MixedModel < BaseGadget\n  self.table_name = \"gadgets\"\n  include MixedMarker\n  include DeferredAssoc\nend\n",
        ),
        // [17a] Enum AFTER include HideActive -> active? stays public
        (
            "app/models/enum_after_model.rb",
            "class EnumAfterModel < BaseGadget\n  self.table_name = \"gadgets\"\n  include HideActive\n  enum :status, %i[active]\nend\n",
        ),
        // [17b] Enum BEFORE include HideActive -> active? becomes private
        (
            "app/models/enum_before_model.rb",
            "class EnumBeforeModel < BaseGadget\n  self.table_name = \"gadgets\"\n  enum :status, %i[active]\n  include HideActive\nend\n",
        ),
        (
            "app/lib/probe2.rb",
            concat!(
                "class Probe2\n",
                "  #: (OrderedModel, OverrideModel, MixedModel, EnumAfterModel, EnumBeforeModel, HookOrderTool, DepTool, ReopenedChild, OverrideTool) -> void\n",
                "  def check(ord_m, ovr_m, mix_m, enum_after, enum_before, hook_t, dep_t, reop_c, ovr_t)\n",
                "    ord_m.token\n",
                "    ovr_m.token\n",
                "    mix_m.helper\n",
                "    mix_m.base_helper\n",
                "    enum_after.active?\n",
                "    enum_before.active?\n",
                "    hook_t.token\n",
                "    dep_t.token\n",
                "    reop_c.token\n",
                "    ovr_t.token\n",
                "  end\n",
                "end\n",
            ),
        ),
    ]);

    let mut app = ingest_app_from_tree(app_tree).expect("ingest second-round regressions");

    // [16] Deferred constant association resolved
    let mixed_model = app.models.iter().find(|m| m.name.0.as_str() == "MixedModel").expect("MixedModel");
    assert!(
        mixed_model.associations().any(|a| a.name().as_str() == "parts"),
        "[16] deferred ASSOCIATION_NAME = :parts after included do must resolve"
    );

    Analyzer::new(&app).analyze(&mut app);
    let diags = diagnose(&app);
    let priv_error = |class: &str, method: &str| {
        diags.iter().any(|d| {
            matches!(&d.kind, DiagnosticKind::SendDispatchFailed { method: m, .. } if m.as_str() == method)
                && d.message.contains("private method")
                && d.message.contains(class)
        })
    };

    assert!(priv_error("OrderedModel", "token"), "[8] model include HideToken, ShowToken must end private: {diags:#?}");
    assert!(!priv_error("OverrideModel", "token"), "[9] model later public :token must stay public: {diags:#?}");
    assert!(!priv_error("MixedModel", "helper"), "[11] mixed marker helper must stay public: {diags:#?}");
    assert!(priv_error("MixedModel", "base_helper"), "[11] mixed marker base_helper must be private: {diags:#?}");
    assert!(!priv_error("EnumAfterModel", "active?"), "[17] enum after include HideActive must stay public: {diags:#?}");
    assert!(priv_error("EnumBeforeModel", "active?"), "[17] enum before include HideActive must be private: {diags:#?}");
    assert!(priv_error("HookOrderTool", "token"), "[12] synthetic Loader include must stay after ShowToken: {diags:#?}");
    assert!(priv_error("DepTool", "token"), "[13] module-body dependency HideToken must run on DepTool: {diags:#?}");
    assert!(!priv_error("ReopenedChild", "token"), "[14] reopened subclass must inherit ParentTool's HideToken and not rerun hook: {diags:#?}");
    assert!(!priv_error("OverrideTool", "token"), "[15] library class later public :token must stay public: {diags:#?}");

    // Verify emitted Ruby for [9], [10], [15], [17]
    let model_files = ruby::emit_lowered_models(&app);
    let find_file = |files: &[roundhouse::emit::EmittedFile], suffix: &str| -> String {
        files
            .iter()
            .find(|f| f.path.to_string_lossy().ends_with(suffix))
            .map(|f| f.content.clone())
            .unwrap_or_else(|| {
                let paths: Vec<_> = files.iter().map(|f| f.path.display().to_string()).collect();
                panic!("missing emitted file {suffix}; have: {paths:?}")
            })
    };
    let ovr_m_rb = find_file(&model_files, "app/models/override_model.rb");
    assert!(!ovr_m_rb.contains("private :token"), "[9] emitted OverrideModel must keep token public:\n{ovr_m_rb}");
    let enum_after_rb = find_file(&model_files, "app/models/enum_after_model.rb");
    assert!(!enum_after_rb.contains("private :active?"), "[17] emitted EnumAfterModel must keep active? public:\n{enum_after_rb}");
    let enum_before_rb = find_file(&model_files, "app/models/enum_before_model.rb");
    assert!(enum_before_rb.contains("private :active?"), "[17] emitted EnumBeforeModel must mark active? private:\n{enum_before_rb}");

    let lib_files = ruby::emit_library(&app);
    let ovr_t_rb = find_file(&lib_files, "override_tool.rb");
    assert!(!ovr_t_rb.contains("private :token"), "[15] emitted OverrideTool must keep token public:\n{ovr_t_rb}");

    // [10] SubBuilder must emit `private_class_method :build` between BEFORE and HAS_BUILD
    let sub_builder_rb = find_file(&lib_files, "sub_builder.rb");
    let before_pos = sub_builder_rb.find("BEFORE =").expect("BEFORE in sub_builder.rb");
    let priv_pos = sub_builder_rb.find("private_class_method :build").expect("private_class_method :build in sub_builder.rb");
    let has_build_pos = sub_builder_rb.find("HAS_BUILD =").expect("HAS_BUILD in sub_builder.rb");
    assert!(
        before_pos < priv_pos && priv_pos < has_build_pos,
        "[10] private_class_method :build must sit between BEFORE and HAS_BUILD:\n{sub_builder_rb}"
    );
}

#[test]
fn included_do_visibility_third_round_regressions() {
    use roundhouse::analyze::{diagnose, Analyzer, DiagnosticKind};
    use roundhouse::emit::ruby;

    let schema = r#"ActiveRecord::Schema.define do
  create_table "gadgets", force: :cascade do |t|
  end
  create_table "parts", force: :cascade do |t|
    t.integer "gadget_id"
  end
end
"#;

    let app_tree = tree(&[
        ("db/schema.rb", schema),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n"),
        ("app/models/part.rb", "class Part < ApplicationRecord\n  belongs_to :gadget\nend\n"),
        (
            "app/lib/hide_token.rb",
            "module HideToken\n  extend ActiveSupport::Concern\n  included do\n    private :token\n  end\nend\n",
        ),
        (
            "app/lib/show_token.rb",
            "module ShowToken\n  extend ActiveSupport::Concern\n  included do\n    public :token\n  end\nend\n",
        ),
        (
            "app/lib/hide_token_writer.rb",
            "module HideTokenWriter\n  extend ActiveSupport::Concern\n  included do\n    private :token=\n  end\nend\n",
        ),
        (
            "app/lib/hide_parts.rb",
            "module HideParts\n  extend ActiveSupport::Concern\n  included do\n    private :parts\n  end\nend\n",
        ),
        (
            "app/lib/hide_build.rb",
            "module HideBuild\n  extend ActiveSupport::Concern\n  included do\n    private_class_method :build\n  end\nend\n",
        ),
        // [CR#9] Concern defines class_methods { def build } + included { private_class_method :build }
        (
            "app/lib/builder_concern.rb",
            "module BuilderConcern\n  extend ActiveSupport::Concern\n  class_methods do\n    def build\n      1\n    end\n  end\n  included do\n    private_class_method :build\n  end\nend\n",
        ),
        (
            "app/lib/copied_builder_tool.rb",
            "class CopiedBuilderTool\n  include BuilderConcern\nend\n",
        ),
        // [CR#10] Class extends Provider before including HideBuild; module singleton methods on plain include do NOT satisfy private_class_method
        (
            "app/lib/provider.rb",
            "module Provider\n  def build\n    1\n  end\nend\n",
        ),
        (
            "app/lib/extended_builder_tool.rb",
            "class ExtendedBuilderTool\n  extend Provider\n  include HideBuild\nend\n",
        ),
        (
            "app/lib/singleton_only_mod.rb",
            "module SingletonOnlyMod\n  def self.build\n    1\n  end\nend\n",
        ),
        (
            "app/lib/non_extended_tool.rb",
            "class NonExtendedTool\n  include SingletonOnlyMod\n  include HideBuild\nend\n",
        ),
        // [CR#11] Inherited association method `parts` hidden by concern on model subclass and library subclass
        (
            "app/models/parent_gadget.rb",
            "class ParentGadget < ApplicationRecord\n  self.abstract_class = true\n  has_many :parts, foreign_key: :gadget_id\n  def token\n    \"p\"\n  end\n  def token=(v)\n    @token = v\n  end\nend\n",
        ),
        (
            "app/models/hidden_parts_model.rb",
            "class HiddenPartsModel < ParentGadget\n  self.table_name = \"gadgets\"\n  include HideParts\nend\n",
        ),
        (
            "app/models/concrete_gadget.rb",
            "class ConcreteGadget < ApplicationRecord\n  self.table_name = \"gadgets\"\n  has_many :parts, foreign_key: :gadget_id\nend\n",
        ),
        (
            "app/lib/hidden_parts_lib.rb",
            "class HiddenPartsLib < ConcreteGadget\n  include HideParts\nend\n",
        ),
        // [CR#12] Nested model hook before resuming calling hook: A depends on C (public), B runs include C; private :token
        (
            "app/models/concerns/dep_a.rb",
            "module DepA\n  extend ActiveSupport::Concern\n  include ShowToken\nend\n",
        ),
        (
            "app/models/concerns/hook_b.rb",
            "module HookB\n  extend ActiveSupport::Concern\n  included do\n    include ShowToken\n    private :token\n  end\nend\n",
        ),
        (
            "app/models/nested_hook_model.rb",
            "class NestedHookModel < ParentGadget\n  self.table_name = \"gadgets\"\n  include DepA, HookB\nend\n",
        ),
        // [CR#13] Equal-span class_eval loop orders separate statements forward
        (
            "app/lib/hide_loader.rb",
            "module HideLoader\n  def self.included(base)\n    base.include(HideToken)\n  end\nend\n",
        ),
        (
            "app/lib/show_loader.rb",
            "module ShowLoader\n  def self.included(base)\n    base.include(ShowToken)\n  end\nend\n",
        ),
        (
            "app/lib/loop_order_tool.rb",
            "class LoopOrderTool\n  def token\n    \"l\"\n  end\n  %w[HideLoader ShowLoader].each { |m| class_eval(\"include #{m}\") }\nend\n",
        ),
        // [CR#14] Hook origin recorded even when a later direct include names HideToken
        (
            "app/lib/early_hook_tool.rb",
            "class EarlyHookTool\n  def token\n    \"e\"\n  end\n  include HideLoader\n  public :token\n  include HideToken\nend\n",
        ),
        // [CR#15] Class-variable initializer alongside captured local `private :token`
        (
            "app/lib/cvar_marker_tool.rb",
            "class CvarMarkerTool\n  @@cache = nil\n  def token\n    1\n  end\n  private :token\nend\n",
        ),
        // [CR#16] Plain wrapper module's dependency hook does NOT replay onto including class
        (
            "app/lib/concern_owned.rb",
            "module ConcernOwned\n  extend ActiveSupport::Concern\n  included do\n    private :secret_helper\n  end\n  def secret_helper\n    \"shh\"\n  end\nend\n",
        ),
        (
            "app/lib/plain_wrapper.rb",
            "module PlainWrapper\n  include ConcernOwned\nend\n",
        ),
        (
            "app/lib/wrapped_tool.rb",
            "class WrappedTool\n  def secret_helper\n    \"public\"\n  end\n  include PlainWrapper\nend\n",
        ),
        // [CR#17] Later model attr_reader / attr_writer stays public; earlier one becomes private
        (
            "app/models/attr_after_model.rb",
            "class AttrAfterModel < ParentGadget\n  self.table_name = \"gadgets\"\n  include HideToken\n  include HideTokenWriter\n  attr_reader :token\n  attr_writer :token\nend\n",
        ),
        (
            "app/models/attr_before_model.rb",
            "class AttrBeforeModel < ParentGadget\n  self.table_name = \"gadgets\"\n  attr_reader :token\n  attr_writer :token\n  include HideToken\n  include HideTokenWriter\nend\n",
        ),
        (
            "app/lib/probe3.rb",
            concat!(
                "class Probe3\n",
                "  #: (NestedHookModel, LoopOrderTool, EarlyHookTool, CvarMarkerTool, WrappedTool, AttrAfterModel, AttrBeforeModel) -> void\n",
                "  def check(nested_m, loop_t, early_t, cvar_t, wrapped_t, attr_after, attr_before)\n",
                "    nested_m.token\n",
                "    loop_t.token\n",
                "    early_t.token\n",
                "    cvar_t.token\n",
                "    wrapped_t.secret_helper\n",
                "    attr_after.token\n",
                "    attr_after.token = \"x\"\n",
                "    attr_before.token\n",
                "    attr_before.token = \"x\"\n",
                "  end\n",
                "end\n",
            ),
        ),
    ]);

    let mut app = ingest_app_from_tree(app_tree).expect("ingest third-round regressions");
    Analyzer::new(&app).analyze(&mut app);
    let diags = diagnose(&app);
    let priv_error = |class: &str, method: &str| {
        diags.iter().any(|d| {
            matches!(&d.kind, DiagnosticKind::SendDispatchFailed { method: m, .. } if m.as_str() == method)
                && d.message.contains("private method")
                && d.message.contains(class)
        })
    };

    assert!(priv_error("NestedHookModel", "token"), "[CR#12] NestedHookModel#token must end private: {diags:#?}");
    assert!(!priv_error("LoopOrderTool", "token"), "[CR#13] class_eval loop HideLoader then ShowLoader must end public: {diags:#?}");
    assert!(!priv_error("EarlyHookTool", "token"), "[CR#14] HideLoader ran before public :token; later include HideToken must not rerun: {diags:#?}");
    assert!(priv_error("CvarMarkerTool", "token"), "[CR#15] CvarMarkerTool#token must be private: {diags:#?}");
    assert!(!priv_error("WrappedTool", "secret_helper"), "[CR#16] plain PlainWrapper must not replay ConcernOwned hook onto WrappedTool: {diags:#?}");
    assert!(!priv_error("AttrAfterModel", "token"), "[CR#17] later attr_reader :token must stay public: {diags:#?}");
    assert!(!priv_error("AttrAfterModel", "token="), "[CR#17] later attr_writer :token must stay public: {diags:#?}");
    assert!(priv_error("AttrBeforeModel", "token"), "[CR#17] earlier attr_reader :token must become private: {diags:#?}");
    assert!(priv_error("AttrBeforeModel", "token="), "[CR#17] earlier attr_writer :token must become private: {diags:#?}");

    let model_files = ruby::emit_lowered_models(&app);
    let lib_files = ruby::emit_library(&app);
    let find_file = |files: &[roundhouse::emit::EmittedFile], suffix: &str| -> String {
        files
            .iter()
            .find(|f| f.path.to_string_lossy().ends_with(suffix))
            .map(|f| f.content.clone())
            .unwrap_or_else(|| {
                let paths: Vec<_> = files.iter().map(|f| f.path.display().to_string()).collect();
                panic!("missing emitted file {suffix}; have: {paths:?}")
            })
    };

    // [CR#9] Copied concern class method must be defined BEFORE private_class_method :build
    let copied_rb = find_file(&lib_files, "copied_builder_tool.rb");
    let def_pos = copied_rb.find("def self.build").expect("def self.build in copied_builder_tool.rb");
    let priv_pos = copied_rb.find("private_class_method :build").expect("private_class_method :build in copied_builder_tool.rb");
    assert!(
        def_pos < priv_pos,
        "[CR#9] def self.build must precede private_class_method :build:\n{copied_rb}"
    );
    assert_eq!(
        copied_rb.matches("def self.build").count(),
        1,
        "[CR#9] def self.build must not be emitted twice:\n{copied_rb}"
    );

    // [CR#10] Extended module method must be kept and follow `extend Provider`; plain include singleton method must be dropped
    let ext_rb = find_file(&lib_files, "extended_builder_tool.rb");
    let ext_pos = ext_rb.find("extend Provider").expect("extend Provider in extended_builder_tool.rb");
    let ext_priv_pos = ext_rb.find("private_class_method :build").expect("private_class_method :build in extended_builder_tool.rb");
    assert!(
        ext_pos < ext_priv_pos,
        "[CR#10] extend Provider must precede private_class_method :build:\n{ext_rb}"
    );
    let non_ext_rb = find_file(&lib_files, "non_extended_tool.rb");
    assert!(
        !non_ext_rb.contains("private_class_method :build"),
        "[CR#10] ordinary include's singleton method must not satisfy private_class_method :build:\n{non_ext_rb}"
    );

    // [CR#11] Inherited association `parts` stays carried on both model and library subclasses
    let hidden_model_rb = find_file(&model_files, "app/models/hidden_parts_model.rb");
    assert!(
        hidden_model_rb.lines().any(|l| l.trim() == "private :parts"),
        "[CR#11] model subclass must emit exact `private :parts` directive for inherited association reader:\n{hidden_model_rb}"
    );
    let hidden_lib_rb = find_file(&lib_files, "hidden_parts_lib.rb");
    assert!(
        hidden_lib_rb.lines().any(|l| l.trim() == "private :parts"),
        "[CR#11] library subclass must emit exact `private :parts` directive for inherited association reader:\n{hidden_lib_rb}"
    );

    // [CR#17] Emitted AttrAfterModel keeps token/token= public; AttrBeforeModel marks both private
    let attr_after_rb = find_file(&model_files, "app/models/attr_after_model.rb");
    assert!(!attr_after_rb.contains("private :token"), "[CR#17] emitted AttrAfterModel must keep token/token= public:\n{attr_after_rb}");
    let attr_before_rb = find_file(&model_files, "app/models/attr_before_model.rb");
    assert!(attr_before_rb.contains("private :token\n"), "[CR#17] emitted AttrBeforeModel must mark token private:\n{attr_before_rb}");
    assert!(attr_before_rb.contains("private :token="), "[CR#17] emitted AttrBeforeModel must mark token= private:\n{attr_before_rb}");
}

#[test]
fn included_do_visibility_fourth_round_regressions() {
    use roundhouse::analyze::{diagnose, Analyzer, DiagnosticKind};
    use roundhouse::emit::ruby;

    let schema = r#"ActiveRecord::Schema.define do
  create_table "gadgets", force: :cascade do |t|
  end
  create_table "parts", force: :cascade do |t|
    t.integer "gadget_id"
  end
end
"#;

    // [13] Forward-only DSL targets in `included do` stay rejected while
    // post-DSL targets stay supported.
    let fwd_assoc = gadget_app("    private :items\n    has_many :items\n")
        .expect_err("[13] forward-only private :items before has_many :items must be rejected");
    assert!(format!("{fwd_assoc:?}").contains("not modeled"), "{fwd_assoc:?}");

    let fwd_delegate = gadget_app("    private :email\n    delegate :email, to: :owner\n")
        .expect_err("[13] forward-only private :email before delegate must be rejected");
    assert!(format!("{fwd_delegate:?}").contains("not modeled"), "{fwd_delegate:?}");

    let after_delegate = gadget_app("    delegate :email, to: :owner\n    private :email\n");
    assert!(after_delegate.is_ok(), "[13] delegate followed by private :email stays supported: {after_delegate:?}");

    // [12] Nested rooted `class ::Gadget` reopening the same owner must keep
    // `NAME` tainted instead of folding the stale `:parts` value.
    let rooted_reopen = ingest_app_from_tree(tree(&[
        ("db/schema.rb", schema),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n"),
        (
            "app/models/gadget.rb",
            concat!(
                "class Gadget < ApplicationRecord\n",
                "  NAME = :parts\n",
                "  class ::Gadget\n",
                "    NAME = :spares\n",
                "  end\n",
                "  has_many NAME\n",
                "end\n",
            ),
        ),
    ]))
    .expect("ingest rooted reopen");
    let gadget = rooted_reopen.models.iter().find(|m| m.name.0.as_str() == "Gadget").unwrap();
    assert!(
        !gadget.associations().any(|a| a.name().as_str() == "parts"),
        "[12] nested `class ::Gadget` reassignment must taint NAME and not fold stale :parts"
    );

    // [1]..[11], [14]..[16] End-to-end model + library visibility/hook/alias regressions.
    let app_tree = tree(&[
        ("db/schema.rb", schema),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n"),
        (
            "app/lib/hide_token.rb",
            "module HideToken\n  extend ActiveSupport::Concern\n  included do\n    private :token\n  end\n  def token\n    \"secret\"\n  end\nend\n",
        ),
        (
            "app/lib/show_token.rb",
            "module ShowToken\n  extend ActiveSupport::Concern\n  included do\n    public :token\n  end\nend\n",
        ),
        (
            "app/lib/hide_recent.rb",
            "module HideRecent\n  extend ActiveSupport::Concern\n  included do\n    private_class_method :recent\n  end\nend\n",
        ),
        (
            "app/lib/hide_build.rb",
            "module HideBuild\n  extend ActiveSupport::Concern\n  included do\n    private_class_method :build\n  end\nend\n",
        ),
        (
            "app/lib/hide_loader.rb",
            "module HideLoader\n  def self.included(base)\n    base.include(HideToken)\n  end\nend\n",
        ),
        // [1] Model with scope :recent + library subclass hiding :recent
        (
            "app/models/scope_parent_model.rb",
            "class ScopeParentModel < ApplicationRecord\n  self.table_name = \"gadgets\"\n  scope :recent, -> { all }\nend\n",
        ),
        (
            "app/lib/hide_recent_sub.rb",
            "class HideRecentSub < ScopeParentModel\n  include HideRecent\nend\n",
        ),
        // [2] Model inheriting recent, hiding it, then declaring scope :recent (stays public)
        //     vs declaring scope :recent BEFORE include HideRecent (becomes private).
        (
            "app/models/parent_with_recent.rb",
            "class ParentWithRecent < ApplicationRecord\n  self.abstract_class = true\n  def self.recent\n    all\n  end\nend\n",
        ),
        (
            "app/models/scope_after_model.rb",
            "class ScopeAfterModel < ParentWithRecent\n  self.table_name = \"gadgets\"\n  include HideRecent\n  scope :recent, -> { all }\nend\n",
        ),
        (
            "app/models/scope_before_model.rb",
            "class ScopeBeforeModel < ApplicationRecord\n  self.table_name = \"gadgets\"\n  scope :recent, -> { all }\n  include HideRecent\nend\n",
        ),
        // [3] Abstract parent includes HideToken; concrete child overrides token and repeats include HideToken
        (
            "app/models/abstract_hidden_parent.rb",
            "class AbstractHiddenParent < ApplicationRecord\n  self.abstract_class = true\n  include HideToken\nend\n",
        ),
        (
            "app/models/concrete_repeat_child.rb",
            "class ConcreteRepeatChild < AbstractHiddenParent\n  self.table_name = \"gadgets\"\n  def token\n    \"public\"\n  end\n  include HideToken\nend\n",
        ),
        // [4] cattr_accessor default order relative to nested include D inside included do
        (
            "app/lib/d_attr.rb",
            "module DAttr\n  extend ActiveSupport::Concern\n  included do\n    cattr_accessor :mode, default: 1\n  end\nend\n",
        ),
        (
            "app/lib/c_attr_after.rb",
            "module CAttrAfter\n  extend ActiveSupport::Concern\n  included do\n    include DAttr\n    cattr_accessor :mode, default: 2\n  end\nend\n",
        ),
        (
            "app/lib/c_attr_before.rb",
            "module CAttrBefore\n  extend ActiveSupport::Concern\n  included do\n    cattr_accessor :mode, default: 2\n    include DAttr\n  end\nend\n",
        ),
        (
            "app/models/c_attr_after_model.rb",
            "class CAttrAfterModel < ApplicationRecord\n  self.table_name = \"gadgets\"\n  include CAttrAfter\nend\n",
        ),
        (
            "app/models/c_attr_before_model.rb",
            "class CAttrBeforeModel < ApplicationRecord\n  self.table_name = \"gadgets\"\n  include CAttrBefore\nend\n",
        ),
        // [5] include HideToken BEFORE extend ActiveSupport::Concern must not replay onto includers
        (
            "app/lib/pre_ext_concern.rb",
            "module PreExtConcern\n  include HideToken\n  extend ActiveSupport::Concern\nend\n",
        ),
        (
            "app/models/pre_ext_model.rb",
            "class PreExtModel < ApplicationRecord\n  self.table_name = \"gadgets\"\n  def token\n    \"public\"\n  end\n  include PreExtConcern\nend\n",
        ),
        (
            "app/lib/pre_ext_tool.rb",
            "class PreExtTool\n  def token\n    \"public\"\n  end\n  include PreExtConcern\nend\n",
        ),
        // [6] Model `include ShowToken, HideLoader` runs HideLoader -> HideToken BEFORE ShowToken
        (
            "app/models/model_hook_order.rb",
            "class ModelHookOrder < ApplicationRecord\n  self.table_name = \"gadgets\"\n  def token\n    \"public\"\n  end\n  include ShowToken, HideLoader\nend\n",
        ),
        // [7] a_child.rb sorts before z_parent.rb; ZParent includes HideToken via IncludedDoLoader's included do
        (
            "app/lib/included_do_loader.rb",
            "module IncludedDoLoader\n  extend ActiveSupport::Concern\n  included do\n    include HideToken\n  end\nend\n",
        ),
        (
            "app/lib/a_child.rb",
            "class AChild < ZParent\n  def token\n    \"public\"\n  end\n  include HideToken\nend\n",
        ),
        (
            "app/lib/z_parent.rb",
            "class ZParent\n  include IncludedDoLoader\nend\n",
        ),
        // [8] Plain wrapper adds HideToken to Tool's ancestry; later include HideToken must not rerun hook
        (
            "app/lib/plain_hide_wrapper.rb",
            "module PlainHideWrapper\n  include HideToken\nend\n",
        ),
        (
            "app/lib/wrapper_repeat_tool.rb",
            "class WrapperRepeatTool\n  def token\n    \"public\"\n  end\n  include PlainHideWrapper\n  include HideToken\nend\n",
        ),
        // [9] Reopened class running `public :token` overrides earlier opening's concern hook
        (
            "app/lib/reopened_tool.rb",
            "class ReopenedTool\n  include HideToken\nend\n",
        ),
        (
            "app/lib/reopened_tool_ext.rb",
            "class ReopenedTool\n  public :token\nend\n",
        ),
        (
            "app/lib/unreopened_tool.rb",
            "class UnreopenedTool\n  include HideToken\nend\n",
        ),
        // [10] Marker stays at include point when inherited `build` exists, before later `def self.build`
        (
            "app/lib/base_builder.rb",
            "class BaseBuilder\n  def self.build\n    1\n  end\nend\n",
        ),
        (
            "app/lib/sub_builder_redef.rb",
            concat!(
                "class SubBuilderRedef < BaseBuilder\n",
                "  include HideBuild\n",
                "  HAS_BUILD = respond_to?(:build)\n",
                "  def self.build\n",
                "    2\n",
                "  end\n",
                "end\n",
            ),
        ),
        // [11] Compact `module N::Outer; include HideToken` resolves to top-level HideToken even when N::HideToken exists
        (
            "app/lib/n/hide_token.rb",
            "module N\n  module HideToken\n    extend ActiveSupport::Concern\n    included do\n      private :other\n    end\n  end\nend\n",
        ),
        (
            "app/lib/n/outer.rb",
            "module N::Outer\n  extend ActiveSupport::Concern\n  include HideToken\nend\n",
        ),
        (
            "app/lib/compact_ns_tool.rb",
            "class CompactNsTool\n  def token\n    \"public\"\n  end\n  include N::Outer\nend\n",
        ),
        // [14] Reassigned splat constant at attr_reader position does not falsely reset `token` to public
        (
            "app/models/splat_reassign_model.rb",
            concat!(
                "class SplatReassignModel < ApplicationRecord\n",
                "  self.table_name = \"gadgets\"\n",
                "  NAMES = [:token]\n",
                "  NAMES = [:other]\n",
                "  def token\n",
                "    \"secret\"\n",
                "  end\n",
                "  include HideToken\n",
                "  attr_reader *NAMES\n",
                "end\n",
            ),
        ),
        // [15] Alias copies visibility in effect at the alias statement
        (
            "app/models/alias_after_hide_model.rb",
            concat!(
                "class AliasAfterHideModel < ApplicationRecord\n",
                "  self.table_name = \"gadgets\"\n",
                "  def token\n",
                "    \"secret\"\n",
                "  end\n",
                "  include HideToken\n",
                "  alias exposed token\n",
                "end\n",
            ),
        ),
        (
            "app/models/alias_before_hide_model.rb",
            concat!(
                "class AliasBeforeHideModel < ApplicationRecord\n",
                "  self.table_name = \"gadgets\"\n",
                "  def token\n",
                "    \"public\"\n",
                "  end\n",
                "  alias exposed token\n",
                "  include HideToken\n",
                "end\n",
            ),
        ),
        // [16] Earlier marker must not hide a later alias definition; later marker hides earlier alias
        (
            "app/models/alias_redef_after_hide_model.rb",
            concat!(
                "class AliasRedefAfterHideModel < ApplicationRecord\n",
                "  self.table_name = \"gadgets\"\n",
                "  def replacement\n",
                "    \"public\"\n",
                "  end\n",
                "  include HideToken\n",
                "  alias token replacement\n",
                "end\n",
            ),
        ),
        (
            "app/models/alias_redef_before_hide_model.rb",
            concat!(
                "class AliasRedefBeforeHideModel < ApplicationRecord\n",
                "  self.table_name = \"gadgets\"\n",
                "  def replacement\n",
                "    \"public\"\n",
                "  end\n",
                "  alias token replacement\n",
                "  include HideToken\n",
                "end\n",
            ),
        ),
        (
            "app/lib/probe4.rb",
            concat!(
                "class Probe4\n",
                "  #: (ConcreteRepeatChild, PreExtModel, PreExtTool, ModelHookOrder, AChild, WrapperRepeatTool, ReopenedTool, UnreopenedTool, CompactNsTool, SplatReassignModel, AliasAfterHideModel, AliasBeforeHideModel, AliasRedefAfterHideModel, AliasRedefBeforeHideModel) -> void\n",
                "  def check(conc_child, pre_m, pre_t, hook_m, a_child, wrap_t, reopen_t, unreopen_t, ns_t, splat_m, alias_after, alias_before, redef_after, redef_before)\n",
                "    ScopeAfterModel.recent\n",
                "    ScopeBeforeModel.recent\n",
                "    SubBuilderRedef.build\n",
                "    conc_child.token\n",
                "    pre_m.token\n",
                "    pre_t.token\n",
                "    hook_m.token\n",
                "    a_child.token\n",
                "    wrap_t.token\n",
                "    reopen_t.token\n",
                "    unreopen_t.token\n",
                "    ns_t.token\n",
                "    splat_m.token\n",
                "    alias_after.exposed\n",
                "    alias_before.exposed\n",
                "    redef_after.token\n",
                "    redef_before.token\n",
                "  end\n",
                "end\n",
            ),
        ),
    ]);

    let mut app = ingest_app_from_tree(app_tree).expect("ingest fourth-round regressions");
    Analyzer::new(&app).analyze(&mut app);
    let diags = diagnose(&app);
    let priv_error = |class: &str, method: &str| {
        diags.iter().any(|d| {
            matches!(&d.kind, DiagnosticKind::SendDispatchFailed { method: m, .. } if m.as_str() == method)
                && d.message.contains("private method")
                && d.message.contains(class)
        })
    };

    assert!(!priv_error("ScopeAfterModel", "recent"), "[2] later scope :recent must stay public: {diags:#?}");
    assert!(priv_error("ScopeBeforeModel", "recent"), "[2] scope :recent before include HideRecent must be private: {diags:#?}");
    assert!(!priv_error("ConcreteRepeatChild", "token"), "[3] repeated include HideToken on concrete child must not replay hook: {diags:#?}");
    assert!(!priv_error("PreExtModel", "token"), "[5] pre-extend include must not replay onto model: {diags:#?}");
    assert!(!priv_error("PreExtTool", "token"), "[5] pre-extend include must not replay onto library class: {diags:#?}");
    assert!(!priv_error("ModelHookOrder", "token"), "[6] include ShowToken, HideLoader must end public on model: {diags:#?}");
    assert!(!priv_error("AChild", "token"), "[7] a_child.rb sorting before z_parent.rb must still skip ZParent's included-do concern: {diags:#?}");
    assert!(!priv_error("WrapperRepeatTool", "token"), "[8] include PlainHideWrapper then include HideToken must not rerun hook: {diags:#?}");
    assert!(!priv_error("ReopenedTool", "token"), "[9] reopened class running public :token must restore public visibility: {diags:#?}");
    assert!(priv_error("UnreopenedTool", "token"), "[9] without reopening public :token, token must stay private: {diags:#?}");
    assert!(!priv_error("SubBuilderRedef", "build"), "[10] later def self.build must stay public: {diags:#?}");
    assert!(priv_error("CompactNsTool", "token"), "[11] compact N::Outer must resolve HideToken to top-level HideToken: {diags:#?}");
    assert!(priv_error("SplatReassignModel", "token"), "[14] reassigned NAMES splat must leave token private: {diags:#?}");
    assert!(priv_error("AliasAfterHideModel", "exposed"), "[15] alias after include HideToken must copy private visibility: {diags:#?}");
    assert!(!priv_error("AliasBeforeHideModel", "exposed"), "[15] alias before include HideToken must keep public visibility: {diags:#?}");
    assert!(!priv_error("AliasRedefAfterHideModel", "token"), "[16] later alias token replacement must stay public: {diags:#?}");
    assert!(priv_error("AliasRedefBeforeHideModel", "token"), "[16] alias before include HideToken must become private: {diags:#?}");

    let model_files = ruby::emit_lowered_models(&app);
    let lib_files = ruby::emit_library(&app);
    let find_file = |files: &[roundhouse::emit::EmittedFile], suffix: &str| -> String {
        files
            .iter()
            .find(|f| f.path.to_string_lossy().ends_with(suffix))
            .map(|f| f.content.clone())
            .unwrap_or_else(|| {
                let paths: Vec<_> = files.iter().map(|f| f.path.display().to_string()).collect();
                panic!("missing emitted file {suffix}; have: {paths:?}")
            })
    };

    // [1] Library subclass of model with `scope :recent` carries `private_class_method :recent`
    let hide_recent_sub_rb = find_file(&lib_files, "hide_recent_sub.rb");
    assert!(
        hide_recent_sub_rb.lines().any(|l| l.trim() == "private_class_method :recent"),
        "[1] library subclass of scoped model must emit private_class_method :recent:\n{hide_recent_sub_rb}"
    );

    // [2] ScopeAfterModel emits `private_class_method :recent` BEFORE `def self.recent`;
    //     ScopeBeforeModel emits `def self.recent` BEFORE `private_class_method :recent`.
    let scope_after_rb = find_file(&model_files, "app/models/scope_after_model.rb");
    let after_priv = scope_after_rb.find("private_class_method :recent").expect("marker in scope_after_model.rb");
    let after_def = scope_after_rb.find("def self.recent").expect("def self.recent in scope_after_model.rb");
    assert!(
        after_priv < after_def,
        "[2] ScopeAfterModel must emit private_class_method :recent before later scope :recent:\n{scope_after_rb}"
    );
    let scope_before_rb = find_file(&model_files, "app/models/scope_before_model.rb");
    let before_def = scope_before_rb.find("def self.recent").expect("def self.recent in scope_before_model.rb");
    let before_priv = scope_before_rb.find("private_class_method :recent").expect("marker in scope_before_model.rb");
    assert!(
        before_def < before_priv,
        "[2] ScopeBeforeModel must emit scope :recent before private_class_method :recent:\n{scope_before_rb}"
    );

    // [4] CAttrAfterModel seeds @@mode = 2; CAttrBeforeModel seeds @@mode = 1.
    let cattr_after_rb = find_file(&model_files, "app/models/cattr_after_model.rb");
    assert!(cattr_after_rb.contains("@@mode = 2"), "[4] include DAttr then cattr_accessor :mode, default: 2 must seed 2:\n{cattr_after_rb}");
    let cattr_before_rb = find_file(&model_files, "app/models/cattr_before_model.rb");
    assert!(cattr_before_rb.contains("@@mode = 1"), "[4] cattr_accessor :mode, default: 2 then include DAttr must seed 1:\n{cattr_before_rb}");

    // [10] SubBuilderRedef emits private_class_method :build BEFORE HAS_BUILD BEFORE def self.build
    let sub_builder_rb = find_file(&lib_files, "sub_builder_redef.rb");
    let sb_priv = sub_builder_rb.find("private_class_method :build").expect("private_class_method :build in sub_builder_redef.rb");
    let sb_const = sub_builder_rb.find("HAS_BUILD =").expect("HAS_BUILD in sub_builder_redef.rb");
    let sb_def = sub_builder_rb.find("def self.build").expect("def self.build in sub_builder_redef.rb");
    assert!(
        sb_priv < sb_const && sb_const < sb_def,
        "[10] SubBuilderRedef must emit marker before HAS_BUILD before def self.build:\n{sub_builder_rb}"
    );

    // [15] & [16] Emitted alias visibility matches declaration order
    let alias_after_rb = find_file(&model_files, "app/models/alias_after_hide_model.rb");
    assert!(
        alias_after_rb.contains("private :exposed") || alias_after_rb.contains("private def exposed"),
        "[15] AliasAfterHideModel must emit exposed as private:\n{alias_after_rb}"
    );
    let alias_before_rb = find_file(&model_files, "app/models/alias_before_hide_model.rb");
    assert!(
        !alias_before_rb.contains("private :exposed") && !alias_before_rb.contains("private def exposed"),
        "[15] AliasBeforeHideModel must emit exposed as public:\n{alias_before_rb}"
    );
    let redef_after_rb = find_file(&model_files, "app/models/alias_redef_after_hide_model.rb");
    assert!(
        !redef_after_rb.contains("private :token") && !redef_after_rb.contains("private def token"),
        "[16] AliasRedefAfterHideModel must emit token as public:\n{redef_after_rb}"
    );
    let redef_before_rb = find_file(&model_files, "app/models/alias_redef_before_hide_model.rb");
    assert!(
        redef_before_rb.contains("private :token") || redef_before_rb.contains("private def token"),
        "[16] AliasRedefBeforeHideModel must emit token as private:\n{redef_before_rb}"
    );
}

#[test]
fn helper_module_local_private_marker_not_replayed_as_body_statement() {
    let app = ingest_app_from_tree(tree(&[
        ("db/schema.rb", SCHEMA),
        (
            "app/helpers/format_helper.rb",
            r#"module FormatHelper
  def formatted_label(text)
    wrap_label(text)
  end

  def wrap_label(text)
    "[#{text}]"
  end
  private :wrap_label
end
"#,
        ),
        (
            "app/models/concerns/hide_missing.rb",
            r#"module HideMissing
  extend ActiveSupport::Concern

  included do
    private :uncarried_method
  end
end
"#,
        ),
        (
            "app/models/plain_target.rb",
            r#"class PlainTarget
  include HideMissing

  def ok
    "ok"
  end
end
"#,
        ),
    ]))
    .expect("app ingests");

    let files = roundhouse::project::target_files(&app, std::path::Path::new("."), roundhouse::project::BuildTarget::Ruby)
        .expect("ruby target emits");
    let helper_rb = files
        .iter()
        .find(|(p, _)| p.ends_with("format_helper.rb"))
        .map(|(_, c)| c.as_str())
        .expect("emitted format_helper.rb");

    assert!(
        helper_rb.contains("private_class_method :wrap_label"),
        "helper module must keep private_class_method on promoted helper:\n{helper_rb}"
    );
    assert!(
        !helper_rb.lines().any(|l| l.trim() == "private :wrap_label"),
        "local visibility marker must not be replayed as instance `private :wrap_label` on a promoted helper module:\n{helper_rb}"
    );

    let target_rb = files
        .iter()
        .find(|(p, _)| p.ends_with("plain_target.rb"))
        .map(|(_, c)| c.as_str())
        .expect("emitted plain_target.rb");
    assert!(
        !target_rb.contains("uncarried_method"),
        "INHERITED_VISIBILITY marker naming an uncarried method must not be replayed as a body statement:\n{target_rb}"
    );

    let status = std::process::Command::new("ruby")
        .arg("-e")
        .arg(format!(
            "{helper_rb}\nraise unless FormatHelper.formatted_label('hi') == '[hi]'\nbegin\n  FormatHelper.wrap_label('hi')\n  raise 'expected NoMethodError'\nrescue NoMethodError\nend\n"
        ))
        .status()
        .expect("run ruby");
    assert!(status.success(), "emitted FormatHelper must load and enforce private_class_method in Ruby:\n{helper_rb}");
}
