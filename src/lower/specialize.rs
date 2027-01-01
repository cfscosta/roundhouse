//! Fold pure guards in a typed library method. Facts come from positional
//! RBS parameters, a caller's closed inputs and straight-line assignments.
//! Unknown values do not justify removing a branch.
use crate::{
    Symbol, Ty,
    det::HashMap,
    dialect::MethodDef,
    expr::{BoolOpKind, Expr, ExprNode as N, LValue, Literal},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Fact {
    Nil,
    Bool(bool),
    EmptyList,
    EmptyString,
    Boolean,
    SymbolValue,
    String,
    Integer,
    Zero,
    Scalar,
    ScalarList,
    ScalarOrNil,
    NonScalarClass,
    // A verified, unqualified identifier and a set whose membership
    // is known for that identifier alone.
    Identifier,
    IdentifierSet(bool),
}

use Fact::*;

#[derive(Clone)]
pub(super) struct Facts {
    locals: HashMap<Symbol, Fact>,
    // The caller must establish that these reads are pure and invariant.
    input: fn(&Expr) -> Option<Fact>,
}

fn scalar(ty: &Ty) -> bool {
    matches!(ty, Ty::Int | Ty::Str)
        || matches!(ty,Ty::Union{variants} if variants.iter().all(|v| matches!(v,Ty::Int | Ty::Str)))
}

impl Facts {
    pub fn new(method: &MethodDef, input: fn(&Expr) -> Option<Fact>) -> Self {
        let mut locals = HashMap::default();
        if let Some(Ty::Fn(f)) = &method.signature {
            for (p, sig) in method.params.iter().zip(f.params.iter()) {
                let fact = match &*sig.ty {
                    Ty::Bool => Boolean,
                    Ty::Sym if !p.rest && !p.keyword && !p.forwarding && p.default.is_none() && sig.kind == crate::ParamKind::Required => SymbolValue,
                    Ty::Int => Integer,
                    Ty::Str => String,
                    Ty::Array { elem } if scalar(elem) => ScalarList,
                    t if scalar(t) => Scalar,
                    _ => continue,
                };
                locals.insert(p.name.clone(), fact);
            }
        }
        Self { locals, input }
    }

    pub fn bind(&mut self, name: &Symbol, fact: Fact) {
        self.locals.insert(name.clone(), fact);
    }

    // Only expressions safe to elide may return a fact. In particular,
    // a boolean return type alone says nothing about a call's effects.
    fn value(&self, e: &Expr) -> Option<Fact> {
        match &*e.node {
            N::Var { name, .. } => self.locals.get(name).copied(),
            N::Lit { value: Literal::Bool { value } } => Some(Bool(*value)),
            N::Lit { value: Literal::Nil } => Some(Nil),
            N::Lit { value: Literal::Int { value: 0 } } => Some(Zero),
            N::Lit { value: Literal::Int { .. } } => Some(Integer),
            N::BoolOp { op, left, right, .. } => match (op, self.value(left)?) {
                (BoolOpKind::And, Bool(false)) => Some(Bool(false)),
                (BoolOpKind::Or, Bool(true)) => Some(Bool(true)),
                (_, Bool(_)) => self.value(right),
                (BoolOpKind::And, Boolean) if self.value(right) == Some(Bool(false)) => {
                    Some(Bool(false))
                }
                (BoolOpKind::And, Boolean) if self.value(right) == Some(Bool(true)) => {
                    Some(Boolean)
                }
                _ => None,
            },
            N::Send { recv: Some(r), method, args, block: None, .. } => {
                match (method.as_str(), args.as_slice()) {
                    ("to_s" | "to_sym", []) if self.value(r) == Some(Identifier) => Some(Identifier),
                    ("include?", [v]) if self.value(r) == Some(Identifier)
                        && matches!(&*v.node, N::Lit {value: Literal::Str{value}} if value == ".") =>
                    {
                        Some(Bool(false))
                    }
                    ("include?", [v]) if self.value(v) == Some(Identifier)
                        && let Some(IdentifierSet(contains)) = (self.input)(r) =>
                    {
                        Some(Bool(contains))
                    }
                    ("!", []) => match self.value(r)? {
                        Bool(v) => Some(Bool(!v)),
                        Boolean => Some(Boolean),
                        _ => None,
                    },
                    ("nil?", []) => match self.value(r)? {
                        Nil => Some(Bool(true)),
                        ScalarOrNil => None,
                        _ => Some(Bool(false)),
                    },
                    (">", [n]) if self.value(r) == Some(Zero) && self.value(n) == Some(Zero) => {
                        Some(Bool(false))
                    }
                    ("empty?", []) if self.value(r) == Some(EmptyList) => Some(Bool(true)),
                    ("[]", [i])
                        if self.value(r) == Some(ScalarList)
                            && matches!(
                                &*i.node,
                                N::Lit { value: Literal::Int { .. } } | N::Var { .. }
                            )
                            && i.ty == Some(Ty::Int) =>
                    {
                        Some(ScalarOrNil)
                    }
                    ("is_a?", [class])
                        if self.value(r) == Some(SymbolValue)
                            && let N::Const { path } = &*class.node
                            && let [name] = path.as_slice() =>
                    {
                        match name.as_str() {
                            "Symbol" => Some(Bool(true)),
                            "String" => Some(Bool(false)),
                            _ => None,
                        }
                    }
                    ("is_a?", [class])
                        if matches!(
                            self.value(r)?,
                            String | Integer | Zero | Scalar | ScalarOrNil
                        ) && (self.input)(class) == Some(NonScalarClass) =>
                    {
                        Some(Bool(false))
                    }
                    ("==", [s])
                        if self.value(r) == Some(EmptyString)
                            && matches!(&*s.node, N::Lit { value: Literal::Str { value } } if value.is_empty()) =>
                    {
                        Some(Bool(true))
                    }
                    ("==" | ">", [n])
                        if let N::Send { recv: Some(items), method: len, args, block: None, .. } =
                            &*r.node
                            && len.as_str() == "length"
                            && args.is_empty()
                            && let N::Lit { value: Literal::Int { value } } = &*n.node =>
                    {
                        match self.value(items)? {
                            EmptyList => Some(Bool(if method.as_str() == "==" {
                                *value == 0
                            } else {
                                *value < 0
                            })),
                            ScalarList => Some(Boolean),
                            _ => None,
                        }
                    }
                    _ => (self.input)(e),
                }
            }
            _ => (self.input)(e),
        }
    }

    // Only prune dead stores at method level. An inner sequence can
    // assign a local that the enclosing expression or next iteration reads.
    pub fn fold_method(&mut self, body: &mut Expr) {
        let N::Seq { exprs } = &mut *body.node else {
            return self.fold(body);
        };
        let pure = self.fold_seq(exprs);
        for (i, name) in pure.into_iter().rev() {
            if i + 1 < exprs.len() && !live(&exprs[i + 1..], &name) {
                exprs.remove(i);
            }
        }
    }

    fn fold_seq(&mut self, exprs: &mut Vec<Expr>) -> Vec<(usize, Symbol)> {
        let mut pure = Vec::new();
        let mut i = 0;
        while i < exprs.len() {
            self.fold(&mut exprs[i]);
            match &*exprs[i].node {
                _ if returns(&exprs[i]) => {
                    exprs.truncate(i + 1);
                    break;
                }
                // A trailing nil is observable even when preceding work remains.
                N::Lit { value: Literal::Nil } if i + 1 < exprs.len() => {
                    exprs.remove(i);
                    continue;
                }
                N::Assign { target: LValue::Var { name, .. }, .. } if self.locals.contains_key(name) => {
                    pure.push((i, name.clone()));
                }
                _ => {}
            }
            i += 1;
        }
        pure
    }

    fn fold(&mut self, e: &mut Expr) {
        if let N::If { cond, then_branch, else_branch } = &*e.node
            && let Some(Bool(take)) = self.value(cond)
        {
            *e = if take { then_branch.clone() } else { else_branch.clone() };
            self.fold(e);
            return;
        }
        if matches!(&*e.node, N::BoolOp { .. })
            && let Some(Bool(value)) = self.value(e)
        {
            *e.node = N::Lit { value: Literal::Bool { value } };
            e.ty = Some(Ty::Bool);
            return;
        }
        if let N::Seq { exprs } = &mut *e.node {
            self.fold_seq(exprs);
            return;
        }
        if let N::Assign { target: LValue::Var { name, .. }, value } = &mut *e.node {
            self.fold(value);
            if let Some(fact) = self.value(value) {
                self.bind(name, fact);
            } else {
                self.locals.remove(name);
            }
            return;
        }
        // A branch, loop or block may execute zero or multiple times.
        // Forget affected inputs before descending, and never export a
        // fact from just one path. Block parameters shadow outer locals.
        if matches!(&*e.node, N::Var { .. } | N::Lit { .. } | N::Ivar { .. } | N::SelfRef | N::Const { .. }) {
            return;
        }
        self.locals.retain(|name, _| !super::params_permit::assigns_local(e, name));
        let mut inner = self.clone();
        if matches!(&*e.node, N::Lambda { .. } | N::Let { .. }) {
            inner.locals.clear();
        }
        e.node.for_each_child_mut(&mut |child| inner.clone().fold(child));
    }
}

// For a single read of an Array[Symbol] positional parameter, an each
// block receives a symbol. Do not carry that fact across any other use
// of the collection or into a nested binding.
pub(super) fn fold_symbol_iteration(method: &mut MethodDef) {
    let Some(Ty::Fn(f)) = &method.signature else { return };
    let ([param], [arg]) = (method.params.as_slice(), f.params.as_slice()) else { return };
    if param.rest || param.keyword || param.forwarding || param.default.is_some()
        || arg.kind != crate::ParamKind::Required
        || !matches!(&*arg.ty, Ty::Array { elem } if matches!(**elem, Ty::Sym | Ty::Str))
        || super::params_permit::assigns_local(&method.body, &param.name)
    {
        return;
    }
    let symbols = matches!(&*arg.ty, Ty::Array {elem} if **elem==Ty::Sym);
    fn uses(e: &Expr, var: &Symbol) -> usize {
        let mut count = usize::from(matches!(&*e.node,N::Var{name,..} if name==var));
        e.node.for_each_child(&mut |c| count += uses(c, var));
        count
    }
    if uses(&method.body, &param.name) != 1 { return; }
    let N::Seq { exprs } = &mut *method.body.node else { return };
    for stmt in exprs {
        if let N::Send { recv: Some(r), method, args, block: Some(block), .. } = &mut *stmt.node
            && matches!(&*r.node, N::Var{name,..} if *name==param.name)
            && method.as_str() == "each" && args.is_empty()
            && let N::Lambda { params, body, .. } = &mut *block.node
            && let [item] = params.as_slice()
            && !super::params_permit::assigns_local(body, item)
        {
            fold_symbol_guard(body, item, symbols);
        }
    }
}

fn fold_symbol_guard(e: &mut Expr, item: &Symbol, symbols: bool) {
    if matches!(&*e.node, N::Lambda { .. } | N::Let { .. }) { return; }
    if let N::If { cond, then_branch, else_branch } = &*e.node
        && let N::Send { recv: Some(r), method, args, block: None, .. } = &*cond.node
        && matches!(&*r.node, N::Var{name,..} if name==item)
        && method.as_str()=="is_a?"
        && matches!(args.as_slice(),[arg] if matches!(&*arg.node,N::Const{path} if matches!(path.as_slice(),[n] if n.as_str()=="Symbol")))
    {
        *e = if symbols { then_branch.clone() } else { else_branch.clone() };
        return fold_symbol_guard(e, item, symbols);
    }
    e.node.for_each_child_mut(&mut |child| fold_symbol_guard(child, item, symbols));
}

// A folded guard can leave a whole sequence ending in return.
fn returns(e: &Expr) -> bool {
    match &*e.node {
        N::Return { .. } => true,
        N::Seq { exprs } => exprs.last().is_some_and(returns),
        _ => false,
    }
}

fn live(stmts: &[Expr], name: &Symbol) -> bool {
    fn reads(e: &Expr, name: &Symbol) -> bool {
        let mut found = matches!(&*e.node, N::Var { name: n, .. }
            | N::OpAssign { target: LValue::Var { name: n, .. }, .. } if n == name);
        e.node.for_each_child(&mut |c| found |= reads(c, name));
        found
    }
    for stmt in stmts {
        if reads(stmt, name) {
            return true;
        }
        if matches!(&*stmt.node, N::Assign { target: LValue::Var { name: n, .. }, .. } if n == name) {
            break;
        }
    }
    false
}
