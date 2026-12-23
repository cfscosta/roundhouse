//! What a page asks of the records it reads, answered without building it again each time.
//!
//! A chain on an association (`room.messages.where(…)`) asks each row `has_attribute?` before it seats the owner on
//! it (`inverse_seating`), which reads the model's lists of columns. The shared model lowering writes a list in the
//! shape every target lowers, an Array built by the method that answers it: on a Ruby VM, two new Arrays per row.
//! A `belongs_to` preload reads each row's key with `record[:creator_id]`, whose `case name.to_s` copies the name.
//! A hydrated row's Dirty baseline is a copy of the Hash `attributes` has just built for it.
//!
//! CRuby and JRuby trees only, last of the model passes: the strict targets and Spinel keep the shared shape.

use crate::det::HashSet;
use crate::dialect::{LibraryClass, MethodDef, MethodReceiver};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{ClassId, Symbol};
use crate::ty::Ty;

/// The class-level lists of column names a record's reads consult.
const NAME_LISTS: [&str; 2] = ["schema_columns", "schema_attribute_api_names"];

/// `library`: the app's modules and other classes, which may override what a model answers.
pub(super) fn apply(lcs: &mut [LibraryClass], library: &[LibraryClass]) {
    let builds_its_table = models_building_their_table(lcs, library);
    for lc in lcs.iter_mut() {
        let keeps_the_row = builds_its_table.contains(&lc.name);
        for method in &mut lc.methods {
            freeze_name_list(method);
            compare_a_symbol_by_its_name(method);
            if keeps_the_row && method.receiver == MethodReceiver::Class && matches!(method.name.as_str(), "from_row" | "from_stmt") {
                keep_the_row_attributes_built(&mut method.body);
            }
        }
    }
}

/// The models whose `attributes` is, for every row they hydrate, a new Hash that nothing else holds and that has no
/// Array in it: the snapshot `_note_hydrated` takes of it would be an equal Hash. A subclass's row comes from the
/// same factory, so an override there counts against its ancestors, and one in a module against every model. A
/// snapshot a class overrides is its descendants' too, whose own `attributes` does not replace it.
fn models_building_their_table(lcs: &[LibraryClass], library: &[LibraryClass]) -> HashSet<ClassId> {
    let is_table = |m: &MethodDef| m.receiver == MethodReceiver::Instance && m.name.as_str() == "attributes" && is_scalar_table(&m.body);
    let mut models: HashSet<ClassId> = lcs.iter().filter(|lc| lc.methods.iter().any(is_table)).map(|lc| lc.name.clone()).collect();
    let all = || lcs.iter().chain(library);
    let is_snapshot = |m: &MethodDef| {
        m.receiver == MethodReceiver::Instance && matches!(m.name.as_str(), "_attributes_snapshot" | "_typed_store_stored")
    };
    let parent_of = |id: &ClassId| all().find(|c| c.name == *id && c.parent.is_some()).and_then(|c| c.parent.clone());
    models.retain(|model| {
        let mut above = parent_of(model);
        for _ in 0..32 {
            let Some(id) = above else { break };
            if all().any(|c| c.name == id && c.methods.iter().any(is_snapshot)) {
                return false;
            }
            above = parent_of(&id);
        }
        true
    });
    for lc in all() {
        let overrides = |m: &MethodDef| {
            m.receiver == MethodReceiver::Instance
                && match m.name.as_str() {
                    "attributes" => !is_scalar_table(&m.body),
                    "_attributes_snapshot" | "_typed_store_stored" => true,
                    _ => false,
                }
        };
        if !lc.methods.iter().any(overrides) && !lc.unknown_calls.iter().any(names_attributes) {
            continue;
        }
        if lc.is_module {
            return HashSet::default();
        }
        let mut at = Some(lc.name.clone());
        for _ in 0..32 {
            let Some(id) = at else { break };
            models.remove(&id);
            at = parent_of(&id);
        }
    }
    models
}

/// Whether a call the class body runs names `attributes`, as one that defines it does: `define_method(:attributes)`,
/// `alias_method :attributes, :seen`, `class_eval "def attributes …"`.
fn names_attributes(call: &Expr) -> bool {
    let mut named = match &*call.node {
        ExprNode::Lit { value: Literal::Sym { value } } => value.as_str() == "attributes",
        ExprNode::Lit { value: Literal::Str { value } } => value.contains("attributes"),
        _ => false,
    };
    call.node.for_each_child(&mut |child| named |= names_attributes(child));
    named
}

/// `{ "id" => @id, "title" => @title }`, every value of a type that is no Array, or an enum's label
/// (`ActiveRecord.enum_label(…)`, a String or nil whose type the constants' lowering drops).
fn is_scalar_table(body: &Expr) -> bool {
    fn is_scalar(ty: &Ty) -> bool {
        match ty {
            Ty::Union { variants } => variants.iter().all(is_scalar),
            ty => ty.is_scalar() || matches!(ty, Ty::Time | Ty::Nil),
        }
    }
    let is_label = |value: &Expr| {
        matches!(&*value.node, ExprNode::Send { recv: Some(recv), method, .. }
            if matches!(method.as_str(), "enum_label" | "enum_label_str")
                && matches!(&*recv.node, ExprNode::Const { path } if path.len() == 1 && path[0].as_str() == "ActiveRecord"))
    };
    let ExprNode::Hash { entries, kwargs: false } = &*body.node else { return false };
    entries.iter().all(|(_, value)| value.ty.as_ref().is_some_and(is_scalar) || is_label(value))
}

/// `instance._note_hydrated` -> `instance._note_hydrated_as(instance.attributes)`.
fn keep_the_row_attributes_built(e: &mut Expr) {
    if let ExprNode::Send { recv: Some(recv), method, args, block: None, parenthesized } = &mut *e.node
        && method.as_str() == "_note_hydrated"
        && args.is_empty()
    {
        let attributes = Symbol::from("attributes");
        let row = ExprNode::Send { recv: Some(recv.clone()), method: attributes, args: vec![], block: None, parenthesized: false };
        *method = Symbol::from("_note_hydrated_as");
        args.push(Expr::new(e.span, row));
        *parenthesized = true;
        return;
    }
    e.node.for_each_child_mut(&mut keep_the_row_attributes_built);
}

/// `[:id, :title]` -> `[:id, :title].freeze`: a literal of names frozen where it is written is one Array on CRuby,
/// made when the method is compiled. Only a body that is nothing but a list of names, so a method that computes
/// its answer keeps computing it.
fn freeze_name_list(method: &mut MethodDef) {
    if method.receiver != MethodReceiver::Class || !NAME_LISTS.contains(&method.name.as_str()) {
        return;
    }
    let ExprNode::Array { elements, .. } = &*method.body.node else { return };
    if !elements.iter().all(|e| matches!(&*e.node, ExprNode::Lit { value: Literal::Sym { .. } })) {
        return;
    }
    let list = method.body.clone();
    let freeze = Symbol::from("freeze");
    let frozen = ExprNode::Send { recv: Some(list.clone()), method: freeze, args: vec![], block: None, parenthesized: false };
    method.body = Expr { node: Box::new(frozen), ..list };
}

/// `name = name.name if name.is_a?(::Symbol)` before the `case name.to_s` of a model's `[]`: `Symbol#name` is the
/// Symbol's own frozen String, where `to_s` copies it, and `to_s` of a String is that String. Only where nothing
/// else in the method reads the name, as an app's own `[]` may.
fn compare_a_symbol_by_its_name(method: &mut MethodDef) {
    if method.receiver != MethodReceiver::Instance || method.name.as_str() != "[]" {
        return;
    }
    let [param] = method.params.as_slice() else { return };
    let name = param.name.as_str();
    let ExprNode::Case { scrutinee, .. } = &*method.body.node else { return };
    let ExprNode::Send { recv: Some(recv), method: called, args, block: None, .. } = &*scrutinee.node else { return };
    let compares_name = matches!(&*recv.node, ExprNode::Var { name: read, .. } if read.as_str() == name)
        && called.as_str() == "to_s"
        && args.is_empty();
    if !compares_name || uses(&method.body, name) != 1 {
        return;
    }
    let take_name = format!("def key({name})\n  {name} = {name}.name if {name}.is_a?(::Symbol)\nend\n");
    let mut parsed = crate::runtime_src::parse_methods(&take_name).expect("record_reads: generated source parses");
    let case = method.body.clone();
    method.body = Expr::new(case.span, ExprNode::Seq { exprs: vec![parsed.remove(0).body, case] });
}

/// Whether `e` is `@__selected_aliases[<name>.to_s]`, the synthesized fallback lookup in `synth_index_read`.
/// Passing `name.name` (frozen) there reads the same Hash key without exposing or mutating the key.
fn is_selected_alias_lookup(e: &Expr, name: &str) -> bool {
    let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*e.node else {
        return false;
    };
    if method.as_str() != "[]"
        || !matches!(&*recv.node, ExprNode::Ivar { name: iv } if iv.as_str() == "__selected_aliases")
    {
        return false;
    }
    matches!(
        args.as_slice(),
        [arg] if matches!(
            &*arg.node,
            ExprNode::Send { recv: Some(r), method: m, args: a, block: None, .. }
            if m.as_str() == "to_s" && a.is_empty() && matches!(&*r.node, ExprNode::Var { name: v, .. } if v.as_str() == name)
        )
    )
}

/// How many times `e` reads the parameter `name`, or passes it on through a bare `super`.
fn uses(e: &Expr, name: &str) -> usize {
    if is_selected_alias_lookup(e, name) {
        return 0;
    }
    let mut count = match &*e.node {
        ExprNode::Var { name: read, .. } => usize::from(read.as_str() == name),
        ExprNode::Super { .. } => 1,
        _ => 0,
    };
    e.node.for_each_child(&mut |child| count += uses(child, name));
    count
}
