//! Exercise the same analyzed application trees that a provider receives.
use roundhouse::{
    App, Ty,
    dialect::MethodDef,
    expr::{Expr, ExprNode as N},
    ingest::ingest_app_from_tree,
    lower::relation_api::RelationApi,
    project::BuildTarget,
    rbs::print_ty,
    session::analyze_and_lower_for,
};

fn api() -> RelationApi {
    RelationApi::parse(include_str!("../runtime/contracts/active_record.rbs")).unwrap()
}

fn analyze(article: &str, service: &str) -> App {
    analyze_with_action(article, service, "")
}

fn analyze_with_action(article: &str, service: &str, action: &str) -> App {
    analyze_app(article, service, action, "")
}

fn analyze_app(article: &str, service: &str, action: &str, parent: &str) -> App {
    let base = format!(
        "class ApplicationRecord < ActiveRecord::Base\n self.abstract_class = true\n{parent}\nend"
    );
    let source = format!("class Article < ApplicationRecord\n{article}\nend");
    let files = [
        (
            "db/schema.rb",
            r#"ActiveRecord::Schema[8.1].define(version: 1) do
          create_table "articles" do |t|
            t.boolean "lol", null: false, default: false
            t.integer "group_id"
          end
        end"#,
        ),
        ("app/models/application_record.rb", base.as_str()),
        ("app/models/article.rb", &source),
        ("app/models/article_filter.rb", service),
        ("app/controllers/articles_controller.rb", action),
    ];
    let mut app = ingest_app_from_tree(
        files.into_iter().map(|(p, s)| (p.into(), s.as_bytes().to_vec())).collect(),
    )
    .unwrap();
    // Ordinary target diagnostics remain in force. Only exercise the opt-in IR here.
    let _ = analyze_and_lower_for(&mut app, BuildTarget::Rust);
    app
}

fn article(app: &App) -> &roundhouse::dialect::Model {
    app.models.iter().find(|m| m.name.0.as_str() == "Article").unwrap()
}

fn method<'a>(app: &'a App, name: &str) -> &'a MethodDef {
    article(app).methods().find(|m| m.name.as_str() == name).unwrap()
}

const ROWS: &str = "ActiveRecord::Relation[Article]";

fn send<'a>(e: &'a Expr, name: &str, ty: &str) -> &'a Expr {
    let N::Send { recv: Some(recv), method, .. } = &*e.node else {
        panic!("expected {name}, got {:?}", e.node.kind_str())
    };
    assert_eq!(method.as_str(), name);
    assert_eq!(print_ty(e.ty.as_ref().unwrap()), ty);
    recv
}

#[test]
fn scope_and_chain_preserve_the_model_arguments_and_receiver() {
    let app = analyze(
        r#"
      scope :lol, -> { where(lol: true) }
      scope :active, -> { where.not(group_id: nil) }
      def get_first(id_or_ids)
        Article.lol.where(id: id_or_ids).where.not(id: self.id).first
      end
    "#,
        "",
    );
    let api = api();
    let model = article(&app);
    assert_eq!(model.scopes().count(), 2);
    for scope in model.scopes() {
        let bound = api.lower_scope(&app, model, scope).unwrap();
        let name = if scope.name.as_str() == "lol" { "where" } else { "where_not" };
        let base = send(&bound.body, name, ROWS);
        assert!(matches!(&*base.node, N::Const { path } if *path == model.name.const_path()));
    }
    let source = method(&app, "get_first");
    let bound = api.lower_method(&app, &article(&app).name, source).unwrap();
    let excluded = send(&bound.body, "first", "Article?");
    let filtered = send(excluded, "where_not", ROWS);
    let scope = send(filtered, "where", ROWS);
    let base = send(scope, "lol", ROWS);
    assert!(matches!(&*base.node, N::Const { path } if *path == model.name.const_path()));
    let original = send(&source.body, "first", "Article?");
    let original_marker = send(original, "not", "Relation[Article]");
    let original_filter = send(original_marker, "where", "Relation[Article]");
    for (before, after) in [(original, excluded), (original_filter, filtered)] {
        let (N::Send { args: a, .. }, N::Send { args: b, .. }) = (&*before.node, &*after.node)
        else {
            unreachable!()
        };
        assert_eq!(a, b);
    }
}

#[test]
fn conditional_reassignment_and_helper_returns_stay_lazy() {
    let app = analyze(
        r#"
      def enabled
        Article.where(lol: true)
      end
      def filtered(group)
        rows = enabled
        rows = rows.where(group_id: group) if group
        rows
      end
      def query(group)
        filtered(group).first
      end
    "#,
        "",
    );
    let api = api();
    let filtered = api.lower_method(&app, &article(&app).name, method(&app, "filtered")).unwrap();
    let N::Seq { exprs } = &*filtered.body.node else { panic!() };
    assert_eq!(print_ty(filtered.body.ty.as_ref().unwrap()), ROWS);
    assert_eq!(exprs.len(), 3);
    assert!(matches!(&*exprs[1].node, N::If { .. }));
    let mut calls = vec![];
    fn collect(e: &Expr, calls: &mut Vec<String>) {
        if let N::Send { method, .. } = &*e.node {
            calls.push(method.as_str().to_owned());
        }
        if matches!(&*e.node, N::Assign { .. } | N::Send { .. })
            || matches!(&*e.node,N::Var{name,..} if name.as_str()=="rows")
        {
            assert_eq!(print_ty(e.ty.as_ref().unwrap()), ROWS);
        }
        e.node.for_each_child(&mut |c| collect(c, calls));
    }
    collect(&filtered.body, &mut calls);
    assert_eq!(calls, ["enabled", "where"]);
    let query = api.lower_method(&app, &article(&app).name, method(&app, "query")).unwrap();
    let helper = send(&query.body, "first", "Article?");
    assert_eq!(print_ty(helper.ty.as_ref().unwrap()), ROWS);
}

#[test]
fn service_state_and_the_service_method_named_all_keep_their_owners() {
    let app = analyze(
        r#"
      def query
        filters = ArticleFilter.new
        filters.enabled
        filters.all.first
      end
    "#,
        r#"
      class ArticleFilter
        def initialize
          @rows = Article.all
        end
        def enabled
          @rows = @rows.where(lol: true)
          self
        end
        def all
          @rows
        end
      end
    "#,
    );
    let api = api();
    let service =
        app.library_classes.iter().find(|c| c.name.0.as_str() == "ArticleFilter").unwrap();
    let lower = |name| {
        api.lower_method(
            &app,
            &service.name,
            service.methods().find(|m| m.name.as_str() == name).unwrap(),
        )
        .unwrap()
        .body
    };
    let init = lower("initialize");
    let N::Assign { value, .. } = &*init.node else { panic!() };
    send(value, "all", ROWS);
    let enabled = lower("enabled");
    let N::Seq { exprs } = &*enabled.node else { panic!() };
    let N::Assign { value, .. } = &*exprs[0].node else { panic!() };
    let rows = send(value, "where", ROWS);
    assert!(matches!(&*rows.node, N::Ivar { .. }));
    assert_eq!(rows.ty, lower("all").ty);
    assert_eq!(print_ty(rows.ty.as_ref().unwrap()), ROWS);
    let query = api.lower_method(&app, &article(&app).name, method(&app, "query")).unwrap();
    let N::Seq { exprs } = &*query.body.node else { panic!() };
    let filters = send(send(exprs.last().unwrap(), "first", "Article?"), "all", ROWS);
    assert_eq!(print_ty(filters.ty.as_ref().unwrap()), "ArticleFilter");
}

#[test]
fn unsupported_links_fail_without_rewriting_arrays_or_nullable_state() {
    let app = analyze(
        r#"
      def ordinary
        [1, 2].first
      end
      def ordered
        Article.where(lol: true).order(:id, lol: :sideways).first
      end
      def initialize_rows
        @rows = Article.all
      end
      def filter
        @rows.where(lol: true)
      end
    "#,
        "",
    );
    let api = api();
    let ordinary = method(&app, "ordinary");
    assert_eq!(api.lower_method(&app, &article(&app).name, ordinary).unwrap().body, ordinary.body);
    for (name, reason) in [("ordered", "order"), ("filter", "where")] {
        let source = method(&app, name);
        assert_eq!(
            api.lower_method(&app, &article(&app).name, source).unwrap_err().as_str(),
            reason
        );
    }
    assert!(matches!(&method(&app, "filter").body.ty, Some(Ty::Relation { .. })));
}

#[test]
fn implicit_and_explicit_class_receivers_follow_the_same_contract() {
    let app = analyze(
        r#"
      scope :recent, -> { order(:id).where(lol: true) }
      scope :old, -> { self.limit(3) }
      def self.drafts
        where.not(lol: true)
      end
      def self.by_rank
        self.where("group_id = ?", 3)
      end
      def self.restricted
        order(:id)
      end
    "#,
        "",
    );
    let api = api();
    let model = article(&app);
    assert_eq!(model.scopes().count(), 2);
    for scope in model.scopes() {
        let bound = api.lower_scope(&app, model, scope).unwrap();
        let base = if scope.name.as_str() == "recent" {
            send(send(&bound.body, "where", ROWS), "order", ROWS)
        } else {
            send(&bound.body, "limit", ROWS)
        };
        assert!(matches!(&*base.node,N::Const{path} if *path==model.name.const_path()));
    }
    let lower = |name| api.lower_method(&app, &model.name, method(&app, name));
    send(&lower("restricted").unwrap().body, "order", ROWS);
    for (name, expected) in [("drafts", "where_not"), ("by_rank", "where_sql")] {
        let bound = lower(name).unwrap();
        let base = send(&bound.body, expected, ROWS);
        assert!(matches!(&*base.node,N::Const{path} if *path==model.name.const_path()));
        if name == "by_rank" {
            let N::Send { args, .. } = &*bound.body.node else { panic!() };
            assert!(matches!(&*args[1].node, N::Array{elements,..} if elements.len()==1));
        }
    }
}

#[test]
fn optional_and_nested_relations_keep_their_shape_across_the_signature() {
    let app = analyze("def rows; Article.all; end", "");
    let model = article(&app);
    let mut source = method(&app, "rows").clone();
    let rows = Ty::Relation { of: model.name.clone() };
    let optional = Ty::Union { variants: vec![rows, Ty::Nil].into() };
    let nested = Ty::Array { elem: optional.clone().into() };
    source.signature =
        Some(roundhouse::lower::typing::fn_sig(vec![("rows".into(), nested)], optional));
    let bound = api().lower_method(&app, &model.name, &source).unwrap();
    let Some(Ty::Fn(sig)) = bound.signature else { panic!() };
    assert_eq!(print_ty(&sig.ret), format!("{ROWS}?"));
    assert_eq!(print_ty(&sig.params[0].ty), format!("Array[{ROWS}?]"));
}

#[test]
fn a_model_override_is_not_a_query_forward_or_a_dotted_marker() {
    let app = analyze(
        r#"
      def self.where
        Article.all
      end
      def self.call_override
        Article.where
      end
      def self.exclude
        Article.where.not(lol: false)
      end
    "#,
        "",
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    let body = lower("call_override").unwrap().body;
    assert!(
        matches!(&*body.node,N::Send{method,args,..} if method.as_str()=="where" && args.is_empty())
    );
    assert!(lower("exclude").is_err());
}

#[test]
fn the_class_does_not_forward_every_relation_method() {
    let app = analyze("def bad; Article.to_a; end\n def good; Article.all.to_a; end", "");
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    assert_eq!(lower("bad").unwrap_err().as_str(), "to_a");
    let good = lower("good").unwrap();
    send(send(&good.body, "to_a", "Array[Article]"), "all", ROWS);
}

#[test]
fn a_sequence_receiver_uses_its_last_value_without_repeating_the_assignment() {
    let app = analyze(
        r#"
      def read
        (rows = Article.all; rows).where("id = ?", 1)
      end
      def unsupported
        (rows = Article.all; rows).order(:id, lol: :sideways)
      end
    "#,
        "",
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    let read = lower("read").unwrap();
    let sequence = send(&read.body, "where_sql", ROWS);
    assert!(matches!(&*sequence.node,N::Seq{exprs} if exprs.len()==2));
    assert_eq!(print_ty(sequence.ty.as_ref().unwrap()), ROWS);
    assert_eq!(lower("unsupported").unwrap_err().as_str(), "order");
}

#[test]
fn controller_filters_keep_the_request_and_the_lazy_receiver() {
    let app = analyze_with_action(
        "",
        "",
        r#"
      class ArticlesController < ActionController::Base
        def index
          category = params[:category]
          rows = Article.where(lol: true)
          rows = rows.where.not(group_id: category) if category
          @article = rows.first
        end
      end
    "#,
    );
    let source = &app
        .controllers
        .iter()
        .flat_map(|c| c.actions())
        .find(|a| a.name.as_str() == "index")
        .unwrap()
        .body;
    let original = source.clone();
    let prepared = api().lower_action(&app, source).unwrap();
    let N::Seq { exprs } = &*prepared.node else { panic!() };
    let N::Seq { exprs: before } = &*original.node else { panic!() };
    assert_eq!(exprs[0], before[0]);
    let N::If { then_branch, .. } = &*exprs[2].node else { panic!() };
    let N::Assign { value, .. } = &*then_branch.node else { panic!() };
    let refined = send(value, "where_not", ROWS);
    assert_eq!(print_ty(refined.ty.as_ref().unwrap()), ROWS);
    let N::Assign { value, .. } = &*exprs[3].node else { panic!() };
    let rows = send(value, "first", "Article?");
    assert_eq!(print_ty(rows.ty.as_ref().unwrap()), ROWS);
    assert_eq!(source, &original);
}

#[test]
fn parameter_defaults_are_prepared_on_the_copy_and_checked_before_the_body() {
    let app = analyze(
        r#"
      def read(row = Article.where("id = ?", 1).first); row; end
      def ordered(row: Article.order(:id).second); row; end
      def bad(row: Article.order(:id, lol: :sideways)); row; end
      scope :lookup, ->(rows = where("id = ? AND title = ?", 1, "O'Hare")) { rows }
      scope :bad_lookup, ->(rows = Article.order(:id, lol: :sideways)) { rows }
    "#,
        "",
    );
    let api = api();
    let m = article(&app);
    let source = method(&app, "read");
    let prepared = api.lower_method(&app, &m.name, source).unwrap();
    let row = prepared.params[0].default.as_ref().unwrap();
    send(send(row, "first", "Article?"), "where_sql", ROWS);
    let original = source.params[0].default.as_ref().unwrap();
    send(send(original, "first", "Article?"), "where", "Relation[Article]");
    let ordered = api.lower_method(&app, &m.name, method(&app, "ordered")).unwrap();
    let default = ordered.params[0].default.as_ref().unwrap();
    send(send(default, "second", "Article?"), "order", ROWS);
    assert_eq!(api.lower_method(&app, &m.name, method(&app, "bad")).unwrap_err().as_str(), "order");
    assert_eq!(m.scopes().count(), 2);
    for s in m.scopes() {
        let bound = api.lower_scope(&app, m, s);
        if s.name.as_str() == "lookup" {
            send(bound.unwrap().params[0].default.as_ref().unwrap(), "where_sql", ROWS);
        } else {
            assert_eq!(bound.unwrap_err().as_str(), "order");
        }
    }
}

#[test]
fn inherited_overrides_keep_their_ownership_including_dotted_markers() {
    let app = analyze_app(
        r#"
      def self.explicit; Article.where("id = ?", 1); end
      def self.implicit; where("id = ?", 1); end
      def self.exclude; Article.where.not(id: 1); end
      def self.custom; Article.order(:id); end
    "#,
        "",
        "",
        r#"
      def self.where(*args); Article.all; end
      scope :order, ->(key) { all }
    "#,
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    for (name, expected) in [("explicit", "where"), ("implicit", "where"), ("custom", "order")] {
        let bound = lower(name).unwrap();
        assert!(matches!(&*bound.body.node,N::Send {method, ..} if method.as_str() == expected));
    }
    assert!(lower("exclude").is_err());
}

#[test]
fn class_objects_are_distinct_from_instances_and_ambiguous_classes() {
    let app = analyze(
        r#"
      RECORD = Article.new
      def record; RECORD.where("id = ?", 1); end
      def nullable(flag); klass = flag ? Article : nil; klass.where(id: 1); end
      def local; klass = Article; klass.where("id = ?", 1); end
      def absolute; ::Article.where("id = ?", 1); end
      def instance; Article.new.where("id = ?", 1); end
      def ambiguous(flag); (flag ? Article : Comment).where("id = ?", 1); end
    "#,
        "class Comment < ApplicationRecord; end",
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    let local = lower("local").unwrap();
    let N::Seq { exprs } = &*local.body.node else { panic!() };
    assert!(matches!(&*send(&exprs[1], "where_sql", ROWS).node, N::Var { .. }));
    send(&lower("absolute").unwrap().body, "where_sql", ROWS);
    assert!(
        matches!(&*lower("instance").unwrap().body.node,N::Send{method,..} if method.as_str()=="where")
    );
    assert!(
        matches!(&*lower("record").unwrap().body.node, N::Send {method, ..} if method.as_str() == "where")
    );
    assert_eq!(lower("nullable").unwrap_err().as_str(), "where");
    assert_eq!(lower("ambiguous").unwrap_err().as_str(), "where");
}

#[test]
fn eval_and_exec_rebind_only_the_block_and_preserve_explicit_constants() {
    let app = analyze(
        r#"
      def self.read
        Comment.instance_exec(where(id: 1)) { Article.where(id: 1); where(id: 1).first }
      end
      def self.other; Comment.class_eval { self.where.not(id: 1) }; end
      def self.unknown(obj); obj.instance_eval { where(id: 1) }; end
    "#,
        "class Comment < ApplicationRecord; end",
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    let read = lower("read").unwrap();
    assert_eq!(print_ty(read.body.ty.as_ref().unwrap()), "Comment?");
    let N::Send { args, block: Some(block), .. } = &*read.body.node else { panic!() };
    send(&args[0], "where", ROWS);
    let N::Lambda { body, .. } = &*block.node else { panic!() };
    let N::Seq { exprs } = &*body.node else { panic!() };
    send(&exprs[0], "where", ROWS);
    let comments = "ActiveRecord::Relation[Comment]";
    let base = send(send(&exprs[1], "first", "Comment?"), "where", comments);
    assert!(matches!(&*base.node,N::Const{path} if path[0].as_str()=="Comment"));
    let other = lower("other").unwrap();
    let N::Send { block: Some(block), .. } = &*other.body.node else { panic!() };
    let N::Lambda { body, .. } = &*block.node else { panic!() };
    send(body, "where_not", comments);
    assert_eq!(lower("unknown").unwrap_err().as_str(), "where");
}

#[test]
fn application_eval_overrides_keep_the_lexical_model_on_the_correct_side() {
    let app = analyze(
        r#"
      def self.via_instance; Runner.new.instance_exec { where("id = ?", 1) }; end
      def self.via_class; Runner.class_eval { where("id = ?", 1) }; end
      def self.builtin; Runner.instance_exec { where(id: 1) }; end
    "#,
        r#"
      class Runner
        def instance_exec; yield; end
        def self.class_eval; yield; end
      end
    "#,
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    for name in ["via_instance", "via_class"] {
        let prepared = lower(name).unwrap();
        let N::Send { block: Some(block), .. } = &*prepared.body.node else { panic!() };
        let N::Lambda { body, .. } = &*block.node else { panic!() };
        let base = send(body, "where_sql", ROWS);
        assert!(
            matches!(&*base.node, N::Const { path } if *path == article(&app).name.const_path())
        );
    }
    assert_eq!(lower("builtin").unwrap_err().as_str(), "where");
}

#[test]
fn an_untyped_scope_default_respects_a_class_side_eval_override() {
    let app = analyze(
        r#"scope :active, ->(rows = Comment.class_eval { where("id = ?", 1) }) { rows }"#,
        "class Comment < ApplicationRecord; def self.class_eval; yield; end; end",
    );
    let model = article(&app);
    let scope = api().lower_scope(&app, model, model.scopes().next().unwrap()).unwrap();
    let default = scope.params[0].default.as_ref().unwrap();
    let N::Send { block: Some(block), .. } = &*default.node else { panic!() };
    let N::Lambda { body, .. } = &*block.node else { panic!() };
    let base = send(body, "where_sql", ROWS);
    assert!(matches!(&*base.node, N::Const { path } if *path == model.name.const_path()));
}

#[test]
fn rebound_queries_cannot_leave_locals_with_the_enclosing_model_type() {
    let app = analyze(
        r#"
      def self.implicit; Comment.class_eval { rows = where(id: 1); rows.first }; end
      def self.dotted; Comment.instance_exec { rows = self.where.not(id: 1); rows.first }; end
      def self.conditional(flag); Comment.module_exec { rows = where(id: 1) if flag; rows }; end
      def self.outside; rows = Comment.class_eval { where(id: 1) }; rows.first; end
      def self.explicit; Comment.class_eval { id = 1; rows = Article.where(id: id); rows.first }; end
      def self.ordinary; rows = where(id: 1); rows.first; end
      def self.direct; Comment.instance_eval { id = 1; where(id: id).first }; end
    "#,
        "class Comment < ApplicationRecord; end",
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    for name in ["implicit", "dotted", "conditional", "outside"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "where", "{name}");
    }
    for (name, ty) in [("explicit", "Article?"), ("ordinary", "Article?"), ("direct", "Comment?")] {
        assert_eq!(print_ty(lower(name).unwrap().body.ty.as_ref().unwrap()), ty, "{name}");
    }
}

#[test]
fn eval_and_exec_cannot_bypass_the_relation_contract() {
    let app = analyze(
        r#"
      def direct; Article.all.instance_exec { 1 }; end
      def nullable(flag); rows = flag ? Article.all : nil; rows.instance_eval { 1 }; end
    "#,
        "",
    );
    let api = api();
    for (name, message) in [("direct", "instance_exec"), ("nullable", "instance_eval")] {
        let source = method(&app, name);
        if name == "nullable" {
            let N::Seq { exprs } = &*source.body.node else { panic!() };
            let N::Send { recv: Some(recv), .. } = &*exprs[1].node else { panic!() };
            assert!(
                matches!(&recv.ty, Some(Ty::Union { variants }) if variants.iter().any(|t| matches!(t, Ty::Relation { .. })))
            );
        }
        assert_eq!(
            api.lower_method(&app, &article(&app).name, source).unwrap_err().as_str(),
            message
        );
    }
}

#[test]
fn conditional_relation_keeps_block_model_for_first() {
    let app = analyze(
        r#"
      def self.read(flag)
        Comment.class_eval { flag ? where(id: 1) : where(id: 2) }.first
      end
      "#,
        "class Comment < ApplicationRecord; end",
    );
    let lower = api().lower_method(&app, &article(&app).name, method(&app, "read")).unwrap();
    let N::Send { recv: Some(eval), .. } = &*lower.body.node else { panic!("expected first") };
    let N::Send { block: Some(block), .. } = &*eval.node else { panic!("expected class_eval") };
    let N::Lambda { body, .. } = &*block.node else { panic!("expected block") };
    let N::If { then_branch, else_branch, .. } = &*body.node else { panic!("expected condition") };
    let comments = "ActiveRecord::Relation[Comment]";
    for branch in [then_branch, else_branch] {
        let base = send(branch, "where", comments);
        assert!(matches!(&*base.node, N::Const { path } if path[0].as_str() == "Comment"));
    }
    assert_eq!(print_ty(body.ty.as_ref().unwrap()), comments);
    assert_eq!(print_ty(eval.ty.as_ref().unwrap()), comments);
    send(&lower.body, "first", "Comment?");
}

#[test]
fn ordered_windows_and_independent_counts_stay_lazy() {
    let app = analyze(
        r#"
      def mixed
        Article.where("id <> ? AND name = ?", 1, "O'Hare").exists?
      end
      def window
        Article.order(id: :desc).limit(3).offset(1).second
      end
      def counts
        rows = Article.where(lol: true)
        before = rows.count
        [before, rows.where(group_id: 1).count, rows.count]
      end
      def lookup
        Article.find_by(id: 1)
      end
    "#,
        "",
    );
    let api = api();
    let lower =
        |name| api.lower_method(&app, &article(&app).name, method(&app, name)).unwrap().body;
    let mixed = lower("mixed");
    let filter = send(&mixed, "exists?", "bool");
    send(filter, "where_sql", ROWS);
    let N::Send { args, .. } = &*filter.node else { unreachable!() };
    assert!(matches!(&args[1].ty, Some(Ty::Array {elem})
        if matches!(&**elem, Ty::Union {variants} if variants.as_slice() == [Ty::Int,Ty::Str])));
    let window = lower("window");
    let offset = send(&window, "second", "Article?");
    send(send(send(offset, "offset", ROWS), "limit", ROWS), "order", ROWS);
    send(&lower("lookup"), "find_by", "Article?");
    let counts = lower("counts");
    let N::Seq { exprs } = &*counts.node else { panic!() };
    let N::Assign { value, .. } = &*exprs[1].node else { panic!() };
    send(value, "count", "Integer");
    let N::Array { elements, .. } = &*exprs[2].node else { panic!() };
    send(send(&elements[1], "count", "Integer"), "where", ROWS);
    assert_eq!(print_ty(send(&elements[2], "count", "Integer").ty.as_ref().unwrap()), ROWS);
}

#[test]
fn literal_projections_follow_the_receivers_schema() {
    let app = analyze(
        r#"
      scope :matching, ->(term) { where("name LIKE ?", "%#{term}%") }
      def ids; Article.none.reorder(:id).pluck(:id); end
      def groups; Article.where(group_id: 1..).order(:lol, :id).pluck("group_id"); end
      def mixed; Article.order(:id).reorder(lol: :desc, id: :asc).pluck(:id, "group_id", :id); end
      def unknown; Article.all.pluck(:missing); end
      def dynamic(key); Article.all.pluck(key); end
      def empty; Article.all.pluck; end
      def foreign; Article.all.pluck("comments.id"); end
      def self.group_id; "unrelated"; end
    "#,
        "",
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    let model = article(&app);
    let scope = api.lower_scope(&app, model, model.scopes().next().unwrap()).unwrap();
    send(&scope.body, "where_sql", ROWS);
    let ids = lower("ids").unwrap();
    send(send(send(&ids.body, "pluck", "Array[Integer]"), "reorder", ROWS), "none", ROWS);
    send(&lower("groups").unwrap().body, "pluck", "Array[Integer?]");
    let mixed = lower("mixed").unwrap();
    let Ty::Array { elem } = mixed.body.ty.unwrap() else { panic!() };
    let Ty::Tuple { elems } = &*elem else { panic!() };
    assert_eq!(elems.iter().map(print_ty).collect::<Vec<_>>(), ["Integer", "Integer?", "Integer"]);
    for name in ["unknown", "dynamic", "empty", "foreign"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "pluck", "{name}");
    }
}

#[test]
fn projections_decode_temporal_columns_and_keep_database_nullability() {
    let files = [
        (
            "db/schema.rb",
            r#"ActiveRecord::Schema[8.1].define(version: 1) do
          create_table "articles" do |t|
            t.datetime "published_at", null: false
            t.date "expires_on"
            t.string "title"
            t.virtual "slug", type: :string, as: "title || '-slug'", stored: true, null: false
            t.virtual "subtitle", type: :string, as: "title || '-subtitle'", stored: true
            t.json "metadata"
          end
        end"#,
        ),
        (
            "app/models/article.rb",
            r#"class Article < ActiveRecord::Base
          def published_at; "display"; end
          def times; Article.all.pluck(:published_at); end
          def dates; Article.all.pluck("expires_on"); end
          def mixed; Article.all.pluck(:slug, :subtitle, :published_at, :expires_on); end
          def unknown; Article.all.pluck(:metadata); end
        end"#,
        ),
    ];
    let mut app = ingest_app_from_tree(
        files
            .into_iter()
            .map(|(p, s)| (p.into(), s.as_bytes().to_vec()))
            .collect(),
    )
    .unwrap();
    let _ = analyze_and_lower_for(&mut app, BuildTarget::Rust);
    let model = article(&app);
    let table = &app.schema.tables[&model.table.0];
    assert_eq!(
        table
            .columns
            .iter()
            .filter(|c| c.generated.is_some())
            .count(),
        2
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &model.name, method(&app, name));
    send(&lower("times").unwrap().body, "pluck", "Array[Time]");
    send(&lower("dates").unwrap().body, "pluck", "Array[Date?]");
    let Ty::Array { elem } = lower("mixed").unwrap().body.ty.unwrap() else {
        panic!()
    };
    let Ty::Tuple { elems } = &*elem else {
        panic!()
    };
    assert_eq!(
        elems.iter().map(print_ty).collect::<Vec<_>>(),
        ["String", "String?", "Time", "Date?"]
    );
    assert_eq!(lower("unknown").unwrap_err().as_str(), "pluck");
}

#[test]
fn filter_service_preserves_the_relation_across_a_fluent_update_and_handoff() {
    let app = analyze(
        "",
        r#"
      class ArticleFilter
        def keep(group)
          @items = @items.where(group_id: group)
          self
        end
        def rows
          @items.distinct
        end
        def initialize
          @items = Article.all
        end
      end
    "#,
    );
    let source = app
        .library_classes
        .iter()
        .find(|c| c.name.0.as_str() == "ArticleFilter")
        .unwrap();
    let filter = api().lower_filter_class(&app, source).unwrap();
    assert_eq!(filter.field.as_str(), "items");
    assert_eq!(filter.model, article(&app).name);
    let rows = filter
        .class
        .methods()
        .find(|m| m.name.as_str() == "rows")
        .unwrap();
    let field = send(&rows.body, "distinct", ROWS);
    assert_eq!(print_ty(field.ty.as_ref().unwrap()), ROWS);
    assert!(matches!(&*field.node,N::Ivar{name} if name==&filter.field));
}

#[test]
fn filter_candidate_requires_one_initialized_slot_and_fluent_writers() {
    for body in [
        "@other = @items.where(lol: true); self",
        "@items = @items.where(lol: true); nil",
        "@items = Article.where(lol: true); self",
        "@items = @items.where(lol: true)",
        "@items.distinct(false)",
    ] {
        let app = analyze(
            "",
            &format!(
                "class ArticleFilter\n def initialize; @items = Article.all; end\n def keep; {body}; end\nend"
            ),
        );
        let source = app
            .library_classes
            .iter()
            .find(|c| c.name.0.as_str() == "ArticleFilter")
            .unwrap();
        assert!(api().lower_filter_class(&app, source).is_none(), "{body}");
    }
}

#[test]
fn helper_chain_keeps_lazy_rows_until_each_projection() {
    let app = analyze(
        r#"
      def ids(group)
        base = enabled(group)
        [base.where(lol: true).order(:id).pluck(:id), base.order(:id).pluck(:id)]
      end
      def enabled(group)
        grouped(group).where(lol: true)
      end
      def grouped(group)
        Article.where(group_id: group)
      end
    "#,
        "",
    );
    let lower = |name| {
        api()
            .lower_method(&app, &article(&app).name, method(&app, name))
            .unwrap()
    };
    for name in ["grouped", "enabled"] {
        assert_eq!(print_ty(lower(name).body.ty.as_ref().unwrap()), ROWS);
    }
    let ids = lower("ids");
    let N::Seq { exprs } = &*ids.body.node else {
        panic!()
    };
    assert_eq!(print_ty(exprs[0].ty.as_ref().unwrap()), ROWS);
    let N::Array { elements, .. } = &*exprs[1].node else {
        panic!()
    };
    assert_eq!(elements.len(), 2);
    for e in elements {
        send(send(e, "pluck", "Array[Integer]"), "order", ROWS);
    }
}

#[test]
fn or_keeps_both_relations_on_the_same_model_in_methods_and_scopes() {
    let app = analyze(
        r#"
      scope :visible, -> { where(lol: true).or(where(group_id: nil)) }
      def either(group)
        Article.where(lol: true).or(Article.where(group_id: group)).where("id >= ?", 0).pluck(:id)
      end
      def mixed; Article.all.or(Comment.where(id: 1)); end
      def optional(flag); Article.all.or(flag ? Article.all : nil); end
      def unknown(other); Article.all.or(other); end
    "#,
        "class Comment < ApplicationRecord; end",
    );
    let api = api();
    let model = article(&app);
    let lower = |name| api.lower_method(&app, &model.name, method(&app, name));
    let scope = api.lower_scope(&app, model, model.scopes().next().unwrap()).unwrap();
    let query = lower("either").unwrap();
    let filtered = send(&query.body, "pluck", "Array[Integer]");
    for joined in [&scope.body, send(filtered, "where_sql", ROWS)] {
        send(send(joined, "or", ROWS), "where", ROWS);
        let N::Send { args, .. } = &*joined.node else { panic!() };
        send(&args[0], "where", ROWS);
    }
    for name in ["mixed", "optional", "unknown"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "or", "{name}");
    }
}

#[test]
fn a_subquery_selects_one_column_on_its_own_model_without_loading_rows() {
    let app = analyze(
        r#"
      def filtered(flag)
        keys = Article.where(lol: flag).select(:group_id)
        Comment.where.not(id: keys)
      end
      def dynamic(key); Article.all.select(key); end
      def missing; Article.all.select(:bad); end
      def many; Article.all.select(:id, :lol); end
      def raw; Article.all.select("id AS x"); end
      def enumerable; Article.all.select { |row| row.lol }; end
    "#,
        "class Comment < ApplicationRecord; end",
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    let read = lower("filtered").unwrap();
    let N::Seq { exprs } = &*read.body.node else { panic!() };
    let N::Assign { value, .. } = &*exprs[0].node else { panic!() };
    send(send(value, "select", ROWS), "where", ROWS);
    send(&exprs[1], "where_not", "ActiveRecord::Relation[Comment]");
    let N::Send { args, .. } = &*exprs[1].node else { panic!() };
    let N::Hash { entries, .. } = &*args[0].node else { panic!() };
    assert_eq!(print_ty(entries[0].1.ty.as_ref().unwrap()), ROWS);
    // Block select already lowered to Enumerable#filter before this pass.
    assert_eq!(lower("enumerable").unwrap_err().as_str(), "filter");
    for name in ["dynamic", "missing", "many", "raw"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "select", "{name}");
    }
}

#[test]
fn select_requires_the_physical_column_name_even_for_a_custom_primary_key() {
    let mut app = analyze(
        r#"
      self.primary_key = "group_id"
      def keys; Article.all.select(:group_id); end
      def absent; Article.all.select(:id); end
      def ids; Article.all.pluck(:id); end
    "#,
        "",
    );
    let name = article(&app).table.0.clone();
    let table = app.schema.tables.get_mut(&name).unwrap();
    table.columns.retain(|c| c.name.as_str() != "id");
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    send(&lower("keys").unwrap().body, "select", ROWS);
    assert_eq!(lower("absent").unwrap_err().as_str(), "select");
    send(&lower("ids").unwrap().body, "pluck", "Array[Integer?]");
}

#[test]
fn integer_aggregates_keep_empty_set_nullability_and_require_a_stored_integer() {
    let app = analyze(
        r#"
      def stats(ids)
        rows = Article.where(id: ids)
        [rows.sum(:group_id), rows.minimum(:group_id), rows.maximum(:id)]
      end
      def absent; Article.all.minimum(:absent); end
      def dynamic(col); Article.all.maximum(col); end
      def raw; Article.all.minimum("id + 1"); end
      def boolean; Article.all.maximum(:lol); end
      def grouped; Article.group(:id).minimum(:group_id); end
    "#,
        "",
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    let read = lower("stats").unwrap();
    let N::Seq { exprs } = &*read.body.node else { panic!() };
    let N::Array { elements, .. } = &*exprs[1].node else { panic!() };
    assert_eq!(print_ty(exprs[1].ty.as_ref().unwrap()), "Array[Integer?]");
    for (i, (name, ty)) in
        [("sum_integer", "Integer"), ("minimum", "Integer?"), ("maximum", "Integer?")]
            .into_iter()
            .enumerate()
    {
        let receiver = send(&elements[i], name, ty);
        assert_eq!(print_ty(receiver.ty.as_ref().unwrap()), ROWS);
    }
    for (name, rejected) in [
        ("absent", "minimum"),
        ("dynamic", "maximum"),
        ("raw", "minimum"),
        ("boolean", "maximum"),
        ("grouped", "group"),
    ] {
        assert_eq!(lower(name).unwrap_err().as_str(), rejected, "{name}");
    }
}

#[test]
fn grouping_stays_inside_direct_projections_with_checked_binds() {
    let app = analyze(
        r#"
      def keys; Article.group(:group_id).having("COUNT(*) >= ?", 2).order(:group_id).pluck(:group_id); end
      def simple; Article.all.group(:id).pluck(:id); end
      def missing; Article.group(:absent).pluck(:id); end
      def raw; Article.group("id").pluck(:id); end
      def unknown(n); Article.group(:id).having("COUNT(*) >= ?", n).pluck(:id); end
      def ungrouped; Article.all.having("COUNT(*) > 0").pluck(:id); end
      def scalar; Article.group(:id).order(:id).count; end
      def summed; Article.group(:id).sum(:id); end
      def high; Article.group(:id).maximum(:id); end
      def escape; Article.group(:id); end
      def local; rows = Article.group(:id); rows.count; end
      def branch(flag); (flag ? Article.group(:id) : Article.all).pluck(:id); end
      def nested; Article.where(id: Article.group(:id)).pluck(:id); end
    "#,
        "",
    );
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    let keys = lower("keys").unwrap();
    let ordered = send(&keys.body, "pluck", "Array[Integer?]");
    let having = send(ordered, "order", ROWS);
    send(send(having, "having", ROWS), "group", ROWS);
    send(&lower("simple").unwrap().body, "pluck", "Array[Integer]");
    for name in ["missing", "raw", "scalar", "summed", "high", "escape", "local", "branch", "nested"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "group", "{name}");
    }
    for name in ["unknown", "ungrouped"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "having", "{name}");
    }
}

#[test]
fn integer_aggregates_reject_aliases_and_codecs_including_inherited_ones() {
    for declaration in [
        "alias_attribute :group_id, :lol",
        "serialize :group_id, coder: JSON",
        "encrypts :group_id",
        "attribute :group_id, :string",
        "store :group_id",
        "enum :group_id, { first: 1 }",
        "serialize :group_id if enabled?",
        "with_options default: 1 do; attribute :group_id, :string; end",
        "include CustomTypes",
        "prepend CustomTypes",
        "extend CustomTypes",
    ] {
        for (child, parent) in [(declaration, ""), ("", declaration)] {
            let code = format!("{child}\ndef smallest; Article.all.minimum(:group_id); end");
            let app = analyze_app(&code, "", "", parent);
            let result = api().lower_method(&app, &article(&app).name, method(&app, "smallest"));
            assert!(result.is_err(), "{child} / {parent}");
        }
    }
}

#[test]
fn qualified_pluck_requires_the_physical_primary_key() {
    let files = [
        ("db/schema.rb", r#"ActiveRecord::Schema[8.1].define(version: 1) do
            create_table "articles" do |t|
              t.string "name"
            end
            create_table "notes", id: false do |t|
              t.string "uuid", null: false
              t.integer "article_id"
            end
        end"#),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base; self.abstract_class = true; end"),
        ("app/models/note.rb", r#"class Note < ApplicationRecord; self.primary_key = "uuid"; end"#),
        ("app/models/article.rb", r#"
          class Article < ApplicationRecord
            has_many :notes
            def absent; Article.joins(:notes).pluck(notes: :id); end
            def stored; Article.joins(:notes).pluck(notes: :uuid); end
            def outer; Article.left_joins(:notes).pluck(notes: :uuid); end
          end
        "#),
    ];
    let mut app = ingest_app_from_tree(
        files.into_iter().map(|(p, s)| (p.into(), s.as_bytes().to_vec())).collect(),
    ).unwrap();
    let _ = analyze_and_lower_for(&mut app, BuildTarget::Rust);
    let api = api();
    let lower = |name| api.lower_method(&app, &article(&app).name, method(&app, name));
    assert_eq!(lower("absent").unwrap_err().as_str(), "pluck");
    send(&lower("stored").unwrap().body, "pluck", "Array[String]");
    send(&lower("outer").unwrap().body, "pluck", "Array[String?]");
}

#[test]
fn association_defaults_require_the_parent_key_in_both_directions() {
    use roundhouse::lower::relation_api::join_path;
    let files = [
        ("db/schema.rb", r#"ActiveRecord::Schema[8.1].define(version: 1) do
            create_table "articles", primary_key: "article_pk" do |t|
              t.integer "id"
            end
            create_table "notes" do |t|
              t.integer "article_id"
            end
        end"#),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base; self.abstract_class = true; end"),
        ("app/models/article.rb", r#"class Article < ApplicationRecord
            has_many :notes
            has_many :by_id, class_name: "Note", primary_key: :id
        end"#),
        ("app/models/note.rb", r#"class Note < ApplicationRecord
            belongs_to :article
            belongs_to :by_id, class_name: "Article", foreign_key: :article_id, primary_key: :id
        end"#),
    ];
    let mut app = ingest_app_from_tree(
        files.into_iter().map(|(p, s)| (p.into(), s.as_bytes().to_vec())).collect(),
    ).unwrap();
    let _ = analyze_and_lower_for(&mut app, BuildTarget::Rust);
    let parent = &article(&app).name;
    let child = &app.models.iter().find(|m| m.name.0.as_str() == "Note").unwrap().name;
    // The ordinary id column is valid only when explicitly selected.
    assert!(join_path(&app, parent, "notes").is_none());
    assert!(join_path(&app, child, "article").is_none());
    assert_eq!(join_path(&app, parent, "by_id").unwrap()[0].owner_key.as_str(), "id");
    assert_eq!(join_path(&app, child, "by_id").unwrap()[0].target_key.as_str(), "id");
}

#[test]
fn association_paths_and_outer_projection_types_come_from_the_schema() {
    use roundhouse::{expr::Literal, lower::relation_api::join_path};
    let files = [
        ("db/schema.rb", r#"ActiveRecord::Schema[8.1].define(version: 1) do
            create_table "articles" do |t|
              t.string "name"
            end
            create_table "notes" do |t|
              t.integer "article_id", null: false
              t.boolean "flagged", null: false
            end
            create_table "replies" do |t|
              t.integer "note_id"
            end
        end"#),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base; self.abstract_class = true; end"),
        ("app/models/note.rb", "class Note < ApplicationRecord; belongs_to :article; has_many :replies; end"),
        ("app/models/reply.rb", "class Reply < ApplicationRecord; belongs_to :note; end"),
        ("app/models/article.rb", r#"
          class Article < ApplicationRecord
            has_many :notes
            has_many :replies, through: :notes
            has_many :bad_notes, class_name: "Note", foreign_key: :missing_id
            has_many :flagged_notes, -> { where(flagged: true) }, class_name: "Note"
            def absent_notes; Article.where.missing(:notes).order(:id).ids; end
            def present_notes; Article.where.associated(:notes).order(:id).ids; end
            def wrong_table; Article.where.associated(:replies).ids; end
            def dynamic_table(name); Article.where.missing(name).ids; end
            def direct; Article.joins(:notes).order(:id).pluck(notes: :article_id); end
            def outer; Article.left_joins(:notes).order(:id).pluck(notes: [:article_id], articles: [:name, :id]); end
            def mixed(key); Article.left_outer_joins(:notes).where(notes: {id: key}).order(:id).pluck(notes: [:id], articles: [:id]); end
            def nested; Article.left_joins(notes: :replies).order(:id).pluck(replies: :id); end
            def through; Article.joins(:replies).pluck(replies: :id); end
            def lazy
              rows = Article.left_joins(:notes)
              rows.order(:id).pluck(notes: :id)
            end
            def rebound(flag)
              rows = Article.left_joins(:notes)
              rows = Article.all if flag
              rows.pluck(notes: :id)
            end
            def filtered
              rows = Article.joins(:notes)
              rows.where(notes: {flagged: true}).pluck(:id)
            end
            def negative; Article.left_joins(:notes).where.not(notes: {id: nil}).pluck(:id); end
            def wrong_predicate; Article.left_joins(:notes).where(replies: {id: 1}).pluck(:id); end
            def unknown_key; Article.joins(:notes).where(notes: {missing: true}).pluck(:id); end
            def assigned
              rows = Article.left_joins(:notes)
              values = rows.pluck(notes: :id)
              values
            end
            def conflicting_local
              rows = Article.joins(:notes)
              rows = rows.joins(:other_notes)
              rows.pluck(notes: :id)
            end
            def partial_local
              rows = Article.joins(:notes)
              rows = rows.left_joins(:notes)
              rows.pluck(notes: :id)
            end
            def stale
              rows = Article.left_joins(:notes)
              unrelated = 1
              values = rows.pluck(notes: :id)
              values
            end
            def shared_prefix; Article.joins(:notes).joins(:replies).pluck(notes: :id); end
            def repeated; Article.left_joins(:notes).joins(:notes).pluck(notes: :id); end
            def reversed; Article.joins(:notes).left_joins(:notes).pluck(notes: :id); end
            def partial_or
              Article.joins(:notes).or(Article.joins(:notes)).left_joins(:notes).pluck(notes: :id)
            end
            def conflicting_or
              Article.joins(:notes).or(Article.joins(:notes)).where("articles.id = ?", 1).joins(:other_notes).pluck(notes: :id)
            end
            def root_or
              Article.joins(:notes).or(Article.joins(:notes)).pluck(:id)
            end
            def presence; Article.where.associated(:notes).pluck(notes: :id); end
            def absent; Article.where.missing(:notes).pluck(notes: :id); end
            def explicit_helper; ActiveSupport.pluck(Article.where.associated(:notes), :id); end
            def reused; Article.left_joins(:notes).where.associated(:notes).pluck(notes: :id); end
            def converted; Article.left_joins(:notes).pluck(notes: :flagged); end
            has_many :other_notes, class_name: "Note", foreign_key: :id
            def ambiguous; Article.joins(:notes).joins(:other_notes).pluck(notes: :id); end
            def foreign; Article.joins(:notes).pluck(replies: :id); end
            def missing; Article.joins(:notes).pluck(notes: :absent); end
            def dynamic(key); Article.joins(:notes).pluck(notes: key); end
            def no_fields; Article.joins(:notes).pluck(notes: []); end
            def unknown; Article.joins(:absent).pluck(:id); end
            def incomplete; Article.joins(notes: :absent).pluck(:id); end
            def raw; Article.joins("notes").pluck(:id); end
            def bad_key; Article.joins(:bad_notes).pluck(:id); end
            def scoped; Article.joins(:flagged_notes).pluck(:id); end
          end
        "#),
    ];
    let mut app = ingest_app_from_tree(
        files.into_iter().map(|(p, s)| (p.into(), s.as_bytes().to_vec())).collect(),
    ).unwrap();
    let _ = analyze_and_lower_for(&mut app, BuildTarget::Rust);
    let api = api();
    let owner = &article(&app).name;
    let lower = |name| api.lower_method(&app, owner, method(&app, name));
    for path in ["notes.replies", "replies"] {
        let edges = join_path(&app, owner, path).unwrap();
        assert_eq!(edges.iter().map(|e| (e.owner.table.0.as_str(), e.owner_key.as_str(),
            e.target.table.0.as_str(), e.target_key.as_str())).collect::<Vec<_>>(),
            [("articles", "id", "notes", "article_id"), ("notes", "id", "replies", "note_id")]);
    }
    for (name, binding) in [("absent_notes", "where_missing"), ("present_notes", "where_associated")] {
        let read = lower(name).unwrap();
        let receiver = send(send(send(&read.body, "ids", "Array[Integer]"), "order", ROWS), binding, ROWS);
        assert!(matches!(&*receiver.node, N::Const { .. }));
    }
    assert_eq!(lower("wrong_table").unwrap_err().as_str(), "associated");
    assert_eq!(lower("dynamic_table").unwrap_err().as_str(), "missing");
    send(&lower("direct").unwrap().body, "pluck", "Array[Integer]");
    send(&lower("through").unwrap().body, "pluck", "Array[Integer]");
    let nested = lower("nested").unwrap();
    let join = send(send(&nested.body, "pluck", "Array[Integer?]"), "order", ROWS);
    let N::Send { args, .. } = &*join.node else { panic!() };
    assert!(matches!(&*args[0].node, N::Lit { value: Literal::Sym { value } } if value.as_str() == "notes.replies"));
    for (name, columns, types) in [
        ("outer", vec!["notes.article_id", "articles.name", "articles.id"], vec!["Integer?", "String?", "Integer"]),
        ("mixed", vec!["notes.id", "articles.id"], vec!["Integer?", "Integer"]),
    ] {
        let e = lower(name).unwrap().body;
        let Ty::Array { elem } = e.ty.unwrap() else { panic!() };
        let Ty::Tuple { elems } = &*elem else { panic!() };
        assert_eq!(elems.iter().map(print_ty).collect::<Vec<_>>(), types);
        let N::Send { args, .. } = &*e.node else { panic!() };
        assert_eq!(args.iter().map(|a| match &*a.node {
            N::Lit { value: Literal::Sym { value } } => value.as_str(),
            _ => panic!(),
        }).collect::<Vec<_>>(), columns);
    }
    let lazy = lower("lazy").unwrap();
    let N::Seq { exprs } = &*lazy.body.node else { panic!() };
    let rows = send(send(&exprs[1], "pluck", "Array[Integer?]"), "order", ROWS);
    assert!(matches!(&*rows.node, N::Var { name, .. } if name.as_str() == "rows"));
    for (name, expected, key) in [
        ("filtered", "where", "notes.flagged"),
        ("negative", "where_not", "notes.id"),
    ] {
        let read = lower(name).unwrap();
        let tail = match &*read.body.node {
            N::Seq { exprs } => exprs.last().unwrap(),
            _ => &read.body,
        };
        let filtered = send(tail, "pluck", "Array[Integer]");
        send(filtered, expected, ROWS);
        let N::Send { args, .. } = &*filtered.node else { panic!() };
        let N::Hash { entries, .. } = &*args[0].node else { panic!() };
        assert_eq!(entries.len(), 1);
        assert!(matches!(&*entries[0].0.node, N::Lit { value: Literal::Sym { value } } if value.as_str() == key));
    }
    for name in ["wrong_predicate", "unknown_key"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "where", "{name}");
    }
    let explicit = lower("explicit_helper").unwrap();
    let N::Send { recv: Some(helper), args, .. } = &*explicit.body.node else { panic!() };
    assert!(matches!(&*helper.node, N::Const { path } if path[0].as_str() == "ActiveSupport"));
    assert_eq!(args.len(), 2);
    let assigned = lower("assigned").unwrap();
    let N::Seq { exprs } = &*assigned.body.node else { panic!() };
    let N::Assign { value, .. } = &*exprs[1].node else { panic!() };
    send(value, "pluck", "Array[Integer?]");
    for result in [&exprs[1], &exprs[2], &assigned.body] {
        assert_eq!(print_ty(result.ty.as_ref().unwrap()), "Array[Integer?]");
    }
    for name in ["conflicting_local", "partial_local", "partial_or", "conflicting_or"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "pluck", "{name}");
    }
    for name in ["shared_prefix", "repeated", "reversed", "presence", "root_or"] {
        send(&lower(name).unwrap().body, "pluck", "Array[Integer]");
    }
    for name in ["absent", "reused"] {
        send(&lower(name).unwrap().body, "pluck", "Array[Integer?]");
    }
    for name in ["foreign", "missing", "dynamic", "no_fields", "rebound", "ambiguous", "converted", "stale"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "pluck", "{name}");
    }
    for name in ["unknown", "incomplete", "raw", "bad_key", "scoped"] {
        assert_eq!(lower(name).unwrap_err().as_str(), "joins", "{name}");
    }

    // A qualified enum label cannot be compared directly to its stored integer.
    let mut coded = ingest_app_from_tree(files.into_iter().map(|(p, s)| {
        let source = s.replace("class Note < ApplicationRecord;",
            "class Note < ApplicationRecord; enum :article_id, { published: 1 };")
            .replace("notes: {flagged: true}", "notes: {article_id: 'published'}");
        (p.into(), source.into_bytes())
    }).collect()).unwrap();
    let _ = analyze_and_lower_for(&mut coded, BuildTarget::Rust);
    assert_eq!(api.lower_method(&coded, &article(&coded).name, method(&coded, "filtered"))
        .unwrap_err().as_str(), "where");

    // The same signature on an application method does not prove a SQL join.
    let mut overridden = ingest_app_from_tree(files.into_iter().map(|(p, s)| {
        let source = s.replace("class Article < ApplicationRecord",
            "class Article < ApplicationRecord; def self.joins(name); Article.all; end");
        (p.into(), source.into_bytes())
    }).collect()).unwrap();
    let _ = analyze_and_lower_for(&mut overridden, BuildTarget::Rust);
    assert_eq!(api.lower_method(&overridden, &article(&overridden).name, method(&overridden, "direct"))
        .unwrap_err().as_str(), "pluck");
}

#[test]
fn scalar_bulk_writes_preserve_the_relation_until_the_integer_terminal() {
    for call in [
        "update_all(group_id: 3, lol: false)",
        "update_all(group_id: nil)",
        "delete_all",
    ] {
        let app = analyze(
            &format!("def apply; Article.where(lol: true).{call}; end"),
            "",
        );
        let model = article(&app);
        let bound = api()
            .lower_method(&app, &model.name, method(&app, "apply"))
            .unwrap();
        let receiver = send(&bound.body, call.split('(').next().unwrap(), "Integer");
        send(receiver, "where", ROWS);
    }
}

#[test]
fn updates_reject_unknown_keys_and_values_outside_the_scalar_contract() {
    for arg in [
        "{}",
        "id: 3",
        "missing: 0",
        "lol: nil",
        "lol: 1",
        "group_id: true",
        "group_id: key",
        "group_id: [1]",
        "group_id: { nested: 1 }",
        "key => 1",
        r#""lol" => true"#,
        r#""lol = 1""#,
        "group_id: 1, group_id: 2",
    ] {
        let app = analyze(
            &format!("def apply(key); Article.where(lol: true).update_all({arg}); end"),
            "",
        );
        let owner = &article(&app).name;
        assert!(
            api()
                .lower_method(&app, owner, method(&app, "apply"))
                .is_err(),
            "{arg}"
        );
    }
}

#[test]
fn the_batch_proxy_cannot_escape_or_drop_its_options() {
    for call in ["update_all(group_id: 3)", "delete_all"] {
        let app = analyze(
            &format!("def apply; Article.where(lol: true).in_batches(of: 3).{call}; end"),
            "",
        );
        let model = article(&app);
        let bound = api()
            .lower_method(&app, &model.name, method(&app, "apply"))
            .unwrap();
        let receiver = send(&bound.body, call.split('(').next().unwrap(), "Integer");
        send(receiver, "in_batches", ROWS);
        let N::Send { args, .. } = &*receiver.node else {
            panic!()
        };
        assert!(matches!(
            &*args[0].node,
            N::Lit {
                value: roundhouse::expr::Literal::Int { value: 3 }
            }
        ));
    }
    for call in [
        "in_batches(of: 2)",
        "in_batches(of: 2).first",
        "in_batches.delete_all",
        "in_batches(of: 2).where(group_id: 1).delete_all",
        "limit(2).in_batches(of: 1).delete_all",
        "order(:id).in_batches(of: 1).delete_all",
        "or(Article.where(lol: false)).in_batches(of: 1).delete_all",
        "select(:id).in_batches(of: 1).update_all(lol: false)",
        "group(:group_id).in_batches(of: 1).delete_all",
        "in_batches(of: 0).delete_all",
        "in_batches(of: -1).delete_all",
        "in_batches(of: size).delete_all",
        "in_batches({of: 2}).delete_all",
        "in_batches(of: 2, order: :desc).delete_all",
        "in_batches(of: 2).update_all(id: 5)",
        "in_batches(of: 2) { |b| b.delete_all }",
    ] {
        let app = analyze(
            &format!("def apply(size); Article.where(lol: true).{call}; end"),
            "",
        );
        let owner = &article(&app).name;
        assert!(
            api()
                .lower_method(&app, owner, method(&app, "apply"))
                .is_err(),
            "{call}"
        );
    }
}

#[test]
fn batch_and_transaction_filters_must_start_with_a_framework_call() {
    for name in ["where", "where_not"] {
        let custom = format!("def self.{name}(conditions); Article.all.limit(1); end");
        for (local, parent) in [(custom.as_str(), ""), ("", custom.as_str())] {
            let app = analyze_app(
                &format!(r#"
                  {local}
                  def purge
                    Article.{name}(lol: true).in_batches(of: 2).delete_all
                  end
                  def chained
                    Article.{name}(lol: true).where(group_id: 1).in_batches(of: 2).delete_all
                  end
                  def apply
                    Article.transaction {{ Article.{name}(lol: true).update_all(group_id: 1) }}
                  end
                "#),
                "",
                "",
                parent,
            );
            let owner = &article(&app).name;
            let api = api();
            let lower = |method_name| api.lower_method(&app, owner, method(&app, method_name));
            for query in ["purge", "chained"] {
                assert_eq!(lower(query).unwrap_err().as_str(), "in_batches", "{name} in {query}");
            }
            let bound = lower("apply").unwrap();
            assert!(
                api.write_transaction(&app, owner, &bound.body).is_none(),
                "accepted {name} as a transaction filter"
            );
        }
    }

    let app = analyze(
        "def self.where_not(args); Article.all.limit(1); end
         def purge; Article.where(lol: true).in_batches(of: 2).delete_all; end",
        "",
    );
    let bound = api().lower_method(&app, &article(&app).name, method(&app, "purge")).unwrap();
    send(send(&bound.body, "delete_all", "Integer"), "in_batches", ROWS);
}

#[test]
fn transaction_candidates_keep_the_owner_order_and_explicit_rollback() {
    let api = api();
    for rollback in [false, true] {
        let last = if rollback {
            "raise ActiveRecord::Rollback"
        } else {
            ""
        };
        let app = analyze(
            &format!(
                r#"
            def apply
              Article.transaction do
                Article.where(group_id: 1).update_all(lol: false)
                Article.where(lol: false).where.not(id: 1).delete_all
                {last}
              end
              Article.order(:id).pluck(:id)
            end
        "#
            ),
            "",
        );
        let owner = &article(&app).name;
        let bound = api
            .lower_method(&app, owner, method(&app, "apply"))
            .unwrap();
        let N::Seq { exprs } = &*bound.body.node else {
            panic!()
        };
        let tx = api.write_transaction(&app, owner, &exprs[0]).unwrap();
        assert_eq!(tx.writes.len(), 2);
        assert_eq!(tx.rollback, rollback);
        send(send(&tx.writes[0], "update_all", "Integer"), "where", ROWS);
        send(
            send(&tx.writes[1], "delete_all", "Integer"),
            "where_not",
            ROWS,
        );
    }
}

#[test]
fn unsupported_transactions_are_not_partially_bound() {
    let api = api();
    let delete = "Article.where(group_id: 1).delete_all";
    for body in [
        format!("Article.transaction(requires_new: true) {{ {delete} }}"),
        format!("Article.transaction {{ |conn| {delete} }}"),
        format!("Article.transaction {{ {delete}; raise ArgumentError }}"),
        format!("Article.transaction {{ raise ActiveRecord::Rollback; {delete} }}"),
        format!("Article.transaction {{ {delete}; false }}"),
        format!("Article.transaction {{ Article.transaction {{ {delete} }}; {delete} }}"),
        format!("Article.transaction {{ {delete}; Article.where(lol: true).first }}"),
        "Article.transaction { Article.limit(1).where(lol: true).delete_all }".into(),
        "Article.transaction { raise ActiveRecord::Rollback }".into(),
    ] {
        let app = analyze(&format!("def apply; {body}; end"), "");
        let owner = &article(&app).name;
        if let Ok(bound) = api.lower_method(&app, owner, method(&app, "apply")) {
            assert!(
                api.write_transaction(&app, owner, &bound.body).is_none(),
                "{body}"
            );
        }
    }
    for parent in ["def self.transaction; end", ""] {
        let local = if parent.is_empty() {
            "def self.transaction; end"
        } else {
            ""
        };
        let app = analyze_app(
            &format!("{local}\ndef apply; Article.transaction {{ {delete} }}; end"),
            "",
            "",
            parent,
        );
        let owner = &article(&app).name;
        let bound = api
            .lower_method(&app, owner, method(&app, "apply"))
            .unwrap();
        assert!(api.write_transaction(&app, owner, &bound.body).is_none());
    }
}

#[test]
fn rooted_models_and_rollback_resolve_like_unqualified_constants() {
    for root in ["", "::"] {
        let app = analyze(
            &format!(
                "def apply; {root}Article.transaction {{ {root}Article.where(lol: true).delete_all; raise {root}ActiveRecord::Rollback }}; end
                 def remove; {root}Article.where(lol: true).in_batches(of: 3).delete_all; end"
            ),
            "",
        );
        let owner = &article(&app).name;
        let api = api();
        let bound = api
            .lower_method(&app, owner, method(&app, "apply"))
            .unwrap();
        let tx = api.write_transaction(&app, owner, &bound.body).unwrap();
        assert!(tx.rollback);
        assert_eq!(tx.writes.len(), 1);
        let batch = api
            .lower_method(&app, owner, method(&app, "remove"))
            .unwrap();
        send(
            send(&batch.body, "delete_all", "Integer"),
            "in_batches",
            ROWS,
        );
    }
}

#[test]
fn shadowed_rollback_or_raise_cannot_discard_writes() {
    for (local, parent) in [
        ("def self.raise(error); false; end", ""),
        ("", "def self.raise(error); false; end"),
        ("def raise(error); false; end", ""),
        (
            "module ActiveRecord; class Rollback < StandardError; end; end",
            "",
        ),
        ("module ActiveRecord; end", ""),
    ] {
        let app = analyze_app(
            &format!(
                "{local}\ndef apply; Article.transaction {{ Article.where(lol: true).delete_all; raise ActiveRecord::Rollback }}; end"
            ),
            "",
            "",
            parent,
        );
        let owner = &article(&app).name;
        let api = api();
        let bound = api
            .lower_method(&app, owner, method(&app, "apply"))
            .unwrap();
        assert!(
            api.write_transaction(&app, owner, &bound.body).is_none(),
            "{local} / {parent}"
        );
    }
}

#[test]
fn ordinary_batch_names_keep_their_own_keyword_arguments() {
    for (receiver, local, service) in [
        (
            "ArticleFilter",
            "",
            "class ArticleFilter; def self.in_batches(of:); new; end; def delete_all; 42; end; end",
        ),
        (
            "Article",
            "def self.in_batches(of:); ArticleFilter.new; end",
            "class ArticleFilter; def delete_all; 42; end; end",
        ),
    ] {
        let app = analyze(
            &format!("{local}\ndef apply; {receiver}.in_batches(of: 2).delete_all; end"),
            service,
        );
        let owner = &article(&app).name;
        let bound = api()
            .lower_method(&app, owner, method(&app, "apply"))
            .unwrap();
        let N::Send {
            recv: Some(proxy), ..
        } = &*bound.body.node
        else {
            panic!()
        };
        let N::Send { args, .. } = &*proxy.node else {
            panic!()
        };
        assert!(matches!(&*args[0].node, N::Hash { kwargs: true, .. }));
    }
}

#[test]
fn ordinary_batch_chains_visit_the_receiver_once() {
    // Re-probing each prefix would traverse the first receiver 2^24 times.
    let chain = ".in_batches(of: 2).delete_all".repeat(24);
    let app = analyze(
        &format!("def apply; ArticleFilter.new{chain}; end"),
        "class ArticleFilter; def in_batches(of:); self; end; def delete_all; self; end; end",
    );
    let original = method(&app, "apply");
    let lowered = api().lower_method(&app, &article(&app).name, original).unwrap();
    assert_eq!(lowered.body, original.body);
}

#[test]
fn explicit_rails_rollback_bypasses_a_local_namesake() {
    let app = analyze(
        r#"
          module ActiveRecord
            class Rollback < StandardError; end
          end
          def apply
            ::Article.transaction do
              ::Article.where(lol: true).delete_all
              raise ::ActiveRecord::Rollback
            end
          end
        "#,
        "",
    );
    let owner = &article(&app).name;
    let api = api();
    let bound = api
        .lower_method(&app, owner, method(&app, "apply"))
        .unwrap();
    let tx = api.write_transaction(&app, owner, &bound.body).unwrap();
    assert!(tx.rollback);
    assert_eq!(tx.writes.len(), 1);
}

#[test]
fn preload_preserves_owners_and_checks_the_entire_collection_path() {
    let files = [
        ("db/schema.rb", r#"ActiveRecord::Schema[8.1].define(version: 1) do
            create_table "articles" do |t|
              t.integer "category_id"
            end
            create_table "categories" do |t|
              t.string "label"
            end
            create_table "notes" do |t|
              t.integer "article_id"
              t.string "wrong_id"
            end
            create_table "replies" do |t|
              t.integer "note_id"
            end
        end"#),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base; self.abstract_class = true; end"),
        ("app/models/category.rb", "class Category < ApplicationRecord; end"),
        ("app/models/note.rb", "class Note < ApplicationRecord; belongs_to :article; has_many :replies; belongs_to :category, foreign_key: :id; end"),
        ("app/models/reply.rb", "class Reply < ApplicationRecord; belongs_to :note; end"),
        ("app/models/article.rb", r#"
          class Article < ApplicationRecord
            has_many :notes
            has_many :replies, through: :notes
            has_many :categories, through: :notes, source: :category
            belongs_to :category
            has_many :bad_notes, class_name: "Note", foreign_key: :missing_id
            has_many :other_notes, class_name: "Note", foreign_key: :wrong_id
            has_many :filtered, -> { where(id: 1) }, class_name: "Note"
            def direct; Article.preload(:notes).to_a; end
            def indirect; Article.includes(:replies).order(:id).to_a; end
            def dynamic(name); Article.preload(name).to_a; end
            def missing; Article.preload(:other).to_a; end
            def bad; Article.includes(:bad_notes).to_a; end
            def wrong_type; Article.preload(:other_notes).to_a; end
            def filtered; Article.includes(:filtered).to_a; end
            def singular; Article.preload(:category).to_a; end
            def reverse; Article.includes(:categories).to_a; end
            def nested; Article.preload(notes: :replies).to_a; end
            def multiple; Article.includes(:notes, :replies).to_a; end
          end
        "#),
    ];
    let mut app = ingest_app_from_tree(
        files.into_iter().map(|(p,s)| (p.into(),s.as_bytes().to_vec())).collect()
    ).unwrap();
    let _=analyze_and_lower_for(&mut app,BuildTarget::Rust);
    // A belongs_to with a foreign key named id is joinable, but it
    // cannot be loaded by a collection cache on the intermediate rows.
    let path = roundhouse::lower::relation_api::join_path(&app, &article(&app).name, "categories").unwrap();
    assert_eq!(path.len(), 2);
    assert_eq!(path[1].owner_key.as_str(), "id");
    assert_eq!(path[1].target_key.as_str(), "id");
    let api=api();
    let lower=|name|api.lower_method(&app,&article(&app).name,method(&app,name));
    send(send(&lower("direct").unwrap().body,"to_a","Array[Article]"),"preload",ROWS);
    send(send(send(&lower("indirect").unwrap().body,"to_a","Array[Article]"),"order",ROWS),"includes",ROWS);
    for name in ["dynamic","missing","bad","wrong_type","filtered","singular","reverse","nested","multiple"] {
        assert!(lower(name).is_err(),"admitted {name}");
    }
}
