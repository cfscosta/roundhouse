//! Regressions for:
//! 1. Single-database `ActiveRecord::Base.while_preventing_writes` and
//!    `current_preventing_writes` (admitted on CRuby/Spinel, refused on
//!    strict targets / JRuby / check).
//! 2. `ActiveModel::Errors` `#partition`, `#errors`, `#copy!`, and `#merge!`
//!    (both record-owned lowering for all targets and standalone
//!    `ActiveModel::Errors` CRuby runtime support with honest non-ruby refusals).
//! 3. Rails `fields(scope = nil, model: nil, &block)` view helper (template
//!    position, expression/capture position, and partial forwarding).

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::project::BuildTarget;

fn build_app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write(
            "config/routes.rb",
            r#"Rails.application.routes.draw do
  get "/items/:id/edit", to: "items#edit", as: :edit_item
end
"#,
        )
        .write(
            "db/schema.rb",
            r#"ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "items", force: :cascade do |t|
    t.string "code", null: false
    t.string "note"
    t.timestamps
  end
end
"#,
        )
        .write(
            "app/models/application_record.rb",
            r#"class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class
end
"#,
        )
        .write(
            "app/models/item.rb",
            r#"class Item < ApplicationRecord
  validates :code, presence: true

  def self.guarded_read_count
    ActiveRecord::Base.while_preventing_writes do
      raise "expected preventing writes inside block" unless ActiveRecord::Base.current_preventing_writes
      count
    end
  end

  def self.guarded_write_attempt
    ActiveRecord::Base.while_preventing_writes do
      create!(code: "blocked")
    end
  end

  def self.nested_allow_write
    ActiveRecord::Base.while_preventing_writes do
      raise "outer must prevent writes" unless Item.current_preventing_writes
      ActiveRecord::Base.while_preventing_writes(false) do
        raise "inner false must allow writes" if ActiveRecord::Base.current_preventing_writes
        create!(code: "allowed").code
      end
    end
  end

  def split_errors
    errors.partition { |err| err.attribute.to_s.start_with?("code") }
  end

  def split_error_attrs
    code_errs, other_errs = split_errors
    [code_errs.map { |err| err.attribute }, other_errs.map { |err| err.attribute }]
  end

  def raw_error_entries
    errors.errors
  end
end
"#,
        )
        .write(
            "app/models/error_helpers.rb",
            r#"class ErrorHelpers
  def self.extract_entries(errs)
    if errs.is_a?(ActiveModel::Errors)
      errs.errors
    else
      []
    end
  end

  def self.split_standalone(errs)
    if errs.is_a?(ActiveModel::Errors)
      errs.partition { |err| err.attribute == :code }
    else
      [[], []]
    end
  end

  def self.split_standalone_match(errs)
    if errs.is_a?(ActiveModel::Errors)
      errs.partition { |err| err.match?(:code) }
    else
      [[], []]
    end
  end

  def self.copy_from(target, source_errs)
    if source_errs.is_a?(ActiveModel::Errors)
      target.errors.copy!(source_errs)
    end
  end

  def self.merge_from(target, source_errs)
    if source_errs.is_a?(ActiveModel::Errors)
      target.errors.merge!(source_errs)
    end
  end
end

class ErrorProxy
  def initialize(item)
    @item = item
  end

  def errors
    @item.errors
  end

  def self.read_forwarded_errors(item)
    proxy = new(item)
    proxy.errors.errors
  end
end
"#,
        )
        .write(
            "app/controllers/application_controller.rb",
            r#"class ApplicationController < ActionController::Base
end
"#,
        )
        .write(
            "app/controllers/items_controller.rb",
            r#"class ItemsController < ApplicationController
  def edit
    @item = Item.find(params[:id])
  end
end
"#,
        )
        .write(
            "app/views/items/_profile_fields.html.erb",
            r#"<%= f.text_field :code %>
<%= f.text_field :note %>
"#,
        )
        .write(
            "app/views/items/edit.html.erb",
            r#"<% sections = fields :profile, model: @item do |f| %>
  <%= render "profile_fields", f: f %>
<% end %>
<div class="captured"><%= sections %></div>
<div class="model-only"><%= fields model: @item do |f| %><%= f.text_field :code %><% end %></div>
<div class="nil-scope"><%= fields nil, model: @item do |f| %><%= f.text_field :code %><% end %></div>
<div class="scope-only"><%= fields :filter do |f| %><%= f.text_field :q %><% end %></div>
<div class="str-block"><%= fields(:inline_str) { |f| "hello <tag>" } %></div>
<% rh_dropped = 99 %>
<div class="int-block"><%= fields(:inline_int) { |f| 1 + 1 } %></div>
<div class="kept-local"><%= rh_dropped %></div>
<div class="fallback-block"><%= fields :profile do |f| %><% if params[:show].present? %>shown<% end %><% "fallback" %><% end %></div>
"#,
        )
}

#[test]
fn cruby_while_preventing_writes_errors_and_fields_work_end_to_end() {
    let run = build_app().run_ruby(
        r#"
# 1. Single-DB while_preventing_writes & current_preventing_writes
raise "must start false" if ActiveRecord::Base.current_preventing_writes
item = Item.create!(code: "A1", note: "hello")
raise "guarded_read_count failed" unless Item.guarded_read_count == 1
raise "must reset to false after block" if ActiveRecord::Base.current_preventing_writes

raised = false
begin
  Item.guarded_write_attempt
rescue ActiveRecord::ReadOnlyError
  raised = true
end
raise "expected ReadOnlyError on write inside while_preventing_writes" unless raised
raise "must stay false after exception" if ActiveRecord::Base.current_preventing_writes
raise "nested_allow_write failed" unless Item.nested_allow_write == "allowed"
raise "expected 2 rows" unless Item.count == 2

# 2. ActiveModel::Errors: partition, errors, copy!, merge! (record-owned + standalone)
src = Item.new(code: "")
src.valid?
src.errors.add(:note, String.new("too short"))

code_attrs, other_attrs = src.split_error_attrs
raise "split_error_attrs code_attrs: #{code_attrs.inspect}" unless code_attrs == [:code]
raise "split_error_attrs other_attrs: #{other_attrs.inspect}" unless other_attrs == [:note]

own_entries = src.raw_error_entries
raise "raw_error_entries size: #{own_entries.size}" unless own_entries.size == 2

standalone_entries = ErrorHelpers.extract_entries(src.errors)
raise "standalone errors attrs: #{standalone_entries.map(&:attribute).inspect}" unless standalone_entries.map(&:attribute) == [:code, :note]
raise "standalone errors types: #{standalone_entries.map(&:type).inspect}" unless standalone_entries.map(&:type) == [:blank, "too short"]

sa_code, sa_other = ErrorHelpers.split_standalone(src.errors)
raise "split_standalone failed" unless sa_code.map(&:attribute) == [:code] && sa_other.map(&:attribute) == [:note]

match_code, match_other = ErrorHelpers.split_standalone_match(src.errors)
raise "split_standalone_match failed: #{match_code.map(&:attribute).inspect}" unless match_code.map(&:attribute) == [:code] && match_other.map(&:attribute) == [:note]

# Forwarding proxy class without `error_details` keeps `proxy.errors.errors` working on CRuby.
proxy_entries = ErrorProxy.read_forwarded_errors(src)
raise "proxy.errors.errors failed: #{proxy_entries.map(&:attribute).inspect}" unless proxy_entries.map(&:attribute) == [:code, :note]

# Raw `<<` appends (without ErrorDetail) are preserved by copy!, merge!, record-owned errors, and partition.
raw_src = Item.new(code: "ok")
raw_src.errors.add(:code, "bad")
raw_src.errors << "manual failure"
raw_own_entries = raw_src.raw_error_entries
raise "record-owned errors.errors dropped raw << message: #{raw_own_entries.map(&:message).inspect}" unless raw_own_entries.map(&:message) == ["bad", "manual failure"]
raw_code, raw_other = raw_src.split_error_attrs
raise "record-owned errors.partition dropped raw << message: #{raw_code.inspect} / #{raw_other.inspect}" unless raw_code == [:code] && raw_other == [:base]
raw_dst = Item.new(code: "ok")
ErrorHelpers.copy_from(raw_dst, raw_src.errors)
raise "copy! dropped raw << message: #{raw_dst.errors.full_messages.inspect}" unless raw_dst.errors.full_messages.include?("manual failure") && raw_dst.errors[:code] == ["bad"]

dst = Item.new(code: "ok")
dst.errors.add(:base, "old error")
copied = ErrorHelpers.copy_from(dst, src.errors)
raise "copy! return length" unless copied.size == 2
raise "copy! did not clear old error: #{dst.errors.full_messages.inspect}" if dst.errors.full_messages.include?("old error")
raise "copy! attrs: #{dst.errors.attribute_names.inspect}" unless dst.errors.attribute_names == [:code, :note]
# Mutating source message must not mutate copied target message.
src.errors.objects.last.message << "!"
raise "copy! must dup messages: #{dst.errors[:note].inspect}" unless dst.errors[:note] == ["too short"]

# Self-copy must preserve existing errors.
dst.errors.copy!(dst.errors)
raise "self copy! wiped errors" unless dst.errors.size == 2

merged_target = Item.new(code: "ok")
merged_target.errors.add(:base, "kept")
ErrorHelpers.merge_from(merged_target, dst.errors)
raise "merge! attrs: #{merged_target.errors.attribute_names.inspect}" unless merged_target.errors.attribute_names == [:base, :code, :note]

# 3. Rails `fields` helper in view (captured + partial + model-only + scope-only)
res = Main.dispatch_core({ "REQUEST_METHOD" => "GET", "PATH_INFO" => "/items/#{item.id}/edit" }, "")
status, body, _content_type = res
html = body.respond_to?(:join) ? body.join : body.to_s
raise "expected 200, got #{status}: #{html}" unless status == 200
raise "missing profile[code] in captured fields: #{html}" unless html.include?('name="profile[code]"') && html.include?('value="A1"')
raise "missing profile[note] from partial: #{html}" unless html.include?('name="profile[note]"') && html.include?('value="hello"')
raise "missing model-only item[code]: #{html}" unless html.include?('name="item[code]"')
raise "missing nil-scope item[code]: #{html}" unless html.include?('<div class="nil-scope">') && html.split('<div class="nil-scope">', 2).last.include?('name="item[code]"')
raise "missing scope-only filter[q]: #{html}" unless html.include?('name="filter[q]"')
raise "missing escaped string-returning fields block: #{html}" unless html.include?('<div class="str-block">hello &lt;tag&gt;</div>')
raise "non-string fields block should render empty: #{html}" unless html.include?('<div class="int-block"></div>')
raise "non-string fields block must not clobber local named rh_dropped: #{html}" unless html.include?('<div class="kept-local">99</div>')
raise "empty template capture in fields must keep fallback return: #{html}" unless html.include?('<div class="fallback-block">fallback</div>')

res_show = Main.dispatch_core({ "REQUEST_METHOD" => "GET", "PATH_INFO" => "/items/#{item.id}/edit", "QUERY_STRING" => "show=1" }, "")
status_show, body_show, _ = res_show
html_show = body_show.respond_to?(:join) ? body_show.join : body_show.to_s
raise "expected 200 for show=1, got #{status_show}" unless status_show == 200
raise "non-empty template capture in fields must not append fallback: #{html_show}" unless html_show.include?('<div class="fallback-block">shown</div>')

puts "wave11b_ok"
"#,
    );
    run.assert_passes();
    assert!(run.stdout.contains("wave11b_ok"), "{}", run.stdout);
}

#[test]
fn single_db_prevent_writes_and_standalone_errors_refuse_honestly_off_supported_targets() {
    let mut tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    tree.insert(
        PathBuf::from("db/schema.rb"),
        b"ActiveRecord::Schema.define do\n  create_table \"items\" do |t|\n    t.string \"code\"\n  end\nend\n".to_vec(),
    );
    tree.insert(
        PathBuf::from("app/models/application_record.rb"),
        b"class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n".to_vec(),
    );
    tree.insert(
        PathBuf::from("app/models/item.rb"),
        b"class Item < ApplicationRecord\n  def self.check_guard\n    ActiveRecord::Base.while_preventing_writes do\n      ActiveRecord::Base.current_preventing_writes\n    end\n  end\nend\n".to_vec(),
    );
    tree.insert(
        PathBuf::from("app/views/items/status.html.erb"),
        b"<%= Item.current_preventing_writes %>\n".to_vec(),
    );
    let base_app = roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest");

    // Check mode (no target): both while_preventing_writes and current_preventing_writes stay refused (including in ERB views).
    let mut check_app = base_app.clone();
    let mut check_diags = roundhouse::session::analyze_and_lower(&mut check_app);
    check_diags.extend(roundhouse::analyze::diagnose(&check_app));
    let check_msgs: Vec<String> = check_diags.iter().map(ToString::to_string).collect();
    assert!(check_msgs.iter().any(|m| m.contains("while_preventing_writes")), "{check_msgs:#?}");
    assert!(
        check_msgs.iter().filter(|m| m.contains("current_preventing_writes")).count() >= 2,
        "expected current_preventing_writes refusal in both model and ERB view: {check_msgs:#?}"
    );

    // JRuby and Go keep the refusals; Spinel and Ruby drop them.
    for target in [BuildTarget::Jruby, BuildTarget::Go] {
        let mut app = base_app.clone();
        let mut diags = roundhouse::session::analyze_and_lower_for(&mut app, target);
        diags.extend(roundhouse::analyze::diagnose(&app));
        roundhouse::session::drop_answered_by_target(&app, target, &mut diags);
        let msgs: Vec<String> = diags
            .iter()
            .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
            .map(ToString::to_string)
            .collect();
        assert!(msgs.iter().any(|m| m.contains("while_preventing_writes")), "{target:?}: {msgs:#?}");
        assert!(msgs.iter().any(|m| m.contains("current_preventing_writes")), "{target:?}: {msgs:#?}");
    }
    for target in [BuildTarget::Spinel, BuildTarget::Ruby] {
        let mut app = base_app.clone();
        let mut diags = roundhouse::session::analyze_and_lower_for(&mut app, target);
        diags.extend(roundhouse::analyze::diagnose(&app));
        roundhouse::session::drop_answered_by_target(&app, target, &mut diags);
        let errors: Vec<String> = diags
            .iter()
            .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
            .map(ToString::to_string)
            .collect();
        assert!(errors.is_empty(), "{target:?} should admit single-DB while_preventing_writes: {errors:#?}");
    }

    // Standalone ActiveModel::Errors operations stay refused on Spinel and admitted on Ruby.
    let mut err_tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    err_tree.insert(
        PathBuf::from("db/schema.rb"),
        b"ActiveRecord::Schema.define do\n  create_table \"items\" do |t|\n    t.string \"code\"\n  end\nend\n".to_vec(),
    );
    err_tree.insert(
        PathBuf::from("app/models/application_record.rb"),
        b"class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n".to_vec(),
    );
    err_tree.insert(
        PathBuf::from("app/models/item.rb"),
        b"class Item < ApplicationRecord\n  def self.exercise(flag)\n    item = new\n    item.transfer(flag ? new.errors : [])\n  end\n\n  def transfer(errs)\n    if errs.is_a?(ActiveModel::Errors)\n      errs.errors\n      errs.partition { |e| e.attribute == :code }\n      errors.copy!(errs)\n      errors.merge!(errs)\n    end\n  end\nend\n".to_vec(),
    );
    let err_app = roundhouse::ingest::ingest_app_from_tree(err_tree).expect("ingest");
    {
        let mut app = err_app.clone();
        let mut diags = roundhouse::session::analyze_and_lower_for(&mut app, BuildTarget::Spinel);
        diags.extend(roundhouse::analyze::diagnose(&app));
        roundhouse::session::drop_answered_by_target(&app, BuildTarget::Spinel, &mut diags);
        let msgs: Vec<String> = diags
            .iter()
            .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
            .map(ToString::to_string)
            .collect();
        for needle in ["ActiveModel::Errors#errors", "ActiveModel::Errors#partition", "errors.copy!", "errors.merge!"] {
            assert!(msgs.iter().any(|m| m.contains(needle)), "Spinel should refuse {needle}: {msgs:#?}");
        }
    }
    {
        let mut app = err_app.clone();
        let mut diags = roundhouse::session::analyze_and_lower_for(&mut app, BuildTarget::Ruby);
        diags.extend(roundhouse::analyze::diagnose(&app));
        roundhouse::session::drop_answered_by_target(&app, BuildTarget::Ruby, &mut diags);
        let errors: Vec<String> = diags
            .iter()
            .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
            .map(ToString::to_string)
            .collect();
        assert!(errors.is_empty(), "Ruby should admit standalone errors ops: {errors:#?}");
    }

    // Unsupported option on `fields` (e.g. `index:`) is refused honestly.
    let (_emitted, errors) = build_app()
        .write(
            "app/views/items/edit.html.erb",
            "<%= fields :profile, model: @item, index: 1 do |f| %><%= f.text_field :code %><% end %>\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("`fields` outside a form")),
        "expected unsupported option refusal for fields: {errors:#?}"
    );

    // `fields(model: ...)` without an explicit scope when model may be nil is refused honestly.
    let (_emitted, nil_errors) = build_app()
        .write(
            "app/controllers/items_controller.rb",
            "class ItemsController < ApplicationController\n  def edit\n    @item = Item.find_by(id: params[:id])\n  end\nend\n",
        )
        .write(
            "app/views/items/edit.html.erb",
            "<%= fields model: @item do |f| %><%= f.text_field :code %><% end %>\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        nil_errors.iter().any(|e| e.contains("without a scope may be nil")),
        "expected nilable model without scope refusal for fields: {nil_errors:#?}"
    );

    // Blockless `ActiveModel::Errors#partition` is refused honestly across targets (including Ruby).
    let mut part_tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    part_tree.insert(
        PathBuf::from("db/schema.rb"),
        b"ActiveRecord::Schema.define do\n  create_table \"items\" do |t|\n    t.string \"code\"\n  end\nend\n".to_vec(),
    );
    part_tree.insert(
        PathBuf::from("app/models/application_record.rb"),
        b"class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n".to_vec(),
    );
    part_tree.insert(
        PathBuf::from("app/models/item.rb"),
        b"class Item < ApplicationRecord\n  def blockless_partition\n    errors.partition\n  end\nend\n".to_vec(),
    );
    let mut part_app = roundhouse::ingest::ingest_app_from_tree(part_tree).expect("ingest");
    let mut part_diags = roundhouse::session::analyze_and_lower_for(&mut part_app, BuildTarget::Ruby);
    part_diags.extend(roundhouse::analyze::diagnose(&part_app));
    roundhouse::session::drop_answered_by_target(&part_app, BuildTarget::Ruby, &mut part_diags);
    let part_msgs: Vec<String> = part_diags.iter().map(ToString::to_string).collect();
    assert!(
        part_msgs.iter().any(|m| m.contains("without a block is not supported")),
        "expected blockless partition refusal: {part_msgs:#?}"
    );

    // Non-AR models, AR models overriding `self.current_preventing_writes`, and instance validation conditions
    // calling an instance `current_preventing_writes` must not be flagged as unsupported AR `current_preventing_writes`.
    let mut safe_cpw_tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    safe_cpw_tree.insert(
        PathBuf::from("db/schema.rb"),
        b"ActiveRecord::Schema.define do\n  create_table \"items\" do |t|\n    t.string \"code\"\n  end\n  create_table \"notes\" do |t|\n    t.string \"body\"\n  end\nend\n".to_vec(),
    );
    safe_cpw_tree.insert(
        PathBuf::from("app/models/application_record.rb"),
        b"class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n".to_vec(),
    );
    safe_cpw_tree.insert(
        PathBuf::from("app/models/plain_form.rb"),
        b"class PlainForm\n  include ActiveModel::Model\n  def self.current_preventing_writes\n    false\n  end\n  def self.probe\n    current_preventing_writes\n  end\nend\n".to_vec(),
    );
    safe_cpw_tree.insert(
        PathBuf::from("app/models/item.rb"),
        b"class Item < ApplicationRecord\n  def self.current_preventing_writes\n    false\n  end\n  def self.probe\n    [current_preventing_writes, PlainForm.current_preventing_writes]\n  end\nend\n".to_vec(),
    );
    safe_cpw_tree.insert(
        PathBuf::from("app/models/note.rb"),
        b"class Note < ApplicationRecord\n  validates :body, presence: true, if: -> { current_preventing_writes }\n  def current_preventing_writes\n    true\n  end\nend\n".to_vec(),
    );
    let mut safe_cpw_app = roundhouse::ingest::ingest_app_from_tree(safe_cpw_tree).expect("ingest");
    let mut safe_cpw_diags = roundhouse::session::analyze_and_lower(&mut safe_cpw_app);
    safe_cpw_diags.extend(roundhouse::analyze::diagnose(&safe_cpw_app));
    let safe_cpw_msgs: Vec<String> = safe_cpw_diags
        .iter()
        .filter(|d| d.to_string().contains("current_preventing_writes"))
        .map(ToString::to_string)
        .collect();
    assert!(
        safe_cpw_msgs.is_empty(),
        "overridden/non-AR/instance current_preventing_writes should not be refused: {safe_cpw_msgs:#?}"
    );

    // Application-defined `fields` helper yielding a string passed to a partial and calling string methods
    // must keep the helper's yield type, emit cleanly for `--target ruby`, and not be treated as a Rails FormBuilder.
    let mut helper_fields_tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    helper_fields_tree.insert(
        PathBuf::from("db/schema.rb"),
        b"ActiveRecord::Schema.define do\n  create_table \"items\" do |t|\n    t.string \"code\"\n  end\nend\n".to_vec(),
    );
    helper_fields_tree.insert(
        PathBuf::from("app/helpers/boxes_helper.rb"),
        b"module BoxesHelper\n  def fields\n    content_tag(:p, yield(\"hello\"))\n  end\nend\n".to_vec(),
    );
    helper_fields_tree.insert(
        PathBuf::from("app/views/items/_cell.html.erb"),
        b"<p><%= label_text %></p>\n".to_vec(),
    );
    helper_fields_tree.insert(
        PathBuf::from("app/views/items/show.html.erb"),
        b"<%= fields do |f| %><%= render \"items/cell\", label_text: f.upcase %><% end %>\n".to_vec(),
    );
    let mut hf_app = roundhouse::ingest::ingest_app_from_tree(helper_fields_tree).expect("ingest");
    let mut hf_diags = roundhouse::session::analyze_and_lower(&mut hf_app);
    hf_diags.extend(roundhouse::analyze::diagnose(&hf_app));
    let hf_errors: Vec<String> = hf_diags
        .iter()
        .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
        .map(ToString::to_string)
        .collect();
    assert!(
        hf_errors.is_empty(),
        "app-defined fields helper yielding String should analyze cleanly without FormBuilder errors: {hf_errors:#?}"
    );
    let (_emitted_boxes, boxes_errors) = build_app()
        .write(
            "app/helpers/boxes_helper.rb",
            "module BoxesHelper\n  def fields\n    content_tag(:p, yield(\"hello\"))\n  end\nend\n",
        )
        .write(
            "app/views/items/_cell.html.erb",
            "<p><%= label_text %></p>\n",
        )
        .write(
            "app/views/items/edit.html.erb",
            "<%= fields do |f| %><%= render \"items/cell\", label_text: f %><% end %>\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        boxes_errors.is_empty(),
        "app-defined BoxesHelper#fields rendering partial with yielded string must emit cleanly for --target ruby: {boxes_errors:#?}"
    );

    // Model overriding `self.while_preventing_writes` keeps its own return type instead of adopting the block's type,
    // and an AR model overriding `self.current_preventing_writes` with `super` still produces a refusal in check mode.
    let mut override_tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    override_tree.insert(
        PathBuf::from("db/schema.rb"),
        b"ActiveRecord::Schema.define do\n  create_table \"items\" do |t|\n    t.string \"code\"\n  end\nend\n".to_vec(),
    );
    override_tree.insert(
        PathBuf::from("app/models/application_record.rb"),
        b"class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n".to_vec(),
    );
    override_tree.insert(
        PathBuf::from("app/models/item.rb"),
        b"class Item < ApplicationRecord\n  def self.while_preventing_writes\n    yield\n    \"done\"\n  end\n  def self.use_override\n    while_preventing_writes { 1 }.upcase\n  end\n  def self.current_preventing_writes\n    super\n  end\n  def self.errors\n    new.errors\n  end\n  def self.class_entries\n    [errors.errors, Item.errors.errors]\n  end\nend\n".to_vec(),
    );
    let override_base = roundhouse::ingest::ingest_app_from_tree(override_tree).expect("ingest");
    {
        let mut app = override_base.clone();
        let mut diags = roundhouse::session::analyze_and_lower(&mut app);
        diags.extend(roundhouse::analyze::diagnose(&app));
        let msgs: Vec<String> = diags.iter().map(ToString::to_string).collect();
        assert!(
            !msgs.iter().any(|m| m.contains("upcase")),
            "overridden while_preventing_writes should keep String return type: {msgs:#?}"
        );
        assert!(
            msgs.iter().any(|m| m.contains("current_preventing_writes")),
            "super-calling current_preventing_writes override should stay refused in check mode: {msgs:#?}"
        );
    }
    {
        let mut app = override_base.clone();
        let mut diags = roundhouse::session::analyze_and_lower_for(&mut app, BuildTarget::Spinel);
        diags.extend(roundhouse::analyze::diagnose(&app));
        roundhouse::session::drop_answered_by_target(&app, BuildTarget::Spinel, &mut diags);
        let msgs: Vec<String> = diags
            .iter()
            .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
            .map(ToString::to_string)
            .collect();
        assert!(
            msgs.iter().filter(|m| m.contains("ActiveModel::Errors#errors")).count() >= 2,
            "class-side errors.errors and Item.errors.errors must refuse on Spinel instead of lowering to error_details: {msgs:#?}"
        );
    }

    // Round-4 regressions:
    // 1. Safe inherited `current_preventing_writes` override when child calls `super` stays admitted.
    // 2. Block-form lifecycle callbacks (`after_validation { errors.partition ... }`) keep instance context on Spinel.
    {
        let mut safe_super_tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
        safe_super_tree.insert(
            PathBuf::from("db/schema.rb"),
            b"ActiveRecord::Schema.define do\n  create_table \"items\" do |t|\n    t.string \"code\"\n  end\nend\n".to_vec(),
        );
        safe_super_tree.insert(
            PathBuf::from("app/models/application_record.rb"),
            b"class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\n  def self.current_preventing_writes\n    false\n  end\nend\n".to_vec(),
        );
        safe_super_tree.insert(
            PathBuf::from("app/models/item.rb"),
            b"class Item < ApplicationRecord\n  after_validation { errors.partition { |e| e.attribute == :code } }\n  def self.current_preventing_writes\n    super\n  end\n  def self.probe\n    current_preventing_writes\n  end\nend\n".to_vec(),
        );
        let safe_base = roundhouse::ingest::ingest_app_from_tree(safe_super_tree).expect("ingest");
        let mut check_app = safe_base.clone();
        let mut check_diags = roundhouse::session::analyze_and_lower(&mut check_app);
        check_diags.extend(roundhouse::analyze::diagnose(&check_app));
        let check_msgs: Vec<String> = check_diags.iter().map(ToString::to_string).collect();
        assert!(
            !check_msgs.iter().any(|m| m.contains("current_preventing_writes")),
            "child super-calling current_preventing_writes should stay admitted when ancestor overrides it: {check_msgs:#?}"
        );
        let mut spinel_app = safe_base;
        let mut spinel_diags = roundhouse::session::analyze_and_lower_for(&mut spinel_app, BuildTarget::Spinel);
        spinel_diags.extend(roundhouse::analyze::diagnose(&spinel_app));
        roundhouse::session::drop_answered_by_target(&spinel_app, BuildTarget::Spinel, &mut spinel_diags);
        let spinel_errs: Vec<String> = spinel_diags
            .iter()
            .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
            .map(ToString::to_string)
            .collect();
        assert!(
            !spinel_errs.iter().any(|m| m.contains("ActiveModel::Errors#partition")),
            "block callback after_validation must keep instance context for errors.partition on Spinel: {spinel_errs:#?}"
        );
    }

    // 3. Unrelated model-only `FormattingHelper#fields` must not desync strict-locals partial
    //    signatures vs caller kwargs (from views OR controllers) when a view uses Rails'
    //    `fields(:profile, model: @item)`, non-String block return values (`[]`, mixed
    //    String/Integer) render as empty string, and conditional inline fields (`f.text_field(:q) if cond`)
    //    stay inline without requiring a runtime builder (including on Spinel).
    let strict_run = build_app()
        .write(
            "app/models/formatting_helper.rb",
            "module FormattingHelper\n  def fields\n    \"unrelated\"\n  end\nend\n",
        )
        .write(
            "app/views/items/_model_part.html.erb",
            "<%# locals: (f:, label:) %>\n<span><%= label %>:</span><%= f.text_field :code %>\n",
        )
        .write(
            "app/views/items/_strict_part.html.erb",
            "<%# locals: (item:, f:, label:) %>\n<span><%= label %>(<%= item.code %>)</span>\n",
        )
        .write(
            "app/views/items/new.html.erb",
            concat!(
                "<div id=\"strict\"><%= fields(:profile, model: @item) do |f| %><%= render \"items/model_part\", f: f, label: \"Code\" %><% end %></div>\n",
                "<div id=\"scope_strict\"><% item = @item %><%= fields(:profile, model: item) do |f| %><%= render \"items/strict_part\", item: item, f: f, label: \"Scope\" %><% end %></div>\n",
                "<div id=\"arr\"><%= fields(:profile) { |f| [] } %></div>\n",
                "<div id=\"mixed_str\"><%= fields(:profile) { |f| @item.code == \"ok\" ? \"YES\" : 99 } %></div>\n",
                "<div id=\"mixed_int\"><%= fields(:profile) { |f| @item.code == \"no\" ? \"YES\" : 99 } %></div>\n",
                "<div id=\"cond_on\"><%= fields(:profile) { |f| f.text_field(:q) if @item.code == \"ok\" } %></div>\n",
                "<div id=\"cond_off\"><%= fields(:profile) { |f| f.text_field(:q) if @item.code == \"no\" } %></div>\n",
            ),
        )
        .write(
            "app/controllers/items_controller.rb",
            concat!(
                "class ItemsController < ApplicationController\n",
                "  def edit\n    @item = Item.new(code: \"ok\")\n  end\n",
                "  def new\n    @item = Item.new(code: \"ok\")\n  end\n",
                "  def show\n    @item = Item.new(code: \"ok\")\n    render partial: \"items/strict_part\", locals: { item: @item, f: nil, label: \"Direct\" }\n  end\n",
                "end\n",
            ),
        )
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  resources :items, only: [:edit, :new, :show]\nend\n",
        )
        .run_ruby(
            r#"
status, body, _content_type = Main.dispatch_core(
  {
    "REQUEST_METHOD" => "GET",
    "PATH_INFO" => "/items/new",
    "QUERY_STRING" => "",
    "HTTP_HOST" => "example.com"
  },
  ""
)
html = body.respond_to?(:join) ? body.join : body.to_s
raise "expected 200, got #{status}: #{html}" unless status == 200
raise "strict partial render missing input: #{html}" unless html.include?('<span>Code:</span>') && html.include?('name="profile[code]"')
raise "scope strict partial missing Scope(ok): #{html}" unless html.include?('<span>Scope(ok)</span>')
raise "array block must render empty: #{html}" unless html.include?('<div id="arr"></div>')
raise "mixed string branch must render YES: #{html}" unless html.include?('<div id="mixed_str">YES</div>')
raise "mixed int branch must render empty: #{html}" unless html.include?('<div id="mixed_int"></div>')
raise "conditional inline field when true missing input: #{html}" unless html.include?('<div id="cond_on"><input') && html.split('<div id="cond_on">', 2).last.split('</div>', 2).first.include?('name="profile[q]"')
raise "conditional inline field when false must render empty: #{html}" unless html.include?('<div id="cond_off"></div>')
# Verify controller call matches stripped partial signature (no `f:` keyword on either side).
ctrl_src = File.read("app/controllers/items_controller.rb")
raise "controller partial render must strip bound form local f: #{ctrl_src}" if ctrl_src.include?("f:")
puts "STRICT_FIELDS_OK"
"#,
        );
    strict_run.assert_passes();
    assert!(
        strict_run.stdout.contains("STRICT_FIELDS_OK"),
        "{}",
        strict_run.stdout
    );

    // Passing `f:` to a turbo_stream controller render of that same bound partial with an
    // unrelated model-only `FormattingHelper#fields` present must be rejected by the contract
    // check instead of emitting an unknown keyword `f:`.
    let (_ts_emitted, ts_errors) = build_app()
        .write(
            "app/models/formatting_helper.rb",
            "module FormattingHelper\n  def fields\n    \"unrelated\"\n  end\nend\n",
        )
        .write(
            "app/views/items/_strict_part.html.erb",
            "<%# locals: (item:, f:, label:) %>\n<span><%= label %>(<%= item.code %>)</span>\n",
        )
        .write(
            "app/views/items/edit.html.erb",
            "<%= fields(:profile, model: @item) do |f| %><%= render \"items/strict_part\", item: @item, f: f, label: \"Scope\" %><% end %>\n",
        )
        .write(
            "app/controllers/items_controller.rb",
            concat!(
                "class ItemsController < ApplicationController\n",
                "  def edit\n    @item = Item.new(code: \"ok\")\n  end\n",
                "  def show\n    @item = Item.new(code: \"ok\")\n    render turbo_stream: turbo_stream.replace(\"box\", partial: \"items/strict_part\", locals: { item: @item, f: nil, label: \"Direct\" })\n  end\n",
                "end\n",
            ),
        )
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  resources :items, only: [:edit, :show]\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        ts_errors.iter().any(|e| e.contains("local the partial does not declare")),
        "expected turbo_stream controller contract to reject stripped bound form local `f:`: {ts_errors:#?}"
    );

    // Reverse direction: controller-exposed `helper_method :fields` (with no `*Helper` module)
    // must keep `f:` on BOTH the partial definition and controller partial render calls.
    let ctrl_fields_run = build_app()
        .write(
            "app/views/items/_badge.html.erb",
            "<%# locals: (f:, label:) %>\n<span><%= label %>=<%= f %></span>\n",
        )
        .write(
            "app/views/items/edit.html.erb",
            "<%= fields do |f| %><%= render \"items/badge\", f: f, label: \"View\" %><% end %>\n",
        )
        .write(
            "app/controllers/items_controller.rb",
            concat!(
                "class ItemsController < ApplicationController\n",
                "  helper_method :fields\n",
                "  def edit\n    @item = Item.new(code: \"ok\")\n  end\n",
                "  def show\n    render partial: \"items/badge\", locals: { f: \"ctx\", label: \"Ctrl\" }\n  end\n",
                "  private\n",
                "  def fields\n    yield(\"custom\")\n  end\n",
                "end\n",
            ),
        )
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  resources :items, only: [:edit, :show]\nend\n",
        )
        .run_ruby(
            r#"
status, body, _ = Main.dispatch_core(
  { "REQUEST_METHOD" => "GET", "PATH_INFO" => "/items/1", "QUERY_STRING" => "", "HTTP_HOST" => "example.com" },
  ""
)
html = body.respond_to?(:join) ? body.join : body.to_s
raise "expected 200 for controller render with helper_method :fields, got #{status}: #{html}" unless status == 200
raise "missing Ctrl=ctx: #{html}" unless html.include?("<span>Ctrl=ctx</span>")
puts "CTRL_HELPER_FIELDS_OK"
"#,
        );
    ctrl_fields_run.assert_passes();
    assert!(
        ctrl_fields_run.stdout.contains("CTRL_HELPER_FIELDS_OK"),
        "{}",
        ctrl_fields_run.stdout
    );

    // Round-5 regressions:
    // 1. Model extending a module with safe `current_preventing_writes` + `super` stays admitted in check mode.
    // 2. `if: proc { errors.partition ... }` callback option keeps instance context on Spinel.
    // 3. `fields(:profile) { |f| f.text_field(:q) if cond }` lowers inline on Spinel without runtime builder refusal.
    {
        let mut r5_tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
        r5_tree.insert(
            PathBuf::from("db/schema.rb"),
            b"ActiveRecord::Schema.define do\n  create_table \"items\" do |t|\n    t.string \"code\"\n  end\nend\n".to_vec(),
        );
        r5_tree.insert(
            PathBuf::from("app/models/application_record.rb"),
            b"class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n".to_vec(),
        );
        r5_tree.insert(
            PathBuf::from("app/models/safe_cpw.rb"),
            b"module SafeCpw\n  def current_preventing_writes\n    false\n  end\nend\n".to_vec(),
        );
        r5_tree.insert(
            PathBuf::from("app/models/item.rb"),
            concat!(
                "class Item < ApplicationRecord\n",
                "  extend SafeCpw\n",
                "  after_validation :noop_hook, if: proc { errors.partition { |e| e.attribute == :code }.first.any? }\n",
                "  def self.current_preventing_writes\n",
                "    super\n",
                "  end\n",
                "  def self.probe\n",
                "    current_preventing_writes\n",
                "  end\n",
                "  def noop_hook\n",
                "  end\n",
                "end\n",
            ).as_bytes().to_vec(),
        );
        r5_tree.insert(
            PathBuf::from("app/controllers/items_controller.rb"),
            b"class ItemsController < ApplicationController\n  def edit\n    @item = Item.new(code: \"ok\")\n  end\nend\n".to_vec(),
        );
        r5_tree.insert(
            PathBuf::from("app/views/items/edit.html.erb"),
            b"<%= fields(:profile) { |f| f.text_field(:q) if @item.code == \"ok\" } %>\n".to_vec(),
        );
        r5_tree.insert(
            PathBuf::from("config/routes.rb"),
            b"Rails.application.routes.draw do\n  resources :items, only: [:edit]\nend\n".to_vec(),
        );
        let r5_base = roundhouse::ingest::ingest_app_from_tree(r5_tree).expect("ingest");
        let mut check_app = r5_base.clone();
        let mut check_diags = roundhouse::session::analyze_and_lower(&mut check_app);
        check_diags.extend(roundhouse::analyze::diagnose(&check_app));
        let check_msgs: Vec<String> = check_diags.iter().map(ToString::to_string).collect();
        assert!(
            !check_msgs.iter().any(|m| m.contains("current_preventing_writes")),
            "extended-module current_preventing_writes + super must stay admitted in check mode: {check_msgs:#?}"
        );

        let mut spinel_app = r5_base;
        let mut spinel_diags = roundhouse::session::analyze_and_lower_for(&mut spinel_app, BuildTarget::Spinel);
        spinel_diags.extend(roundhouse::analyze::diagnose(&spinel_app));
        roundhouse::session::drop_answered_by_target(&spinel_app, BuildTarget::Spinel, &mut spinel_diags);
        let spinel_errs: Vec<String> = spinel_diags
            .iter()
            .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
            .map(ToString::to_string)
            .collect();
        assert!(
            !spinel_errs.iter().any(|m| m.contains("ActiveModel::Errors#partition")),
            "proc callback condition must keep instance context for errors.partition on Spinel: {spinel_errs:#?}"
        );
        let (_emitted_spinel, spinel_emit_errs) = build_app()
            .write(
                "app/views/items/edit.html.erb",
                "<%= fields(:profile) { |f| f.text_field(:q) if @item.code == \"ok\" } %>\n",
            )
            .emit(BuildTarget::Spinel);
        assert!(
            spinel_emit_errs.is_empty(),
            "conditional field inside fields block must lower inline on Spinel without runtime builder refusal: {spinel_emit_errs:#?}"
        );
    }
}
