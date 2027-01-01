//! Candidate checks for write calls. The provider still verifies model
//! metadata, column codecs and the values in every original filter.
use super::{identifier, literal_map, relation_ty};
use crate::{
    App, ClassId, Ty,
    analyze::ConstResolver,
    expr::{Expr, ExprNode as N, Literal},
};

/// A discarded model transaction with a flat sequence of updates or deletes.
/// The provider supplies the transaction boundary and checks each write.
pub struct WriteTransaction<'a> {
    pub writes: &'a [Expr],
    pub rollback: bool,
}

// Paging an already windowed or joined relation requires a different cursor.
// Require the original model and a nonempty chain of literal filter maps.
pub(super) fn filtered(mut rows: &Expr, model: &ClassId, owns: impl Fn(&Expr) -> bool) -> bool {
    let relation = relation_ty(model);
    let mut filter = false;
    while let N::Send {
        recv: Some(base),
        method,
        args,
        block: None,
        ..
    } = &*rows.node
    {
        if rows.ty.as_ref() != Some(&relation)
            || !matches!(method.as_str(), "where" | "where_not")
            || !matches!(args.as_slice(),[arg] if literal_map(arg,false))
        {
            return false;
        }
        filter = true;
        rows = base;
    }
    filter && matches!(&*rows.node, N::Const { .. }) && owns(rows)
}

fn rollback(e: &Expr, resolver: &ConstResolver) -> bool {
    let exception = match &*e.node {
        N::Raise { value } => value,
        N::Send {
            recv: None,
            method,
            args,
            block: None,
            ..
        } if method.as_str() == "raise" && args.len() == 1 => &args[0],
        _ => return false,
    };
    let N::Const { path } = &*exception.node else {
        return false;
    };
    let rooted = path.first().is_some_and(|s| s.as_str().is_empty());
    let names = &path[usize::from(rooted)..];
    if !matches!(names, [ar, err] if ar.as_str() == "ActiveRecord" && err.as_str() == "Rollback") {
        return false;
    }
    if let Some(name) = resolver.resolved_name(exception.span, path) {
        return name == "ActiveRecord::Rollback";
    }
    // Rails constants can come from the runtime, outside the app graph.
    // A source-defined lexical prefix still takes precedence.
    let mut prefix = exception.span;
    prefix.end = prefix.start + u32::from(rooted) * 2 + "ActiveRecord".len() as u32;
    resolver
        .resolved_name(prefix, &path[..path.len() - 1])
        .is_none_or(|name| name == "ActiveRecord")
}

pub(super) fn transaction<'a>(
    block: &'a Expr,
    model: &ClassId,
    resolver: &ConstResolver,
    owns: impl Fn(&Expr) -> bool,
) -> Option<WriteTransaction<'a>> {
    let N::Lambda {
        params,
        rest_param: None,
        extra_params,
        block_param: None,
        block_locals,
        body,
        ..
    } = &*block.node
    else {
        return None;
    };
    if !params.is_empty() || !extra_params.is_empty() || !block_locals.is_empty() {
        return None;
    }
    let exprs = match &*body.node {
        N::Seq { exprs } => exprs.as_slice(),
        _ => std::slice::from_ref(body),
    };
    let rollback = exprs.last().is_some_and(|e| rollback(e, resolver));
    let writes = &exprs[..exprs.len() - usize::from(rollback)];
    if writes.is_empty() {
        return None;
    }
    for e in writes {
        let N::Send {
            recv: Some(rows),
            method,
            block: None,
            ..
        } = &*e.node
        else {
            return None;
        };
        if e.ty != Some(Ty::Int)
            || !matches!(method.as_str(), "delete_all" | "update_all")
            || !filtered(rows, model, &owns)
        {
            return None;
        }
    }
    Some(WriteTransaction { writes, rollback })
}

// A blockless batch terminal requires a positive, explicit page size.
// Do not accept a positional Hash or silently ignore another keyword.
pub(super) fn batch_size(arg: &Expr) -> Option<&Expr> {
    let N::Hash {
        kwargs: true,
        entries,
        ..
    } = &*arg.node
    else {
        return None;
    };
    let [(key, size)] = entries.as_slice() else {
        return None;
    };
    (matches!(&*key.node, N::Lit { value: Literal::Sym { value } } if value.as_str()=="of")
        && matches!(&*size.node, N::Lit { value: Literal::Int { value } } if *value > 0))
    .then_some(size)
}

// A write needs an actual stored column. Unknown or computed values must
// not be treated as SQL, nor may key normalization drop an assignment.
pub(super) fn scalar_update(app: &App, owner: &ClassId, arg: &Expr) -> bool {
    use crate::schema::ColumnType;
    let Some(model) = app.models.iter().find(|m| m.name == *owner) else {
        return false;
    };
    let Some(table) = app.schema.tables.get(&model.table.0) else {
        return false;
    };
    let N::Hash { entries, .. } = &*arg.node else {
        return false;
    };
    let mut seen = crate::det::HashSet::default();
    !entries.is_empty()
        && entries.iter().all(|(key, value)| {
            let N::Lit {
                value: Literal::Sym { value: name },
            } = &*key.node
            else {
                return false;
            };
            if !identifier(name.as_str()) || !seen.insert(name) {
                return false;
            }
            let Some(col) = table.columns.iter().find(|c| c.name == *name) else {
                return false;
            };
            if col.primary_key
                || col.array
                || col.in_database.is_some()
                || col.generated.is_some()
                || col.integer_limit.is_some()
                || model.primary_key.as_ref() == Some(name)
            {
                return false;
            }
            let N::Lit { value } = &*value.node else {
                return false;
            };
            match (&col.col_type, value) {
                (ColumnType::Integer | ColumnType::BigInt, Literal::Int { .. })
                | (ColumnType::String { .. } | ColumnType::Text, Literal::Str { .. })
                | (ColumnType::Boolean, Literal::Bool { .. }) => true,
                (
                    ColumnType::Integer
                    | ColumnType::BigInt
                    | ColumnType::String { .. }
                    | ColumnType::Text
                    | ColumnType::Boolean,
                    Literal::Nil,
                ) => col.nullable,
                _ => false,
            }
        })
}
