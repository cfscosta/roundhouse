//! Public call forms in the typed Relation contract. A match describes one
//! send. The caller still has to establish the receiver, validate the schema
//! and check that its runtime provides the selected operation.
use crate::{
    ClassId, ParamKind, Symbol, Ty,
    expr::{Expr, ExprNode as N, Literal},
    rbs::annotated_instance_methods,
};

const OWNER: &str = "ActiveRecord::Relation";
const PUBLIC: &str = "roundhouse:public";
const CALL: &str = "roundhouse:call";

/// The argument conversion selected by the contract, before target emission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    NoArgs,
    Map,
    Bound,
}

struct Entry {
    message: Symbol,
    name: Symbol,
    marker: Option<Symbol>,
    form: Form,
    result: Ty,
}

pub struct RelationApi(Vec<Entry>);

pub struct BoundCall<'a> {
    /// Receiver before the empty marker send in a dotted call.
    pub receiver: &'a Expr,
    /// Original Ruby method and its public spelling, e.g. not and where_not.
    pub message: &'a Symbol,
    pub name: &'a Symbol,
    pub form: Form,
    pub result: Ty,
}

fn accepts(ty: &Ty, matches: fn(&Ty) -> bool) -> bool {
    match ty {
        Ty::Union { variants } => variants.iter().any(|v| accepts(v, matches)),
        other => matches(other),
    }
}

fn map_type(ty: &Ty) -> bool {
    matches!(ty, Ty::Hash { key, value } if **value == Ty::Untyped
        && accepts(key, |t| *t == Ty::Str) && accepts(key, |t| *t == Ty::Sym))
}

fn literal_map(arg: &Expr) -> bool {
    let N::Hash { entries, .. } = &*arg.node else { return false };
    !entries.is_empty()
        && entries.iter().all(|(key, _)| {
            matches!(&*key.node, N::Lit { value: Literal::Str { .. } | Literal::Sym { .. } })
        })
}

fn identifier(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl RelationApi {
    /// Read only explicitly exported instance methods. The ordinary Ruby
    /// signature may be wider than any one direct call form.
    pub fn parse(source: &str) -> Result<Self, String> {
        let mut entries: Vec<Entry> = vec![];
        for method in annotated_instance_methods(source, OWNER, &[PUBLIC, CALL])? {
            let message = method.name;
            let invalid =
                || format!("invalid Relation binding for {message}: {}", method.annotation);
            let Ty::Fn(sig) = method.signature else {
                return Err(invalid());
            };
            // Only a single model parameter is supplied at the call site.
            // A shadowing method variable erases to untyped in ordinary RBS.
            if method.class_arity != 1
                || sig.block.is_some()
                || sig.ret.find_type(&|t| matches!(t, Ty::Untyped)).is_some()
            {
                return Err(invalid());
            }
            let params = sig.params.as_slice();
            let head = match params {
                [p] | [p, _] if matches!(p.kind, ParamKind::Required | ParamKind::Optional) => {
                    Some(&*p.ty)
                }
                _ => None,
            };
            let rest = matches!(params, [_, p] if p.kind == ParamKind::Rest
                && matches!(&*p.ty, Ty::Array { elem } if **elem == Ty::Untyped));
            let words: Vec<_> = method.annotation.split_whitespace().collect();
            let (name, marker, form) = match words.as_slice() {
                [PUBLIC] if params.is_empty() => (message.clone(), None, Form::NoArgs),
                [PUBLIC, "map"] | [PUBLIC, _, "map"]
                    if (params.len() == 1 || rest)
                        && head.is_some_and(|t| accepts(t, map_type)) =>
                {
                    if let [_, path, _] = words.as_slice() {
                        let (prefix, suffix) = path.split_once('.').ok_or_else(invalid)?;
                        if !identifier(prefix) || suffix != message.as_str() {
                            return Err(invalid());
                        }
                        (
                            Symbol::new(format!("{prefix}_{suffix}")),
                            Some(Symbol::new(prefix)),
                            Form::Map,
                        )
                    } else {
                        (message.clone(), None, Form::Map)
                    }
                }
                [CALL, name, "bound"]
                    if identifier(name)
                        && rest
                        && head.is_some_and(|t| accepts(t, |t| *t == Ty::Str)) =>
                {
                    (Symbol::new(name), None, Form::Bound)
                }
                _ => return Err(invalid()),
            };
            if entries.iter().any(|e| e.name == name || (e.message == message && e.form == form)) {
                return Err(format!("duplicate Relation binding for {name}"));
            }
            entries.push(Entry { message, name, marker, form, result: (*sig.ret).clone() });
        }
        Ok(Self(entries))
    }

    /// Match a direct call without rewriting the original expression. A
    /// dotted alias consumes only a blockless, zero-argument marker.
    pub fn bind<'a>(&'a self, call: &'a Expr, model: &ClassId) -> Option<BoundCall<'a>> {
        let N::Send { recv: Some(recv), method, args, block: None, .. } = &*call.node else {
            return None;
        };
        let form = match args.as_slice() {
            [] => Form::NoArgs,
            [arg] if literal_map(arg) => Form::Map,
            [sql, binds @ ..]
                if matches!(&*sql.node, N::Lit { value: Literal::Str { .. } })
                    && binds.iter().all(|arg| arg.ty == Some(Ty::Int)) =>
            {
                Form::Bound
            }
            _ => return None,
        };
        let entry = self.0.iter().find(|e| e.message == *method && e.form == form)?;
        let receiver = if let Some(marker) = &entry.marker {
            let N::Send { recv: Some(base), method, args, block: None, .. } = &*recv.node else {
                return None;
            };
            if method != marker || !args.is_empty() {
                return None;
            }
            base
        } else {
            recv
        };
        let row = Ty::Class { id: model.clone(), args: vec![].into() };
        let relation = Ty::Class { id: ClassId(OWNER.into()), args: vec![row].into() };
        Some(BoundCall {
            receiver,
            message: &entry.message,
            name: &entry.name,
            form,
            result: entry.result.subst_self(&relation),
        })
    }
}
