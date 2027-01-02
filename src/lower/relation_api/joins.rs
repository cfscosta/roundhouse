//! Resolve only declared, unambiguous association paths. This passes keys
//! and table identities to a provider, never a pre-rendered join clause.
use super::{Literal, N, identifier};
use crate::{
    App, ClassId, Symbol,
    dialect::{Association, Model},
    expr::{Expr, LValue},
};

pub struct JoinEdge<'a> {
    pub owner: &'a Model,
    pub owner_key: Symbol,
    pub target: &'a Model,
    pub target_key: Symbol,
}

fn edge<'a>(app: &'a App, owner: &'a Model, assoc: &Association, collections: bool) -> Option<JoinEdge<'a>> {
    let name = assoc.target()?;
    let target = app.models.iter().find(|m| m.name == *name)?;
    if crate::lower::default_scope::default_scope(target).is_some() {
        return None;
    }
    let (parent, foreign, belongs) = match assoc {
        Association::HasMany {
            foreign_key,
            through: None,
            as_interface: None,
            scope: None,
            extension,
            ..
        } if extension.is_empty() => (owner, foreign_key, false),
        Association::BelongsTo {
            foreign_key,
            polymorphic: false,
            scope: None,
            ..
        } if !collections => (target, foreign_key, true),
        _ => return None,
    };
    let key = assoc.owner_key();
    if assoc.declared_primary_key().is_none() {
        // An ordinary id column can coexist with a different primary key.
        // Only use the default when the parent actually keys its rows on id.
        let table = app.schema.tables.get(&parent.table.0)?;
        let primary = parent.primary_key.as_ref().or_else(|| {
            table.columns.iter().find(|c| c.primary_key).map(|c| &c.name)
        });
        if primary != Some(&key) || !table.primary_key_columns.is_empty()
            || crate::lower::composite_key::declared(parent).is_some()
        {
            return None;
        }
    }
    let (left, right) = if belongs {
        (foreign.clone(), key)
    } else {
        (key, foreign.clone())
    };
    for (model, col) in [(owner, &left), (target, &right)] {
        let table = app.schema.tables.get(&model.table.0)?;
        if !identifier(model.table.0.as_str())
            || !identifier(col.as_str())
            || !table.columns.iter().any(|c| c.name == *col)
        {
            return None;
        }
    }
    Some(JoinEdge {
        owner,
        owner_key: left,
        target,
        target_key: right,
    })
}

/// A normalized path such as notes.replies. Through reflections expand
/// to the two real edges, using the same source selection as model reads.
pub fn join_path<'a>(app: &'a App, owner: &ClassId, path: &str) -> Option<Vec<JoinEdge<'a>>> {
    resolve_path(app, owner, path, false)
}

fn resolve_path<'a>(
    app: &'a App,
    owner: &ClassId,
    path: &str,
    collections: bool,
) -> Option<Vec<JoinEdge<'a>>> {
    let mut model = app.models.iter().find(|m| m.name == *owner)?;
    let mut tables = vec![&model.table.0];
    let mut edges = Vec::new();
    for name in path.split('.') {
        if !identifier(name) {
            return None;
        }
        let assoc = model
            .associations()
            .filter(|a| a.name().as_str() == name)
            .last()?;
        let mut source = assoc;
        if let Association::HasMany {
            through: Some(via),
            scope: None,
            as_interface: None,
            extension,
            ..
        } = assoc
        {
            if !extension.is_empty() {
                return None;
            }
            let first = model.associations().filter(|a| a.name() == via).last()?;
            let step = edge(app, model, first, collections)?;
            model = step.target;
            if tables.contains(&&model.table.0) {
                return None;
            }
            tables.push(&model.table.0);
            edges.push(step);
            source = model.through_source(assoc)?;
            if source.target()? != assoc.target()? {
                return None;
            }
        }
        let step = edge(app, model, source, collections)?;
        model = step.target;
        if tables.contains(&&model.table.0) {
            return None;
        }
        tables.push(&model.table.0);
        edges.push(step);
    }
    Some(edges)
}

fn symbol(e: &Expr) -> Option<&Symbol> {
    match &*e.node {
        N::Lit {
            value: Literal::Sym { value },
        } if identifier(value.as_str()) => Some(value),
        _ => None,
    }
}

// One literal path per call. Do not interpret a raw SQL string or a
// user-supplied dotted symbol as a nested association.
pub(super) fn path_name(arg: &Expr) -> Option<Symbol> {
    if let N::Hash { entries, .. } = &*arg.node {
        let [(parent, child)] = entries.as_slice() else {
            return None;
        };
        return Some(format!("{}.{}", symbol(parent)?, symbol(child)?).into());
    }
    symbol(arg).cloned()
}

// Preserve both hash order and the order inside each column list.
pub(super) fn fields(arg: &Expr) -> Option<Vec<(&Symbol, &Symbol)>> {
    let N::Hash { entries, .. } = &*arg.node else {
        return None;
    };
    let mut fields = Vec::new();
    for (table, values) in entries {
        let table = symbol(table)?;
        if fields.iter().any(|&(t, _)| t == table) {
            return None;
        }
        let cols = match &*values.node {
            N::Array { elements, .. } => elements.as_slice(),
            _ => std::slice::from_ref(values),
        };
        if cols.is_empty() {
            return None;
        }
        for col in cols {
            fields.push((table, symbol(col)?));
        }
    }
    (!fields.is_empty()).then_some(fields)
}

// Only follow the bound receiver, never a predicate or subquery argument.
// Reusing the same edge needs no alias. Different keys to one table do.
pub(super) fn tables<'a, 'e>(
    app: &'a App,
    owner: &ClassId,
    mut receiver: &'e Expr,
    mut prior: Option<&'e Expr>,
) -> Option<Vec<(&'a Model, bool)>> {
    let root = app.models.iter().find(|m| m.name == *owner)?;
    let mut paths = Vec::new();
    loop {
        if let N::Var { name, id } = &*receiver.node
            && let Some(previous) = prior.take()
            && let N::Assign {
                target:
                    LValue::Var {
                        name: local,
                        id: slot,
                    },
                value,
            } = &*previous.node
            && local == name
            && slot == id
            && value.ty.as_ref() == Some(&super::relation_ty(owner))
        {
            receiver = value;
            continue;
        }
        // A second local or an OR branch can hide earlier joins. Only a
        // complete path back to the model proves the visible edges.
        if matches!(&*receiver.node, N::Const { .. }) {
            break;
        }
        let N::Send {
            recv: Some(base),
            method,
            args,
            block: None,
            ..
        } = &*receiver.node
        else {
            return None;
        };
        match method.as_str() {
            "joins" | "left_joins" | "left_outer_joins" | "where_associated" | "where_missing" => {
                // An application class method named joins may just return all.
                if base.ty.as_ref() != Some(&super::relation_ty(owner))
                    && crate::analyze::source_class_method(app, owner, method.as_str())
                {
                    return None;
                }
                let [arg] = args.as_slice() else { return None };
                let N::Lit {
                    value: Literal::Sym { value },
                } = &*arg.node
                else {
                    return None;
                };
                paths.push((method.as_str(), join_path(app, owner, value.as_str())?));
            }
            "order" | "reorder" | "limit" | "offset" | "where" | "where_not" | "where_sql"
            | "all" | "distinct" | "select" | "none" => {}
            _ => return None,
        }
        receiver = base;
    }
    // Replay in call order. An explicit inner join always wins, while
    // where.associated reuses an existing left join for an OR sibling.
    let mut edges: Vec<(JoinEdge<'a>, bool)> = Vec::new();
    for (method, path) in paths.into_iter().rev() {
        for step in path {
            if let Some((old, outer)) = edges.iter_mut().find(|(e, _)| e.target.table == step.target.table) {
                if old.owner.name != step.owner.name || old.owner_key != step.owner_key
                    || old.target.name != step.target.name || old.target_key != step.target_key
                {
                    return None;
                }
                if method == "joins" {
                    *outer = false;
                }
            } else {
                edges.push((step, !matches!(method, "joins" | "where_associated")));
            }
        }
    }
    if edges.is_empty() {
        return None;
    }
    let mut tables = vec![(root, false)];
    tables.extend(edges.into_iter().map(|(edge, outer)| (edge.target, outer)));
    Some(tables)
}

// Normalize the single joined field of where(notes: { id: value }) to
// a qualified key. A hash on a stored column can be JSON, not a join.
pub(super) fn predicate(
    app: &App,
    owner: &ClassId,
    receiver: &Expr,
    prior: Option<&Expr>,
    arg: &Expr,
) -> Result<Option<Expr>, ()> {
    let N::Hash { entries, .. } = &*arg.node else {
        return Ok(None);
    };
    let [(table, inner)] = entries.as_slice() else {
        return Ok(None);
    };
    if !matches!(&*inner.node, N::Hash { .. }) {
        return Ok(None);
    }
    let Some(tables) = tables(app, owner, receiver, prior) else {
        return Ok(None);
    };
    let name = symbol(table).ok_or(())?;
    if super::stored_column(app, owner, table).is_some() {
        return Ok(None);
    }
    let (target, _) = tables[1..]
        .iter()
        .find(|(model, _)| &model.table.0 == name)
        .ok_or(())?;
    let mut result = inner.clone();
    let N::Hash { entries, .. } = &mut *result.node else {
        unreachable!()
    };
    let [(column, value)] = entries.as_mut_slice() else {
        return Err(());
    };
    let field = symbol(column).ok_or(())?;
    if !super::plain_model(app, &target.name)
        || super::stored_column(app, &target.name, column).is_none()
        || matches!(&*value.node, N::Hash { .. })
    {
        return Err(());
    }
    let qualified = format!("{name}.{field}").into();
    *column.node = N::Lit {
        value: Literal::Sym { value: qualified },
    };
    Ok(Some(result))
}

// The public ids result is Array[Integer]. Keyless, composite and UUID
// models need a different result contract.
pub(super) fn integer_id(app: &App, owner: &ClassId) -> bool {
    let Some(model) = app.models.iter().find(|m| m.name == *owner) else {
        return false;
    };
    let Some(table) = app.schema.tables.get(&model.table.0) else {
        return false;
    };
    model
        .primary_key
        .as_ref()
        .is_none_or(|key| key.as_str() == "id")
        && table.primary_key_columns.is_empty()
        && table
            .columns
            .iter()
            .any(|c| c.primary_key && c.name.as_str() == "id")
        && super::projected_field(app, model, "id".into(), false) == Some(crate::Ty::Int)
}

// The two Ruby helpers use the association name as the table qualifier
// and test that table's id. Never apply them to aliases or through paths.
pub(super) fn direct_collection(app: &App, owner: &ClassId, arg: &Expr) -> bool {
    let Some(name) = symbol(arg) else {
        return false;
    };
    let Some(path) = join_path(app, owner, name.as_str()) else {
        return false;
    };
    let [edge] = path.as_slice() else {
        return false;
    };
    &edge.target.table.0 == name
        && integer_id(app, &edge.target.name)
        && matches!(
            edge.owner
                .associations()
                .filter(|a| a.name() == name)
                .last(),
            Some(Association::HasMany { through: None, .. })
        )
}

// Only literal collection names on unscoped integer-keyed paths. A
// belongs_to edge or polymorphic owner needs a different cache contract.
pub(super) fn preload_path<'a>(
    app: &'a App,
    owner: &ClassId,
    arg: &Expr,
) -> Option<Vec<JoinEdge<'a>>> {
    let path = resolve_path(app, owner, symbol(arg)?.as_str(), true)?;
    for edge in &path {
        let foreign = super::projected_field(app, edge.target, edge.target_key.clone(), false)?;
        if edge.owner_key.as_str() != "id"
            || !integer_id(app, &edge.owner.name)
            || !integer_id(app, &edge.target.name)
            || !matches!(foreign.peel_nilable(), crate::Ty::Int)
        {
            return None;
        }
    }
    Some(path)
}
