//! What a class's instance variables hold, on each side of the class, as
//! Ruby keeps them: one set for the class object, one for its instances.
//! Read the same way for a plain class, a model and a controller, each of
//! which adds what its framework puts there (a model's columns, a
//! controller's filters).
//!
//! - The class object's `@x` is written by the class body, which runs
//!   when the class loads, before any class method can be called, so its
//!   value is never nil there; and by class methods, whose writes may not
//!   have run, so one only they write is nilable.
//! - An instance's `@x` is written by instance methods. It is nilable
//!   unless `initialize` writes it as one of its own statements, which
//!   runs before any other method can.
//!
//! An instance method's write never reaches the class object's `@x`, nor
//! a class method's an instance's: they are different variables.

use crate::det::HashMap;
use crate::dialect::{MethodDef, MethodReceiver};
use crate::expr::Expr;
use crate::ident::Symbol;
use crate::ty::Ty;

use super::body::union_of;

/// What the instance methods among `methods` write to their instance's
/// variables, as written (not yet nilable): [`instance_bindings`] widens
/// them. `methods` is every method of the class.
pub(crate) fn instance_writes<'a>(
    methods: impl IntoIterator<Item = &'a MethodDef> + Clone,
    untyped_keys: bool,
) -> HashMap<Symbol, Ty> {
    let mut out = HashMap::default();
    super::extract_methods_ivar_assignments(
        methods.clone().into_iter().filter(|m| m.receiver == MethodReceiver::Instance),
        methods,
        &mut out,
        untyped_keys,
    );
    out
}

/// An instance's variables as its methods read them: each write nilable,
/// except one `initialize` makes as a statement of its own, or one `set`
/// says is always set before it is read (CurrentAttributes' request
/// setup).
pub(crate) fn instance_bindings<'a>(
    writes: HashMap<Symbol, Ty>,
    methods: impl Iterator<Item = &'a MethodDef>,
    set: impl Fn(&Symbol) -> bool,
) -> HashMap<Symbol, Ty> {
    let initialized = super::ivars_initialized_by(methods);
    writes
        .into_iter()
        .map(|(name, ty)| {
            let ty = if set(&name) || (initialized.contains(&name) && !ty.is_open()) { ty } else { union_of(ty, Ty::Nil) };
            (name, ty)
        })
        .collect()
}

/// The class object's variables as its class methods read them: what the
/// class body (`class_body`, its statements that write one) sets, joined
/// with the class methods' writes to it; and, nilable, what only class
/// methods write.
pub(crate) fn class_bindings<'a>(
    methods: impl IntoIterator<Item = &'a MethodDef> + Clone,
    class_body: impl IntoIterator<Item = &'a Expr>,
    untyped_keys: bool,
) -> HashMap<Symbol, Ty> {
    let mut loaded: HashMap<Symbol, Ty> = HashMap::default();
    for expr in class_body {
        super::extract_ivar_assignments(expr, &mut loaded);
    }
    // Started from the class body's values, not empty: an index write
    // through a reader (`stores[k] = v`) joins the value it indexes, which
    // started empty would type `@stores = Concurrent::Map.new` as a Hash.
    let mut written = loaded.clone();
    super::extract_methods_ivar_assignments(
        methods.clone().into_iter().filter(|m| m.receiver == MethodReceiver::Class),
        methods,
        &mut written,
        untyped_keys,
    );
    written
        .into_iter()
        .map(|(name, ty)| {
            let ty = if loaded.contains_key(&name) { ty } else { union_of(ty, Ty::Nil) };
            (name, ty)
        })
        .collect()
}
