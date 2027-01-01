//! Compile a closed, unscoped read. Only the model and the database
//! adapter are provided by the host. No application opts in implicitly.
use crate::{
    Ty,
    dialect::{LibraryClass, MethodDef},
    expr::{Expr, ExprNode as N, LValue, Literal},
    runtime_src::parse_library_with_rbs,
};

const SOURCE: &str = include_str!("../../runtime/ruby/active_record/relation.rb");
pub(crate) const CONTRACT: &str = include_str!("../../runtime/contracts/active_record.rbs");
pub const METHODS: &str = "
    initialize _start_lists spawn share_lists where where_args! add_condition
    substitute_binds bound_text push_where_cols own_wheres copy_string_list copy_bool_list copy_cols_list
    ordered_spawn unloaded_spawn order_sql! own_orders key_order column_order qualified_column_sql
    first first_row row_at one_row to_a load_records unload_records
    select_sql_with projected_sql append_ordered_window cte_prefix from_source
    quoted_table append_join_where rendered_joins append_group_having
";

#[path = "shared_relation/hash.rs"]
mod hash;
#[path = "shared_relation/write.rs"]
mod write;

use super::specialize::{Fact, Facts};

// Facts supplied by the closed read contract. RelationCalls rejects STI
// and scoped models. Validate the storage assumptions against the actual
// library before applying any of them, including in the standalone build.
const DEFAULTS: &[(&str, Fact)] = &[
    ("readonly", Fact::Bool(false)),
    ("select_sql", Fact::Nil),
    ("from", Fact::Nil),
    ("groups", Fact::EmptyList),
    ("inverse_owner", Fact::Nil),
    ("inverse_name", Fact::Nil),
    ("lock_clause", Fact::EmptyString),
    ("includes", Fact::EmptyList),
    ("annotations", Fact::EmptyList),
];

fn invariant(name: &str) -> Option<Fact> {
    DEFAULTS.iter().find(|(field, _)| *field == name).map(|(_, fact)| *fact)
}

// In the integer overload the result of sql_limit(n) is n itself.
fn integer_limit(e: &mut Expr, param: &crate::Symbol) {
    if let N::Send { recv, method, args, block: None, .. } = &*e.node
        && recv.as_ref().is_none_or(|r| matches!(&*r.node, N::SelfRef))
        && method.as_str() == "sql_limit"
        && let [n] = args.as_slice()
        && matches!(&*n.node, N::Var {name,..} if name == param)
    {
        *e = n.clone();
    } else {
        e.node.for_each_child_mut(&mut |c| integer_limit(c, param));
    }
}

fn input(e: &Expr) -> Option<Fact> {
    match &*e.node {
        N::Send { recv, method, args, block: None, .. }
            if method.as_str() == "block_given?"
                && args.is_empty()
                && recv.as_ref().is_none_or(|r| matches!(&*r.node, N::SelfRef)) =>
        {
            Some(Fact::Bool(false))
        }
        N::Ivar { name } => invariant(name.as_str()),
        N::Const { path }
            if matches!(path.as_slice(), [name]
            if matches!(name.as_str(), "Hash" | "Array" | "Set" | "Relation")) =>
        {
            Some(Fact::NonScalarClass)
        }
        N::Send { recv: Some(r), method, args, block: None, .. }
            if matches!(&*r.node, N::Ivar { name } if name.as_str() == "model")
                && method.as_str() == "_sti_type_names"
                && args.is_empty() =>
        {
            Some(Fact::EmptyList)
        }
        _ => None,
    }
}

fn visit(e: &Expr, f: &mut impl FnMut(&Expr)) {
    f(e);
    e.node.for_each_child(&mut |c| visit(c, f));
}

// These fields can change once the wider read contract is enabled.
const FIXED: &[(&str, Fact)] = &[
    ("null", Fact::Bool(false)),
    ("offset", Fact::Nil),
    ("distinct", Fact::Bool(false)),
];

fn fixed_field(name: &str) -> Option<Fact> {
    FIXED.iter().find(|(field, _)| *field == name).map(|(_, fact)| *fact)
}

fn fixed_read(e: &Expr) -> Option<Fact> {
    if let N::Ivar { name } = &*e.node {
        fixed_field(name.as_str()).or_else(|| input(e))
    } else {
        input(e)
    }
}

fn check_inputs(relation: &LibraryClass, window: bool) -> Result<(), String> {
    let invariant =
        |name: &str| invariant(name).or_else(|| if window { None } else { fixed_field(name) });
    let mut pending: std::collections::BTreeSet<_> =
        DEFAULTS.iter().map(|(name, _)| *name).collect();
    pending.insert("model");
    if !window {
        pending.extend(FIXED.iter().map(|(name, _)| *name));
    }
    let mut lists = false;
    for m in relation.methods() {
        let init = m.name.as_str() == "initialize";
        let mut writes = Vec::new();
        visit(&m.body, &mut |e| {
            let mut count = |t: &LValue| {
                if let LValue::Ivar { name } = t
                    && (name.as_str() == "model" || invariant(name.as_str()).is_some())
                {
                    writes.push(name.clone());
                }
            };
            match &*e.node {
                N::Assign { target, .. } | N::OpAssign { target, .. } => count(target),
                N::MultiAssign { targets, .. } => targets.iter().for_each(count),
                _ => {}
            }
        });
        if (init || m.name.as_str() == "_start_lists")
            && let N::Seq { exprs } = &*m.body.node
        {
            for (i, stmt) in exprs.iter().enumerate() {
                if init
                    && matches!(&*stmt.node, N::Send { recv: Some(r), method, args, block: None, .. }
                    if matches!(&*r.node, N::SelfRef) && method.as_str() == "_start_lists" && args.is_empty())
                {
                    lists = true;
                }
                let N::Assign { target: LValue::Ivar { name }, value } = &*stmt.node else {
                    continue;
                };
                let valid = match (invariant(name.as_str()), &*value.node) {
                    (Some(Fact::EmptyList), N::Array { elements, .. }) => {
                        !init && elements.is_empty()
                    }
                    (Some(Fact::EmptyString), N::Lit { value: Literal::Str { value } }) => {
                        init && value.is_empty()
                    }
                    (Some(Fact::Nil), N::Lit { value: Literal::Nil }) => init,
                    (Some(Fact::Bool(false)), N::Lit { value: Literal::Bool { value: false } }) => {
                        init
                    }
                    (None, N::Var { name: arg, .. }) if name.as_str() == "model" => {
                        init && i == 0 && m.params.first().is_some_and(|p| p.name == *arg)
                    }
                    _ => false,
                };
                if valid && pending.remove(name.as_str()) {
                    if let Some(pos) = writes.iter().position(|write| write == name) {
                        writes.swap_remove(pos);
                    }
                }
            }
        }
        if let Some(name) = writes.first() {
            return Err(format!("Relation#{}: unexpected write to specialized field @{name}", m.name));
        }
    }
    if !lists || !pending.is_empty() {
        return Err(format!("Relation: missing read defaults or _start_lists call: {pending:?}"));
    }
    Ok(())
}

fn specialize(m: &mut MethodDef) -> Result<(), String> {
    specialize_read(m, input)
}

fn specialize_read(m: &mut MethodDef, input: fn(&Expr) -> Option<Fact>) -> Result<(), String> {
    // Element type facts require a read-only list of positional binds.
    // Unknown calls, aliases and mutations could invalidate that contract.
    if m.name.as_str() == "substitute_binds" {
        let Some(binds) = m.params.get(1) else {
            return Err("missing positional binds".into());
        };
        let mut references = 0;
        let mut reads = 0;
        visit(&m.body, &mut |e| match &*e.node {
            N::Var { name, .. } if name == &binds.name => references += 1,
            N::Send { recv: Some(r), method, args, block: None, .. }
                if matches!(&*r.node, N::Var { name, .. } if name == &binds.name)
                    && matches!((method.as_str(), args.len()), ("[]", 1) | ("length", 0)) =>
            {
                reads += 1
            }
            _ => {}
        });
        if references != reads || super::params_permit::assigns_local(&m.body, &binds.name) {
            return Err("Relation#substitute_binds: expected read-only scalar binds".into());
        }
    }
    let mut facts = Facts::new(m, input);
    let mut removed = None;
    match m.name.as_str() {
        "distinct" => {
            // The public contract exposes only the no-argument call.
            // Substitute the Ruby default at the forwarding site. The
            // mutation still belongs to the original distinct! method.
            let [param] = m.params.as_slice() else {
                return Err("expected distinct(value = true)".into());
            };
            let Some(default) = &param.default else {
                return Err("missing distinct default".into());
            };
            let N::Send { method, args, block: None, .. } = &mut *m.body.node else {
                return Err("expected distinct to forward its argument".into());
            };
            if method.as_str() != "distinct!"
                || !matches!(&*default.node, N::Lit { value: Literal::Bool { .. } })
                || !matches!(args.as_slice(), [value] if matches!(&*value.node, N::Var {name,..} if *name == param.name))
            {
                return Err("unsupported distinct default or forwarding call".into());
            }
            args[0] = default.clone();
            removed = Some(param.name.clone());
            m.params.clear();
            if let Some(Ty::Fn(f)) = &mut m.signature {
                f.params.clear();
            }
        }
        "exists?" => {
            let [rest] = m.params.as_slice() else {
                return Err("expected exists?(*conditions)".into());
            };
            if !rest.rest {
                return Err("expected rest argument for exists?".into());
            }
            removed = Some(rest.name.clone());
            facts.bind(&rest.name, Fact::EmptyList);
            m.params.clear();
            if let Some(Ty::Fn(f)) = &mut m.signature {
                f.params.clear();
            }
        }
        "limit!" | "last_n" => {
            let name = &m.params[0].name;
            integer_limit(&mut m.body, name);
        }
        _ => {}
    }
    if m.name.as_str() == "initialize" {
        let Some(Ty::Fn(f)) = &mut m.signature else {
            return Err("untyped Relation#initialize".into());
        };
        let [model, flag] = m.params.as_slice() else {
            return Err("expected two Relation#initialize parameters".into());
        };
        if !matches!(&*f.params[0].ty,Ty::Class{id,..} if id.0.as_str()=="ActiveRecord::ModelDescriptor")
            || *f.params[1].ty != Ty::Bool
            || !matches!(f.params[1].kind, crate::ParamKind::Optional)
            || model.keyword
            || flag.keyword
            || flag.rest
            || flag.default.is_none()
        {
            return Err("expected Relation#initialize(ModelDescriptor, ?bool)".into());
        }
        facts.bind(&flag.name, Fact::Bool(false));
        removed = Some(flag.name.clone());
        m.params.truncate(1);
        f.params.truncate(1);
    }
    facts.fold_method(&mut m.body);
    // Empty annotation lists never invoke the block. The expression's
    // value is still observable in tail position.
    if let N::Seq { exprs } = &mut *m.body.node
        && let Some(tail) = exprs.pop()
    {
        exprs.retain(|stmt| {
            !matches!(&*stmt.node,
            N::Send { recv: Some(r), method, args, block: Some(block), .. }
                if input(r) == Some(Fact::EmptyList) && method.as_str() == "each" && args.is_empty()
                && matches!(&*block.node, N::Lambda { .. }))
        });
        exprs.push(tail);
    }
    if matches!(m.name.as_str(), "count_rows" | "probe_existence") {
        type_scalar_rows(&mut m.body, &mut None);
    }
    type_model_reads(&mut m.body, input);
    // A surviving read can indicate mutation, escape, a changed guard or
    // a widened argument type. Never emit a half-specialized method.
    let mut error = None;
    visit(&m.body, &mut |e| {
        let reason = match &*e.node {
            N::Var { name, .. } if Some(name) == removed.as_ref() => "use of a removed argument",
            N::Ivar { name } if input(e).is_some() => name.as_str(),
            N::Send { method, args, .. }
                if m.name.as_str() == "value_predicate"
                    && method.as_str() == "is_a?"
                    && matches!(args.as_slice(),[class] if matches!(&*class.node,N::Const{path} if matches!(path.as_slice(),[name] if name.as_str()=="Array"))) =>
            {
                return;
            }
            N::Send { method, .. }
                if method.as_str() == "mark_null!" && m.name.as_str() == "none!" =>
            {
                return;
            }
            N::Send { method, .. }
                if matches!(
                    method.as_str(),
                    "_sti_type_names"
                        | "is_a?"
                        | "where!"
                        | "current_scope_for"
                        | "copy_query_state_to"
                        | "apply_default_scope!"
                        | "mark_null!"
                ) =>
            {
                method.as_str()
            }
            _ => return,
        };
        error.get_or_insert_with(|| {
            format!("Relation#{}: cannot specialize {reason} for this read", m.name)
        });
    });
    if let Some(err) = error {
        return Err(err);
    }
    Ok(())
}

// Only count and the existence probe ask the host for named scalar
// rows. Their single result column is non-null and represented as text.
fn type_scalar_rows(e: &mut Expr, local: &mut Option<crate::Symbol>) {
    let rows = Ty::Array { elem: Ty::Hash { key: Ty::Str.into(), value: Ty::Str.into() }.into() };
    e.node.for_each_child_mut(&mut |c| type_scalar_rows(c, local));
    match &*e.node {
        N::Send { method, .. } if method.as_str() == "select_rows" => e.ty = Some(rows),
        N::Assign { target: LValue::Var { name, .. }, value }
            if value.ty.as_ref() == Some(&rows) =>
        {
            *local = Some(name.clone());
            e.ty = Some(rows);
        }
        N::Var { name, .. } if Some(name) == local.as_ref() => e.ty = Some(rows),
        N::Send { recv: Some(r), method, .. } if method.as_str() == "[]" => match &r.ty {
            Some(Ty::Array { elem }) => e.ty = Some((**elem).clone()),
            Some(Ty::Hash { value, .. }) => e.ty = Some((**value).clone()),
            _ => {}
        },
        _ => {}
    }
}

// The descriptor is provided by the embedding application.
fn type_model_reads(e: &mut Expr, input: fn(&Expr) -> Option<Fact>) {
    match &*e.node {
        N::Ivar { name } if name.as_str() == "distinct" => {
            if let Some(Fact::Bool(value)) = input(e) {
                *e = super::typing::lit_bool(value);
            } else {
                e.ty = Some(Ty::Bool);
            }
        }
        N::Ivar { name } if name.as_str() == "table" => e.ty = Some(Ty::Str),
        N::Send { method, .. } if matches!(method.as_str(), "_table_sql" | "_columns_sql" | "primary_key") => {
            e.ty = Some(Ty::Str)
        }
        _ => {}
    }
    e.node.for_each_child_mut(&mut |child| type_model_reads(child, input));
}

// Keep fields used by the surviving bodies. An initializer for unused
// storage may still have effects, so remove only inert defaults.
fn collect_reads(e: &Expr, fields: &mut std::collections::BTreeSet<String>) {
    if let N::Ivar { name } = &*e.node {
        fields.insert(name.as_str().to_owned());
    }
    e.node.for_each_child(&mut |child| collect_reads(child, fields));
}

fn unused_default(e: &Expr, fields: &std::collections::BTreeSet<String>) -> bool {
    let N::Assign { target: LValue::Ivar { name }, value } = &*e.node else {
        return false;
    };
    if fields.contains(name.as_str()) {
        return false;
    }
    match &*value.node {
        N::Lit { .. } | N::Ivar { .. } => true,
        N::Array { elements, .. } => elements.is_empty(),
        N::Hash { entries, .. } => entries.is_empty(),
        _ => false,
    }
}

pub(crate) fn prepare_hash() -> Result<LibraryClass, String> {
    let mut relation = prepare_library(SOURCE, Contract::HashRead)?;
    hash::extend(&mut relation, SOURCE)?;
    Ok(relation)
}

pub(crate) fn prepare_write() -> Result<LibraryClass, String> {
    let mut relation = prepare_library(SOURCE, Contract::Write)?;
    hash::extend(&mut relation, SOURCE)?;
    Ok(relation)
}

pub(crate) fn prepare() -> Result<crate::dialect::LibraryClass, String> {
    prepare_source(SOURCE)
}

fn prepare_source(source: &str) -> Result<LibraryClass, String> {
    prepare_library(source, Contract::Read)
}

const WINDOW: &str = "
    order_sql reorder_sql clear_ordering reordered! limit limit! offset offset! take second find_nth
    none none! mark_null! null_relation? pluck_projection_sql bounds_sql
    distinct distinct! distinct_count_columns key_sql
    last last_n loaded_tail reverse_order_term reverse_one_order_term
    count count_rows capped_limit windowed_count bound_count_sql exists? probe_existence bound_exists_sql
";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Contract {
    Read,
    HashRead,
    Write,
}

fn prepare_library(source: &str, contract: Contract) -> Result<LibraryClass, String> {
    let window = contract != Contract::Read;
    let extra = if window { WINDOW } else { "" };
    let writes = if contract == Contract::Write {
        write::METHODS
    } else {
        ""
    };
    let methods = format!("{METHODS} {extra} {writes}");
    let sig = format!(
        "{}\n{CONTRACT}\n{}",
        include_str!("../../runtime/ruby/active_record/relation.rbs"),
        include_str!("../../runtime/contracts/active_record_read.rbs")
    );
    let sig = if window {
        format!("{sig}\n{}", include_str!("../../runtime/contracts/active_record_window.rbs"))
    } else {
        sig
    };
    let sig = if contract == Contract::Write {
        format!(
            "{sig}\n{}",
            include_str!("../../runtime/contracts/active_record_write.rbs")
        )
    } else {
        sig
    };
    let mut relation =
        parse_library_with_rbs(source.as_bytes(), &sig, "runtime/ruby/active_record/relation.rb")?
            .into_iter()
            .find(|c| c.name.0.as_str() == "ActiveRecord::Relation")
            .ok_or("missing Relation")?;
    relation.retain_methods(|m| methods.split_whitespace().any(|k| k == m.name.as_str()));
    relation.retain_constants(|_| false);
    for name in methods.split_whitespace() {
        let mut definitions = relation.methods().filter(|m| m.name.as_str() == name);
        let Some(m) = definitions.next() else {
            return Err(format!("missing Relation#{name}"));
        };
        if definitions.next().is_some() || m.body.span.is_synthetic() {
            return Err(format!("expected a single source definition for Relation#{name}"));
        }
    }
    check_inputs(&relation, window)?;
    for m in relation.methods_mut() {
        if m.name.as_str() == "update_all" {
            write::prepare_update(m)?;
        } else {
            specialize_read(m, if window { input } else { fixed_read })?;
            if matches!(m.name.as_str(), "write_in_batches" | "key_list_condition") {
                write::string_facts(&mut m.body, &mut Default::default());
            }
        }
    }
    // An unused field can itself have been the last reader of another
    // default (for example the association seeds).
    loop {
        let mut changed = false;
        let mut fields = std::collections::BTreeSet::new();
        for m in relation.methods() {
            collect_reads(&m.body, &mut fields);
        }
        for m in relation.methods_mut() {
            if let N::Seq { exprs } = &mut *m.body.node {
                let discard_result =
                    matches!(m.name.as_str(), "initialize" | "_start_lists" | "unload_records");
                let result = if discard_result { None } else { exprs.pop() };
                let before = exprs.len();
                exprs.retain(|stmt| !unused_default(stmt, &fields));
                changed |= exprs.len() != before;
                exprs.extend(result);
            }
        }
        if !changed {
            break;
        }
    }
    Ok(relation)
}

#[cfg(test)]
mod tests;
