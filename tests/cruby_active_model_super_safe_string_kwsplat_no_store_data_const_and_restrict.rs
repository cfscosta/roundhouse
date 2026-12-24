//! End-to-end CRuby regression test covering:
//! 1. `ActiveModel::Model` `initialize` calling `super(hash_expr)`, `super()`,
//!    `super(kw: val)`, and bare `super` without breaking real subclasses.
//! 2. Zero-arg `ActiveSupport::SafeBuffer.new` / `SafeString.new`.
//! 3. `ActionController::Base#no_store` emitting `Cache-Control: no-store`.
//! 4. Controller instance method & concern `**kwargs` splat preservation.
//! 5. Qualified `Rails.root.join(...)` constants written below a `Data.define`
//!    factory inside a namespace module.
//! 6. Scalar `params.expect(:id)` preserving non-integer String values (dates,
//!    slugs) and raising `ParameterMissing` when absent, while `Model.find`
//!    still accepts stringified IDs.
//! 7. `dependent: :restrict_with_error` (with I18n, `human_attribute_name`,
//!    `before_destroy ..., prepend: true` ordering, and `has_one`/`has_many`)
//!    and `dependent: :restrict_with_exception` (`DeleteRestrictionError`).
//! 8. `ActiveRecord::Base#create_or_update` hook invoked inside `save`'s
//!    transaction so concerns overriding `def create_or_update(...)` can
//!    intercept `ActiveRecord::RecordNotUnique`.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 2026_12_24_000001) do
  create_table "articles", force: :cascade do |t|
    t.string "title"
    t.text "body"
    t.string "status"
    t.datetime "created_at", null: false
    t.datetime "updated_at", null: false
  end

  create_table "comments", force: :cascade do |t|
    t.integer "article_id", null: false
    t.string "commenter"
    t.text "body"
    t.datetime "created_at", null: false
    t.datetime "updated_at", null: false
  end

  create_table "owners", force: :cascade do |t|
    t.string "name", null: false
  end

  create_table "ledgers", force: :cascade do |t|
    t.integer "owner_id", null: false
    t.string "label", null: false
  end

  create_table "profiles", force: :cascade do |t|
    t.integer "owner_id", null: false
    t.string "bio"
  end

  create_table "notes", force: :cascade do |t|
    t.integer "owner_id", null: false
    t.boolean "auto_clear", default: false, null: false
  end

  create_table "vaults", force: :cascade do |t|
    t.string "name", null: false
  end

  create_table "vault_keys", force: :cascade do |t|
    t.integer "vault_id", null: false
  end

  create_table "boxes", force: :cascade do |t|
    t.string "name", null: false
  end

  create_table "folders", force: :cascade do |t|
    t.string "name", null: false
    t.integer "box_id"
  end

  create_table "folder_items", force: :cascade do |t|
    t.integer "folder_id", null: false
  end

  create_table "badges", force: :cascade do |t|
    t.string "code", null: false
    t.index ["code"], name: "index_badges_on_code", unique: true
  end

  add_foreign_key "comments", "articles"
  add_foreign_key "ledgers", "owners"
  add_foreign_key "profiles", "owners"
  add_foreign_key "notes", "owners"
  add_foreign_key "vault_keys", "vaults"
  add_foreign_key "folder_items", "folders"
end
"#;

const LOCALE_PT: &str = r#"pt-BR:
  activerecord:
    attributes:
      owner:
        ledgers: "Livros caixa"
        profile: "Perfil principal"
    errors:
      messages:
        restrict_dependent_destroy:
          has_one: "Não é possível excluir pois existe %{record} dependente"
          has_many: "Não é possível excluir pois existem %{record} dependentes"
"#;

const FORM_MODEL: &str = r#"class EntryForm
  include ActiveModel::Model
  include ActiveModel::Attributes

  attr_accessor :label
  attribute :amount, :integer

  def initialize(seed:, attributes: {})
    defaults = { label: seed }
    super(defaults.merge(attributes.to_h.symbolize_keys))
  end
end
"#;

const FORM_EMPTY_SUPER: &str = r#"class EmptySuperForm
  include ActiveModel::Model

  attr_accessor :name

  def initialize(name = nil)
    super()
    @name = name
  end
end
"#;

const FORM_KWARG_SUPER: &str = r#"class KwargSuperForm
  include ActiveModel::Model

  attr_accessor :code, :tag

  def initialize(code)
    super(code: code, tag: "auto")
  end
end
"#;

const FORM_BASE: &str = r#"class BaseWidgetForm
  include ActiveModel::Model

  attr_accessor :kind, :seen_parent

  def initialize(kind:, **rest)
    @seen_parent = true
    super(kind: kind, **rest)
  end
end
"#;

const FORM_CHILD: &str = r#"class ChildWidgetForm < BaseWidgetForm
  attr_accessor :extra

  def initialize(kind:, extra: nil)
    super(kind: kind)
    @extra = extra
  end
end
"#;

const DATA_NS: &str = r##"module Catalog
  Spec = Data.define(:verb, :name) do
    def payload_verb?
      Spec::PAYLOAD_VERBS.include?(verb)
    end

    def sample_path
      Spec::SAMPLES.join("#{name}.json")
    end
  end

  Spec::PAYLOAD_VERBS = %w[POST PATCH].freeze
  Spec::SAMPLES = Rails.root.join("config/samples")
end
"##;

const CONFLICT_GUARD: &str = r#"module ConflictGuard
  extend ActiveSupport::Concern

  private

  def create_or_update(...)
    super
  rescue ActiveRecord::RecordNotUnique => conflict
    raise conflict if valid?

    raise ActiveRecord::RecordInvalid, self
  end
end
"#;

const OWNER_MODEL: &str = r#"class Owner < ApplicationRecord
  has_many :ledgers, dependent: :restrict_with_error
  has_one :profile, dependent: :restrict_with_error
  has_many :notes, dependent: :restrict_with_error

  before_destroy :drop_auto_clear_notes, prepend: true

  private

  def drop_auto_clear_notes
    notes.where(auto_clear: true).delete_all
  end
end
"#;

const LEDGER_MODEL: &str = "class Ledger < ApplicationRecord\n  belongs_to :owner\nend\n";
const PROFILE_MODEL: &str = "class Profile < ApplicationRecord\n  belongs_to :owner\nend\n";
const NOTE_MODEL: &str = "class Note < ApplicationRecord\n  belongs_to :owner\nend\n";

const VAULT_MODEL: &str = r#"class Vault < ApplicationRecord
  has_many :vault_keys, dependent: :restrict_with_exception
end
"#;
const VAULT_KEY_MODEL: &str = "class VaultKey < ApplicationRecord\n  belongs_to :vault\nend\n";

const BOX_MODEL: &str = r#"class Box < ApplicationRecord
  has_many :folders, dependent: :destroy
end
"#;

const FOLDER_MODEL: &str = r#"class Folder < ApplicationRecord
  belongs_to :box, optional: true
  before_destroy :clear_folder_items
  has_many :folder_items, dependent: :restrict_with_error

  def self.human_attribute_name(attr, options = {})
    return "Custom Entries" if attr.to_s == "folder_items"
    super
  end

  private

  def clear_folder_items
    FolderItem.where(folder_id: id).delete_all if name == "auto"
  end
end
"#;
const FOLDER_ITEM_MODEL: &str = "class FolderItem < ApplicationRecord\n  belongs_to :folder\nend\n";

const BADGE_MODEL: &str = r#"class Badge < ApplicationRecord
  include ConflictGuard

  validates :code, presence: true, uniqueness: true

  def save_unvalidated
    save(validate: false)
  end

  def save_unvalidated!
    save!(validate: false)
  end
end
"#;

const REFUSING_BADGE_MODEL: &str = r#"class RefusingBadge < ApplicationRecord
  self.table_name = "badges"

  def save_unvalidated!
    save!(validate: false)
  end

  private

  def create_or_update(...)
    false
  end
end
"#;

const REDIRECT_CONCERN: &str = r##"module RedirectTools
  extend ActiveSupport::Concern

  private

  def append_query(url, **extra)
    pairs = extra.compact.map { |k, v| "#{k}=#{v}" }.join("&")
    pairs.empty? ? url : "#{url}?#{pairs}"
  end

  def redirect_with_flash(target, **flash_opts)
    redirect_to target, status: :see_other, **flash_opts
  end
end
"##;

const PARITY_CONTROLLER: &str = r#"class ParityController < ApplicationController
  include RedirectTools

  def self.echo(value)
    value.to_s
  end

  def self.run_echo
    self.echo(7)
  end

  def cached_secret
    no_store
    render plain: "secret"
  end

  def reset_cache
    response.cache_control[:no_cache] = true
    no_store
    expires_in 60
    render plain: "fresh"
  end

  def bounce
    flag = params[:err]
    query = { step: "done", flag: flag }
    if params[:mode] == "query"
      redirect_to append_query("/articles", **query), status: :see_other
    else
      redirect_with_flash("/articles", **(flag ? { alert: flag } : { notice: "ok" }))
    end
  end

  def calendar_day
    day = Date.iso8601(params.expect(:id))
    render plain: day.strftime("%Y/%m/%d")
  end

  def article_lookup
    article = Article.find(params.expect(:id))
    render plain: article.title
  end

  private

  def echo(**options)
    options.keys.join(",")
  end
end
"#;

const ROUTES: &str = r#"Rails.application.routes.draw do
  root "articles#index"
  resources :articles do
    resources :comments, only: %i[create destroy]
  end
  get "/parity/secret", to: "parity#cached_secret"
  get "/parity/reset_cache", to: "parity#reset_cache"
  get "/parity/bounce", to: "parity#bounce"
  get "/parity/days/:id", to: "parity#calendar_day"
  get "/parity/days_missing", to: "parity#calendar_day"
  get "/parity/articles/:id", to: "parity#article_lookup"
end
"#;

const SCRIPT: &str = r##"
require_relative "app/controllers/parity_controller"

def check(label, got, want)
  raise "#{label}: got #{got.inspect}, want #{want.inspect}" unless got == want
end

# 1. ActiveModel::Model super(hash_expr), super(), super(kw: val), and subclass super
f = EntryForm.new(seed: "initial", attributes: { "amount" => "42" })
check("super(hash) label", f.label, "initial")
check("super(hash) amount", f.amount, 42)
f2 = EntryForm.new(seed: "base", attributes: { label: "override", amount: 9 })
check("super(hash) override", [f2.label, f2.amount], ["override", 9])
raised_unknown = false
begin
  EntryForm.new(seed: "x", attributes: { bogus: 1 })
rescue ActiveModel::UnknownAttributeError => e
  raised_unknown = e.attribute == "bogus"
end
check("super(hash) unknown attribute", raised_unknown, true)

eform = EmptySuperForm.new("hello")
check("super()", eform.name, "hello")

kform = KwargSuperForm.new("K1")
check("super(kw: val)", [kform.code, kform.tag], ["K1", "auto"])

child = ChildWidgetForm.new(kind: "widget", extra: "plus")
check("subclass super preserved", [child.seen_parent, child.kind, child.extra], [true, "widget", "plus"])

# 2. SafeBuffer / SafeString zero-arg constructor
buf = ActiveSupport::SafeBuffer.new
check("SafeBuffer.new empty", buf, "")
check("SafeBuffer.new html_safe?", buf.html_safe?, true)
buf << "<b>"
check("SafeBuffer.new escapes", buf, "&lt;b&gt;")
ss = SafeString.new
check("SafeString.new empty", [ss, ss.html_safe?], ["", true])

# 3. ActionController::Base#no_store
def run_action(action, params = {})
  c = ParityController.new
  c.instance_variable_set(:@params, params)
  c.process_action(action)
  c
end

c = run_action(:cached_secret)
c.commit_cache_control!
check("no_store header", c.headers["Cache-Control"], "no-store")
check("no_store body", c.body, "secret")

c_reset = run_action(:reset_cache)
c_reset.commit_cache_control!
check("no_store clears prior no_cache", c_reset.headers["Cache-Control"], "max-age=60, private")
check("controller class self.echo unaffected by instance kwrest", ParityController.run_echo, "7")

# 4. Controller concern **kwargs splat preservation (both var and ternary expr)
c_q = run_action(:bounce, { "mode" => "query", "err" => "bad" })
check("concern kwrest var splat", c_q.location, "/articles?step=done&flag=bad")

c_f1 = run_action(:bounce)
check("concern kwrest ternary notice", [c_f1.status, c_f1.location, c_f1.flash[:notice]], [303, "/articles", "ok"])

c_f2 = run_action(:bounce, { "err" => "blocked" })
check("concern kwrest ternary alert", [c_f2.status, c_f2.location, c_f2.flash[:alert]], [303, "/articles", "blocked"])

# 5. Qualified Rails.root.join(...) constant below Data.define
spec = Catalog::Spec.new(verb: "POST", name: "ping")
check("Data factory literal const", spec.payload_verb?, true)
check("Data factory Rails.root.join const", spec.sample_path.to_s.end_with?("/config/samples/ping.json"), true)
check("Data factory const not on owner", Catalog.const_defined?(:SAMPLES, false), false)

# 6. Scalar params.expect(:id) preserves ISO date string, still works with find, raises when absent
c_day = run_action(:calendar_day, { "id" => "2026-12-24" })
check("params.expect(:id) ISO date", [c_day.status, c_day.body], [200, "2026/12/24"])

raised_missing = false
begin
  run_action(:calendar_day, {})
rescue ActionController::ParameterMissing => e
  raised_missing = e.param.to_s == "id"
end
check("params.expect(:id) missing raises ParameterMissing", raised_missing, true)

art = Article.create!(title: "StringIdFind", body: "Body text here", status: "public")
c_art = run_action(:article_lookup, { "id" => art.id.to_s })
check("Model.find(params.expect(:id))", [c_art.status, c_art.body], [200, "StringIdFind"])

# 7. dependent: :restrict_with_error (I18n + prepend: true) & :restrict_with_exception
require_relative "runtime/i18n_locale"
prev_locale = I18n.locale
begin
  I18n.locale = :"pt-BR"
  owner = Owner.create!(name: "Alice")
  ledger = Ledger.create!(owner: owner, label: "Q1")
  check("restrict_with_error blocks destroy", owner.destroy, false)
  check("restrict_with_error pt-BR msg", owner.errors[:base], ["Não é possível excluir pois existem livros caixa dependentes"])
  check("restrict_with_error kept row", Owner.exists?(owner.id), true)

  ledger.destroy!
  profile = Profile.create!(owner: owner, bio: "Lead")
  owner_reloaded = Owner.find(owner.id)
  check("restrict_with_error has_one blocks", owner_reloaded.destroy, false)
  check("restrict_with_error has_one msg", owner_reloaded.errors[:base], ["Não é possível excluir pois existe perfil principal dependente"])

  profile.destroy!
  Note.create!(owner: owner, auto_clear: true)
  owner_clean = Owner.find(owner.id)
  check("before_destroy prepend: true clears before restrict", !!owner_clean.destroy, true)
  check("owner destroyed after prepend cleanup", Owner.exists?(owner.id), false)

  # Non-prepend before_destroy declared BEFORE has_many ..., dependent: :restrict_with_error
  auto_folder = Folder.create!(name: "auto")
  FolderItem.create!(folder: auto_folder)
  check("before_destroy declared ahead of restrict clears first", !!auto_folder.destroy, true)
  check("auto_folder destroyed", Folder.exists?(auto_folder.id), false)

  # Custom self.human_attribute_name override takes precedence
  locked_folder = Folder.create!(name: "locked")
  FolderItem.create!(folder: locked_folder)
  check("custom human_attribute_name restrict blocks", locked_folder.destroy, false)
  check("custom human_attribute_name label used", locked_folder.errors[:base], ["Não é possível excluir pois existem custom entries dependentes"])

  # Cascading dependent: :destroy aborts parent destroy when a child is restricted
  box = Box.create!(name: "archive")
  clearable = Folder.create!(name: "auto", box: box)
  FolderItem.create!(folder: clearable)
  restricted_child = Folder.create!(name: "locked-in-box", box: box)
  FolderItem.create!(folder: restricted_child)
  check("cascading dependent: :destroy aborts parent on restricted child", box.destroy, false)
  check("parent box rolled back and kept", Box.exists?(box.id), true)
  check("earlier sibling folder rolled back too", Folder.exists?(clearable.id), true)
ensure
  I18n.locale = prev_locale
end

vault = Vault.create!(name: "Main")
key = VaultKey.create!(vault: vault)
raised_restrict = false
begin
  vault.destroy
rescue ActiveRecord::DeleteRestrictionError => e
  raised_restrict = e.message.include?("vault_keys")
end
check("restrict_with_exception raises DeleteRestrictionError", raised_restrict, true)
check("restrict_with_exception kept vault", Vault.exists?(vault.id), true)
key.destroy!
check("vault destroys once empty", !!vault.destroy, true)

# 8. create_or_update hook in save transaction (ConflictGuard rescuing RecordNotUnique)
race_badge = Badge.new(code: "GOLD")
race_badge.define_singleton_method(:_adapter_insert) do
  Badge.create!(code: "GOLD")
  super()
end
check("create_or_update race save returns false", race_badge.save, false)
check("create_or_update race populates errors", race_badge.errors[:code].any?, true)

race_badge2 = Badge.new(code: "SILVER")
race_badge2.define_singleton_method(:_adapter_insert) do
  Badge.create!(code: "SILVER")
  super()
end
raised_invalid = false
begin
  race_badge2.save!
rescue ActiveRecord::RecordInvalid => e
  raised_invalid = e.record == race_badge2 && race_badge2.errors[:code].any?
end
check("create_or_update race save! raises RecordInvalid", raised_invalid, true)

race_badge3 = Badge.new(code: "BRONZE")
race_badge3.define_singleton_method(:_adapter_insert) do
  Badge.create!(code: "BRONZE")
  super()
end
check("save(validate: false) routes through create_or_update and returns false on RecordInvalid", race_badge3.save_unvalidated, false)
check("save(validate: false) records uniqueness error on RecordInvalid", race_badge3.errors[:code].any?, true)

existing_badge = Badge.create!(code: "COPPER")
race_update = Badge.create!(code: "IRON")
check("update_attribute routes through create_or_update and returns false on RecordInvalid", race_update.update_attribute(:code, existing_badge.code), false)
check("update_attribute records uniqueness error on RecordInvalid", race_update.errors[:code].any?, true)

# save!(validate: false) raises RecordNotSaved when create_or_update returns false
refusing = RefusingBadge.new(code: "PLATINUM")
raised_bang_noval = false
begin
  refusing.save_unvalidated!
rescue ActiveRecord::RecordNotSaved => e
  raised_bang_noval = e.record == refusing
end
check("save!(validate: false) raises RecordNotSaved when create_or_update returns false", raised_bang_noval, true)

# save!(validate: false) raises RecordNotSaved when a callback raises ActiveRecord::Rollback
rolling_back = Badge.new(code: "COBALT")
rolling_back.define_singleton_method(:after_save) do
  raise ActiveRecord::Rollback
end
raised_bang_rollback = false
begin
  rolling_back.save_unvalidated!
rescue ActiveRecord::RecordNotSaved => e
  raised_bang_rollback = e.record == rolling_back
end
check("save!(validate: false) raises RecordNotSaved on ActiveRecord::Rollback", raised_bang_rollback, true)
check("rolled-back badge is not persisted in DB", Badge.find_by(code: "COBALT"), nil)

puts "ALL_8_BUCKETS_PASSED"
"##;

#[test]
fn cruby_active_model_super_safe_string_kwsplat_no_store_data_const_and_restrict() {
    let run = emit_and_run::real_blog()
        .write("db/schema.rb", SCHEMA)
        .write("config/locales/pt-BR.yml", LOCALE_PT)
        .write("config/routes.rb", ROUTES)
        .write("app/models/entry_form.rb", FORM_MODEL)
        .write("app/models/empty_super_form.rb", FORM_EMPTY_SUPER)
        .write("app/models/kwarg_super_form.rb", FORM_KWARG_SUPER)
        .write("app/models/base_widget_form.rb", FORM_BASE)
        .write("app/models/child_widget_form.rb", FORM_CHILD)
        .write("app/models/catalog/spec.rb", DATA_NS)
        .write("app/models/concerns/conflict_guard.rb", CONFLICT_GUARD)
        .write("app/models/owner.rb", OWNER_MODEL)
        .write("app/models/ledger.rb", LEDGER_MODEL)
        .write("app/models/profile.rb", PROFILE_MODEL)
        .write("app/models/note.rb", NOTE_MODEL)
        .write("app/models/vault.rb", VAULT_MODEL)
        .write("app/models/vault_key.rb", VAULT_KEY_MODEL)
        .write("app/models/box.rb", BOX_MODEL)
        .write("app/models/folder.rb", FOLDER_MODEL)
        .write("app/models/folder_item.rb", FOLDER_ITEM_MODEL)
        .write("app/models/badge.rb", BADGE_MODEL)
        .write("app/models/refusing_badge.rb", REFUSING_BADGE_MODEL)
        .write("app/controllers/concerns/redirect_tools.rb", REDIRECT_CONCERN)
        .write("app/controllers/parity_controller.rb", PARITY_CONTROLLER)
        .run_ruby(SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("ALL_8_BUCKETS_PASSED"),
        "stdout: {}\nstderr: {}",
        run.stdout,
        run.stderr
    );
}

#[test]
fn strict_target_reports_dependent_restrict_with_error_without_emitting_throw() {
    let (emitted, errors) = emit_and_run::real_blog()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/owner.rb", "class Owner < ApplicationRecord\n  has_many :ledgers, dependent: :restrict_with_error\nend\n")
        .write("app/models/ledger.rb", LEDGER_MODEL)
        .emit(roundhouse::project::BuildTarget::Typescript);
    assert!(
        errors.iter().any(|e| e.contains("dependent: :restrict_with_error")),
        "expected unsupported diagnostic for dependent: :restrict_with_error on TypeScript, got: {errors:#?}"
    );
    let owner_ts = std::fs::read_to_string(emitted.join("app/models/owner.ts"))
        .expect("app/models/owner.ts should be emitted");
    assert!(!owner_ts.contains("this.throw("), "must not emit invalid this.throw in TS:\n{owner_ts}");
}
