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
#[path = "shared_relation/copies.rs"]
mod copies;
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
    ("inverse_owner", Fact::Nil),
    ("inverse_name", Fact::Nil),
    ("whole_list", Fact::Nil),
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
        N::Ivar { name } if name.as_str() == "distinct" => Some(Fact::Boolean),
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
    ("groups", Fact::EmptyList),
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

fn own_call<'a>(e: &'a Expr, name: &str) -> Option<&'a [Expr]> {
    match &*e.node {
        N::Send { recv, method, args, block: None, .. } if method.as_str() == name
            && recv.as_ref().is_none_or(|r| matches!(&*r.node, N::SelfRef)) => Some(args),
        _ => None,
    }
}

fn local(e: &Expr, var: &crate::Symbol) -> bool {
    matches!(&*e.node, N::Var { name, .. } if name == var)
}

fn local_call(e: &Expr, var: &crate::Symbol, message: &str) -> bool {
    matches!(&*e.node, N::Send { recv: Some(r), method, args, block: None, .. }
        if local(r, var) && method.as_str() == message && args.is_empty())
}

fn empty_specs_guard(e: &Expr, var: &crate::Symbol) -> bool {
    matches!(&*e.node, N::If { cond, then_branch, else_branch }
        if local_call(cond, var, "empty?")
        && matches!(own_call(then_branch, "raise"), Some([kind, msg])
            if matches!(&*kind.node, N::Const { path } if matches!(path.as_slice(), [name] if name.as_str()=="ArgumentError"))
            && matches!(&*msg.node, N::Lit { value: Literal::Str { .. } }))
        && matches!(&*else_branch.node, N::Lit { value: Literal::Nil }))
}

fn reselection(m: &MethodDef) -> bool {
    let [p] = m.params.as_slice() else { return false };
    if p.default.is_some() || p.keyword || p.forwarding || super::params_permit::assigns_local(&m.body, &p.name) {
        return false;
    }
    let N::Seq { exprs } = &*m.body.node else { return false };
    match exprs.as_slice() {
        [guard, tail] if m.name.as_str() == "reselect" && p.rest && empty_specs_guard(guard, &p.name) =>
            matches!(&*tail.node, N::Send { recv: Some(r), method, args, block: None, .. }
                if method.as_str() == "select_specs!" && own_call(r, "spawn") == Some(&[])
                && matches!(args.as_slice(), [spec] if local(spec, &p.name))),
        [unload, assign, tail] if m.name.as_str() == "select_specs!" && !p.rest =>
            own_call(unload, "unload_records") == Some(&[])
            && matches!(&*assign.node, N::Assign { target: LValue::Ivar { name }, value }
                if name.as_str() == "select_sql" && matches!(own_call(value, "format_select_specs"),
                    Some([spec]) if local(spec, &p.name)))
            && matches!(&*tail.node, N::SelfRef),
        _ => false,
    }
}

fn check_inputs(relation: &LibraryClass, window: bool, collections: bool) -> Result<(), String> {
    let invariant = |name: &str| {
        if collections && name == "includes" {
            return None;
        }
        invariant(name).or_else(|| if window { None } else { fixed_field(name) })
    };
    let mut pending: std::collections::BTreeSet<_> =
        DEFAULTS.iter().map(|(name, _)| *name).collect();
    if collections {
        pending.remove("includes");
    }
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
        if window && matches!(m.name.as_str(), "reselect" | "select_specs!") {
            if !reselection(m) {
                return Err(format!("Relation#{}: invalid @select_sql assignment", m.name));
            }
            if matches!(writes.as_slice(), [name] if name.as_str() == "select_sql") && m.name.as_str() == "select_specs!" {
                writes.clear();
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

fn selected_input(e: &Expr) -> Option<Fact> {
    if matches!(&*e.node,N::Ivar {name} if name.as_str()=="select_sql") { None } else { input(e) }
}
fn integer_input(e: &Expr) -> Option<Fact> {
    match &*e.node {
        N::Ivar { name } if name.as_str()=="null" => Some(Fact::Boolean),
        N::Ivar { name } if matches!(name.as_str(), "groups" | "havings") => Some(Fact::EmptyList),
        N::Send { recv: Some(r), method, args, block: None, .. }
            if matches!(&*r.node, N::Ivar { name } if name.as_str()=="model") && args.is_empty() =>
            match method.as_str() {
                "schema_columns" => Some(Fact::IdentifierSet(true)),
                "schema_boolean_columns" | "schema_time_columns" | "schema_date_columns"
                    | "schema_decimal_columns" => Some(Fact::IdentifierSet(false)),
                _ => input(e),
            },
        _ => input(e),
    }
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
    if matches!(m.name.as_str(), "group_parts!" | "format_select_specs") {
        super::specialize::fold_symbol_iteration(m);
    }
    let mut facts = Facts::new(m, input);
    if matches!(m.name.as_str(), "extreme" | "extreme_cast_column" | "cast_schema_value") {
        let i = usize::from(m.name.as_str() == "cast_schema_value");
        let Some(p) = m.params.get(i) else { return Err("missing aggregate column".into()) };
        if p.default.is_some() || p.rest || p.keyword || p.forwarding
            || super::params_permit::assigns_local(&m.body, &p.name)
        {
            return Err(format!("Relation#{}: expected unchanged aggregate column", m.name));
        }
        facts.bind(&p.name, Fact::Identifier);
    }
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
        fn nil_only(stmt: &Expr) -> bool {
            match &*stmt.node {
                N::Seq {exprs} => exprs.iter().all(nil_only),
                N::Lit {value:Literal::Nil} => true,
                _ => false,
            }
        }
        exprs.retain(|stmt| {
            !nil_only(stmt) && !matches!(&*stmt.node,
            N::Send { recv: Some(r), method, args, block: Some(block), .. }
                if input(r) == Some(Fact::EmptyList) && method.as_str() == "each" && args.is_empty()
                && matches!(&*block.node, N::Lambda { .. }))
        });
        exprs.push(tail);
    }
    if matches!(m.name.as_str(), "count_rows" | "probe_existence" | "sum_integer") {
        type_scalar_rows(&mut m.body, &mut None);
    }
    if m.name.as_str() == "aggregate_column" {
        // The adapter quotes a column into a String, including when
        // assigned to a local before interpolating it into the result.
        let N::Seq { exprs } = &mut *m.body.node else { return Err("expected aggregate body".into()) };
        let [assign, result] = exprs.as_mut_slice() else { return Err("expected aggregate projection".into()) };
        let N::Assign { target: LValue::Var { name, .. }, value } = &mut *assign.node else {
            return Err("expected quoted column".into());
        };
        if !matches!(&*value.node, N::Send { method, .. } if method.as_str() == "quote_column_name")
            || super::params_permit::assigns_local(result, name)
        {
            return Err("expected a single quoted column".into());
        }
        value.ty = Some(Ty::Str);
        assign.ty = Some(Ty::Str);
        fn quoted(e: &mut Expr, local: &crate::Symbol) {
            if matches!(&*e.node,N::Var{name,..} if name==local) {
                e.ty = Some(Ty::Str);
            }
            e.node.for_each_child_mut(&mut |c| quoted(c, local));
        }
        quoted(result, name);
    }
    if m.name.as_str() == "extreme" {
        nullable_rows(&mut m.body)?;
    }
    type_model_reads(&mut m.body, input);
    // A surviving read can indicate mutation, escape, a changed guard or
    // a widened argument type. Never emit a half-specialized method.
    let mut error = None;
    visit(&m.body, &mut |e| {
        let reason = match &*e.node {
            N::Var { name, .. } if Some(name) == removed.as_ref() => "use of a removed argument",
            N::Ivar { name } if input(e).is_some_and(|f| f != Fact::Boolean) => name.as_str(),
            N::Send { method, .. } if (method.as_str() == "select_specs!" && m.name.as_str() != "reselect")
                || (method.as_str() == "reselect" && m.name.as_str() != "extreme")
                || (matches!(m.name.as_str(), "extreme" | "extreme_cast_column" | "cast_schema_value")
                    && matches!(method.as_str(), "include?" | "grouped_extreme")) => method.as_str(),
            N::Send { method, args, .. }
                if matches!(m.name.as_str(), "value_predicate" | "hash_has_empty_in?")
                    && method.as_str() == "is_a?"
                    && matches!(args.as_slice(),[class] if matches!(&*class.node,N::Const{path} if matches!(path.as_slice(),[name] if name.as_str()=="Array"))) =>
            {
                return;
            }
            N::Send { method, .. }
                if method.as_str() == "mark_null!" && matches!(m.name.as_str(), "none!" | "add_hash_condition" | "add_subquery_condition") =>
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

// Only refine a single nullable integer result after the Ruby empty-row
// guard. Keep these facts local to this straight-line read.
fn nullable_rows(body: &mut Expr) -> Result<(), String> {
    let err = "Relation#extreme: expected guarded integer projection";
    let N::Seq { exprs } = &mut *body.node else { return Err(err.into()) };
    let [.., scope, clear, read, guard, extract, cast, tail] = exprs.as_mut_slice() else { return Err(err.into()) };
    let N::Assign { target: LValue::Var { name: scoped, .. }, value: projection } = &mut *scope.node else { return Err(err.into()) };
    if !local_call(clear, scoped, "clear_ordering") {
        return Err(err.into());
    }
    if !matches!(own_call(projection, "reselect"), Some([arg]) if matches!(&*arg.node, N::Var { .. })) {
        return Err(err.into());
    }
    if let N::Send { args, .. } = &mut *projection.node {
        let elements = std::mem::take(args);
        args.push(super::typing::with_ty(Expr::new(projection.span, N::Array { elements, style:crate::expr::ArrayStyle::Brackets }),
            Ty::Array { elem: Ty::Str.into() }));
    }
    let N::Assign { target: LValue::Var { name, .. }, value } = &mut *read.node else { return Err(err.into()) };
    let N::Send { recv:Some(adapter), method, args, block: None, .. } = &mut *value.node else { return Err(err.into()) };
    if method.as_str() != "select_rows"
        || !matches!(args.as_slice(), [sql] if local_call(sql, scoped, "bound_sql"))
        || !matches!(&*adapter.node, N::Send { recv:Some(r), method, args, block:None, .. }
            if method.as_str()=="adapter" && args.is_empty() && matches!(&*r.node, N::Const{path} if matches!(path.as_slice(), [n] if n.as_str()=="ActiveRecord")))
    {
        return Err(err.into());
    }
    let cell = Ty::Union { variants: vec![Ty::Int, Ty::Nil].into() };
    let row = Ty::Hash { key: Ty::Str.into(), value: cell.clone().into() };
    let rows = Ty::Array { elem: row.clone().into() };
    *method = "select_integer_rows".into();
    value.ty = Some(rows.clone());
    read.ty = Some(rows.clone());
    fn zero(e: &Expr) -> bool { matches!(&*e.node, N::Lit { value: Literal::Int { value: 0 } }) }
    let N::If { cond, then_branch, else_branch } = &mut *guard.node else { return Err(err.into()) };
    if let N::Send {recv:Some(len), method, args, block:None, ..} = &mut *cond.node
        && method.as_str()=="==" && matches!(args.as_slice(), [v] if zero(v))
        && let N::Send {recv:Some(r),method,args,block:None,..} = &mut *len.node
        && method.as_str()=="length" && args.is_empty() && local(r, name)
        && matches!(&*then_branch.node, N::Return {value} if matches!(&*value.node,N::Lit{value:Literal::Nil}))
    {
        if !matches!(&*else_branch.node, N::Lit { value: Literal::Nil }) { return Err(err.into()); }
        r.ty = Some(rows.clone());
    } else { return Err(err.into()); }
    let N::Assign { target:LValue::Var {name:result,..}, value:field } = &mut *extract.node else { return Err(err.into()) };
    if let N::Send {recv:Some(index), method, args, block:None, ..} = &mut *field.node
        && method.as_str()=="[]" && matches!(args.as_slice(), [v] if matches!(&*v.node,N::Lit{value:Literal::Str{value}} if value=="value"))
        && let N::Send {recv:Some(r),method,args,block:None,..} = &mut *index.node
        && method.as_str()=="[]" && matches!(args.as_slice(), [i] if zero(i)) && local(r, name)
    {
        r.ty = Some(rows);
        index.ty = Some(row);
        field.ty = Some(cell.clone());
        extract.ty = Some(cell.clone());
    } else { return Err(err.into()); }
    let N::Assign { target: LValue::Var {name: column, ..}, value: lookup } = &*cast.node else { return Err(err.into()) };
    let N::If {cond, then_branch, else_branch} = &mut *tail.node else { return Err(err.into()) };
    if column != result && matches!(own_call(lookup, "extreme_cast_column"), Some([raw])
            if matches!(&*raw.node, N::Var { .. }) && !local(raw, result))
        && local_call(cond, column, "nil?") && local(then_branch, result)
        && matches!(own_call(else_branch, "cast_schema_value"), Some([_, arg]) if local(arg, column))
        && let N::Send {args, ..} = &mut *else_branch.node
        && let [decode, _] = args.as_mut_slice()
        && let N::Send {recv:Some(model),method,args,block:None,..} = &mut *decode.node
        && matches!(&*model.node,N::Ivar{name} if name.as_str()=="model")
        && method.as_str()=="decode_plucked" && let [key, v] = args.as_mut_slice() && local(key, column) && local(v,result)
    {
        then_branch.ty = Some(cell.clone());
        v.ty = Some(cell.clone());
        decode.ty = Some(cell);
        Ok(())
    } else { Err(err.into()) }
}

// The SQLite adapter represents scalar row values as text. A null sum
// converts to zero via the Ruby to_i call.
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
        N::Ivar { name } if name.as_str() == "joins" => e.ty = Some(Ty::Array { elem: Ty::Str.into() }),
        N::Send { recv: Some(model), method, args, block: None, .. }
            if method.as_str() == "_join_tail" && args.len() == 1
                && matches!(&*model.node, N::Ivar { name } if name.as_str() == "model") =>
        {
            e.ty = Some(Ty::Union { variants: vec![Ty::Str, Ty::Nil].into() });
        }
        N::Send { recv: Some(model), method, args, block: None, .. }
            if method.as_str() == "schema_columns" && args.is_empty()
                && matches!(&*model.node, N::Ivar { name } if name.as_str() == "model") =>
        {
            e.ty = Some(Ty::Array { elem: Ty::Sym.into() });
        }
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

// A single projection is consumed only as a predicate operand. Keep the
// projected relation internal so callers cannot hydrate it as a full row.
// The other format_select_specs instance takes strings for extrema.
fn projected_methods(relation: &mut LibraryClass, source: &LibraryClass) -> Result<(), String> {
    const METHODS: &[(&str, &str)] = &[
        ("select", "select_symbols"),
        ("append_select_specs!", "append_select_specs!"),
        ("format_select_specs", "format_symbol_specs"),
    ];
    for &(original, name) in METHODS {
        let mut definitions = source.methods().filter(|m| m.name.as_str() == original);
        let Some(mut m) = definitions.next().cloned() else { return Err(format!("missing {original}")) };
        let err = format!("Relation#{original}: expected a single symbol projection");
        if definitions.next().is_some() || m.body.span.is_synthetic() { return Err(err); }
        let [p] = m.params.as_slice() else { return Err(err) };
        if p.keyword || p.forwarding || p.default.is_some() || p.rest != (original == "select")
            || super::params_permit::assigns_local(&m.body, &p.name) {
            return Err(err);
        }
        m.visibility = crate::dialect::MethodVisibility::Private;
        specialize(&mut m)?;
        let N::Seq { exprs } = &mut *m.body.node else { return Err(err) };
        match original {
            "select" => {
                let [guard, call] = exprs.as_slice() else { return Err(err) };
                if !empty_specs_guard(guard, &m.params[0].name)
                    || !matches!(&*call.node, N::Send {recv:Some(r),method,args,block:None,..}
                        if own_call(r,"spawn") == Some(&[]) && method.as_str()=="append_select_specs!"
                        && matches!(args.as_slice(), [arg] if local(arg,&m.params[0].name))) {
                    return Err(err);
                }
            }
            "append_select_specs!" => {
                let [unload, join, write, tail] = exprs.as_mut_slice() else { return Err(err) };
                let N::Assign { target: LValue::Var {name: joined,..}, value: format } = &mut *join.node else { return Err(err) };
                if own_call(unload, "unload_records") != Some(&[])
                    || !matches!(own_call(format, "format_select_specs"), Some([arg]) if local(arg, &m.params[0].name))
                    || !matches!(&*write.node,N::Assign {target:LValue::Ivar{name},value}
                        if name.as_str()=="select_sql" && local(value, joined))
                    || !matches!(&*tail.node,N::SelfRef)
                { return Err(err); }
                if let N::Send { method, .. } = &mut *format.node {
                    *method = "format_symbol_specs".into();
                }
            }
            _ => {}
        }
        m.name = name.into();
        relation.add_method(m);
    }
    Ok(())
}

pub(crate) fn prepare_hash() -> Result<LibraryClass, String> {
    let mut relation = prepare_library(SOURCE, Contract::HashRead)?;
    hash::extend(&mut relation, SOURCE)?;
    Ok(relation)
}

fn collection_input(e: &Expr) -> Option<Fact> {
    if matches!(&*e.node, N::Ivar { name } if name.as_str() == "includes") {
        None
    } else {
        input(e)
    }
}

#[path = "shared_relation/creation.rs"]
mod creation;

fn creation_input(e: &Expr) -> Option<Fact> {
    if matches!(own_call(e, "list_owner"), Some([])) { Some(Fact::Nil) } else { collection_input(e) }
}

pub(crate) fn prepare_collections(create: bool) -> Result<LibraryClass, String> {
    let contract = if create { Contract::Creation } else { Contract::Collections };
    let mut relation = prepare_library(SOURCE, contract)?;
    hash::extend(&mut relation, SOURCE)?;
    if create {
        creation::seed(&mut relation)?;
    }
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
    joins left_joins left_outer_joins joins_specs! joins_with_kind! association_join_tail join_fragment_for
    where_missing where_associated predicate_column_sql
    own_joins append_join_clauses! split_join_clauses normalize_join_kind join_already_present?
    group group_parts! group_column_sql quote_qualified_ident own_groups from_names_table? having having_args! own_havings
    or or! own_lists take_query_lists copy_symbol_list copy_scope_attributes
    merge_reference_names! reference_names own_references where_clauses common_seeds scope_attributes
    order_sql reorder_sql clear_ordering reordered! limit limit! offset offset! take second find_nth
    none none! mark_null! null_relation? pluck_projection_sql bounds_sql
    distinct distinct! distinct_count_columns key_sql
    last last_n loaded_tail reverse_order_term reverse_one_order_term
    minimum maximum extreme extreme_cast_column cast_schema_value reselect select_specs! format_select_specs bound_sql
    to_subquery_sql sum_integer sum_sql aggregate_column
    count count_rows capped_limit windowed_count bound_count_sql exists? probe_existence bound_exists_sql
";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Contract {
    Read,
    HashRead,
    Write,
    Collections,
    Creation,
}

fn prepare_library(source: &str, contract: Contract) -> Result<LibraryClass, String> {
    let window = contract != Contract::Read;
    let extra = if window { WINDOW } else { "" };
    let collections = matches!(contract, Contract::Collections | Contract::Creation);
    let writes = contract == Contract::Write || collections;
    let write_methods = if writes { write::METHODS } else { "" };
    let preload = if collections { "includes preload include_names! own_includes" } else { "" };
    let create = if contract == Contract::Creation { "first_or_create new_in_scope merge_scalar_scope" } else { "" };
    let methods = format!("{METHODS} {extra} {write_methods} {preload} {create}");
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
    let sig = if writes {
        format!(
            "{sig}\n{}",
            include_str!("../../runtime/contracts/active_record_write.rbs")
        )
    } else {
        sig
    };
    let sig = if collections {
        format!("{sig}\n{}", include_str!("../../runtime/contracts/active_record_collections.rbs"))
    } else {
        sig
    };
    let sig = if contract == Contract::Creation {
        format!("{sig}\n{}", include_str!("../../runtime/contracts/active_record_creation.rbs"))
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
    if window && !collections {
        copies::specialize(&mut relation)?;
    }
    check_inputs(&relation, window, collections)?;
    for m in relation.methods_mut() {
        if m.name.as_str() == "update_all" {
            write::prepare_update(m)?;
            continue;
        }
        if window && matches!(m.name.as_str(), "predicate_column_sql" | "association_join_tail" | "reselect" | "select_specs!" | "format_select_specs"
            | "extreme" | "extreme_cast_column" | "cast_schema_value") {
            m.visibility = crate::dialect::MethodVisibility::Private;
        }
        let facts = match m.name.as_str() {
            "delete_all" => write::input,
            "select_sql_with" if window => selected_input,
            "extreme" | "extreme_cast_column" | "cast_schema_value" if window => integer_input,
            // The closed preload contract admits only predicates on the root
            // model, never eager joins or references to an included table.
            "new_in_scope" if collections => creation_input,
            "rendered_joins" if collections => input,
            _ if collections => collection_input,
            _ if window => input,
            _ => fixed_read,
        };
        if m.name.as_str() == "first_or_create" {
            creation::prepare(m)?;
        }
        specialize_read(m, facts)?;
        if collections && m.name.as_str() == "load_records" {
            creation::preload(m)?;
        }
        if matches!(m.name.as_str(), "write_in_batches" | "key_list_condition") {
            write::string_facts(&mut m.body, &mut Default::default());
        }
    }
    if window {
        copies::refine_fields(&mut relation)?;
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
