//! `Expr` → Kotlin source.
//!
//! Phase 2 coverage: the node kinds the lowered model bodies exercise.
//! Modeled on `src/emit/crystal/expr.rs` but rendered Kotlin-idiomatic —
//! camelCase identifiers (`super::naming::camel`), `?:` for nil-coalescing
//! `||`, `when` for `case`, trailing lambdas for blocks, and `var`/`val`
//! inference for local assignments.
//!
//! Untyped/edge nodes that don't map cleanly emit a `/* TODO kind */`
//! marker rather than panicking, so a full model still renders and the
//! gaps are visible in the output.

use std::cell::RefCell;
use crate::det::{HashMap, HashSet};

use crate::expr::{
    Arm, BoolOpKind, Expr, ExprNode, InterpPart, IrHint, LValue, Literal, OpAssignOp, Pattern,
};

use crate::emit::shared::truth::OrLeft;
use super::naming::{camel, type_name};
use super::ty::{kotlin_ty, storage_ty};

type RawMethod = std::rc::Rc<crate::dialect::MethodDef>;
type RawMethodKey = (String, String, bool);

// None denotes a local reassigned between incompatible projections.
type WriterProjections = HashMap<crate::Symbol, Option<String>>;

#[derive(Default)]
pub(super) struct WriterPlan {
    locals: WriterProjections,
    // Use the receiver reaching each argument, not the last assignment
    // visited by the emitter (it may be in a mutually exclusive branch).
    writes: HashMap<crate::span::Span, Option<crate::Ty>>,
}

thread_local! {
    /// Local names already declared in the current method body (so the
    /// first `Assign` emits `val`/`var` and later ones emit bare `=`).
    static DECLARED: RefCell<HashSet<String>> = RefCell::new(HashSet::default());
    // Not a `next` read as the lambda's return: inside a `for` it is `continue`, and only there
    static LOOP_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Local names assigned more than once → declared `var` (else `val`).
    static REASSIGNED: RefCell<HashSet<String>> = RefCell::new(HashSet::default());
    static WRITERS: RefCell<WriterPlan> = RefCell::new(WriterPlan::default());
    /// For locals first assigned `nil`, the nullable Kotlin type taken
    /// from a later non-nil assignment — so `var x = null` (which Kotlin
    /// infers as `Nothing?`) becomes `var x: T? = null`.
    static NIL_TYPES: RefCell<HashMap<String, String>> = RefCell::new(HashMap::default());
    /// For locals first assigned an empty `{}`/`[]`, the element type
    /// inferred from later `map[k]=v` / `list << x` — so the empty literal
    /// gets a precise declared type instead of `<Any?>`.
    static CONTAINER_TYPES: RefCell<HashMap<String, String>> = RefCell::new(HashMap::default());
    /// When set, `return` emits `return@<label>` — used for `initialize`
    /// bodies wrapped in `run { }` (Kotlin `init` blocks can't `return`).
    static RETURN_LABEL: RefCell<Option<&'static str>> = const { RefCell::new(None) };
    /// None denotes a Unit method. Explicit returns use the same return
    /// contract as the implicit last expression, even inside a guard.
    static RETURN_TY: RefCell<Option<crate::ty::Ty>> = const { RefCell::new(None) };
    /// camelCased names of the current class's accessor-backed properties
    /// (`attr_*` + body ivars). A zero-arg `self`-receiver send resolves to
    /// a Kotlin property read only when its name is in here; everything else
    /// is a method call needing `()`. Empty for `object`s (modules), whose
    /// self-sends are always method calls.
    static INSTANCE_PROPS: RefCell<HashSet<String>> = RefCell::new(HashSet::default());
    /// camelCased parameter names of the method currently being emitted. A
    /// zero-arg, no-receiver `Send` whose name is in here is a reference to
    /// the parameter, not a self-method call — emit the bare identifier
    /// without `()`. (The view lowerer represents a partial local like
    /// `article` as a bare implicit-self `Send` in argument position but as
    /// a `Var` in receiver position; this reconciles the two.)
    static PARAM_NAMES: RefCell<HashSet<String>> = RefCell::new(HashSet::default());
    /// Instance property name → declared `Ty`, so a `self.col = <Any?>`
    /// write (the `assign_from_row`/`initialize`/`update` column shape,
    /// where the RHS is an untyped `row[k]`/`attrs[k]` lookup) can coerce
    /// the value to the column's scalar type. Kotlin won't assign `Any?`
    /// to a `Long`/`String` slot. Set per class beside `INSTANCE_PROPS`.
    static INSTANCE_PROP_TYPES: RefCell<HashMap<String, crate::ty::Ty>> =
        RefCell::new(HashMap::default());
    /// `"Object.prop"` keys for module/object-level accessor properties
    /// (`class << self; attr_accessor :adapter` → `ActiveRecord.adapter`).
    /// A `Const`-receiver zero-arg send keyed here reads as a property
    /// (`ActiveRecord.adapter`) instead of a call. Populated by a pre-scan
    /// of all runtime classes before rendering (see
    /// `library::register_object_accessors`).
    static OBJECT_PROPS: RefCell<HashSet<String>> = RefCell::new(HashSet::default());
    /// Name of the class currently being emitted, so an implicit-self
    /// `new(attrs)` (a companion factory like `Base.create`) resolves to
    /// the Kotlin constructor `Base(attrs)`. Empty for object/module emit.
    static CURRENT_CLASS: RefCell<String> = const { RefCell::new(String::new()) };
    static CLASS_SIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Class hierarchy: simple class name → (parent simple name, instance
    /// member names). Populated by a pre-scan of every runtime + model class
    /// before any model renders, so a subclass can mark `override` on the
    /// members it inherits (Kotlin requires explicit `override`, unlike
    /// TS/Crystal). See `library::register_class_hierarchy`.
    static CLASS_HIERARCHY: RefCell<HashMap<String, (Option<String>, HashSet<String>)>> =
        RefCell::new(HashMap::default());
    /// Class simple name → camelCased names of its *zero-arg instance
    /// methods* (excludes `attr_*` / body-ivar properties). A zero-arg send
    /// to a typed-`Class` receiver whose member is in this set (walking
    /// ancestors) is a Kotlin method call and keeps its `()`; members not
    /// listed default to property-read form. Lets `article.comments`
    /// (has-many loader method) emit `article.comments()` while
    /// `article.title` (column property) stays `article.title`.
    static CLASS_INSTANCE_METHODS: RefCell<HashMap<String, HashSet<String>>> =
        RefCell::new(HashMap::default());
    /// `"Receiver.method"` → the callee's camelCased parameter names. Used
    /// to decide whether a call-site `kwargs:true` hash splats into Kotlin
    /// named arguments (`truncate(body, length = 100)`, when the keys are a
    /// subset of these params) or stays a map literal (`Broadcasts.append`,
    /// whose lone param is a `Map`). An unregistered receiver (e.g. the
    /// hand-written `Broadcasts` primitive) falls back to the map literal —
    /// the safe default.
    static METHOD_PARAMS: RefCell<HashMap<String, HashSet<String>>> =
        RefCell::new(HashMap::default());
    // A declaration without a raw parameter still hides an inherited writer.
    // Only methods that can forward a raw generic need their bodies retained.
    static RAW_METHODS: RefCell<HashMap<RawMethodKey, Option<RawMethod>>> =
        RefCell::new(HashMap::default());
    static CLASS_ARITY: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::default());
    /// Receiver and method name to RBS parameters. A hash literal passed in one of
    /// those slots is pinned to that `Hash[K, V]` instead of the
    /// blanket `<String, Any?>` — Kotlin maps are invariant, so
    /// `MutableMap<String, Any?>` is not a `MutableMap<String, String?>`.
    static METHOD_PARAM_TYS: RefCell<HashMap<String, Vec<crate::ty::Param>>> =
        RefCell::new(HashMap::default());
    /// Full `var <name>: <T> = <default>` declarations for locals whose
    /// first assignment is inside a nested scope (an `if`/loop/block) yet are
    /// also assigned at an outer level — Kotlin would scope the in-branch
    /// `var` to that branch, leaving the outer assignment unresolved. These
    /// hoist to the method top (emitted by `library::emit_method`); the
    /// names are pre-seeded into `DECLARED` so every assignment is a bare `=`.
    static HOISTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// camelCased instance-property names proven non-null by an enclosing
    /// `if (!prop.nil?)` guard — read with a `!!` so Kotlin accepts them in a
    /// non-null position (it won't smart-cast a mutable property). Scoped to
    /// the guarded branch by `emit_if`.
    static NONNULL_PROPS: RefCell<HashSet<String>> = RefCell::new(HashSet::default());
    /// camelCased `@ivar` names of the current `object`/module that hold
    /// mutable singleton state (e.g. ViewHelpers' `@slots` content_for store).
    /// In a concurrent server (Javalin dispatches each request on its own
    /// thread) such process-global state would bleed across requests, so it's
    /// emitted as a `ThreadLocal`: reads become `name.get()`, whole-reassigns
    /// `name.set(…)`. Empty for instance classes (their ivars are per-object).
    static OBJECT_TL_FIELDS: RefCell<HashSet<String>> = RefCell::new(HashSet::default());
}

/// Install the current object's thread-local field names (see
/// `OBJECT_TL_FIELDS`); empty for instance-class emit.
pub(super) fn set_object_tl_fields(names: HashSet<String>) {
    OBJECT_TL_FIELDS.with(|f| *f.borrow_mut() = names);
}

fn is_object_tl_field(name: &str) -> bool {
    OBJECT_TL_FIELDS.with(|f| f.borrow().contains(name))
}

/// Append `!!` to a property read proven non-null by an enclosing guard.
fn nonnull_read(name: String) -> String {
    if NONNULL_PROPS.with(|p| p.borrow().contains(&name)) {
        format!("{name}!!")
    } else {
        name
    }
}

/// camelCased name of a property/local read expression (`@x` or `x`), when
/// it names a known instance property — else `None`.
fn read_prop_name(e: &Expr) -> Option<String> {
    let name = match &*e.node {
        // An explicit @field always reads storage, even when a sibling
        // method with that name requires parentheses on a self send.
        ExprNode::Ivar { name } => return Some(camel(name.as_str())),
        ExprNode::Var { name, .. } => camel(name.as_str()),
        // An accessor read lowers to a zero-arg (implicit-)self send.
        ExprNode::Send { recv, method, args, .. }
            if args.is_empty()
                && matches!(recv.as_ref().map(|r| &*r.node), None | Some(ExprNode::SelfRef)) =>
        {
            camel(method.as_str())
        }
        _ => return None,
    };
    is_instance_prop(&name).then_some(name)
}

/// Properties a `<prop>.nil?` test names, when `prop` is a known instance
/// property. A bare nil-test proves the prop non-null in the *else* branch;
/// negated (`!prop.nil?`) proves it in the *then* branch.
fn nil_test_prop(e: &Expr) -> Option<String> {
    if let ExprNode::Send { recv: Some(r), method, args, .. } = &*e.node {
        if method.as_str() == "nil?" && args.is_empty() {
            return read_prop_name(r);
        }
    }
    None
}

fn negated_operand(cond: &Expr) -> Option<&Expr> {
    // Logical-not has two IR shapes: `Send{recv:None, "!", [x]}` and the
    // postfix `Send{recv:Some(x), "!", []}`. Extract the negated operand.
    match &*cond.node {
        ExprNode::Send { recv: None, method, args, .. }
            if method.as_str() == "!" && args.len() == 1 =>
        {
            Some(&args[0])
        }
        ExprNode::Send { recv: Some(r), method, args, .. }
            if method.as_str() == "!" && args.is_empty() =>
        {
            Some(r)
        }
        _ => None,
    }
}

/// Collect the props an `if` condition proves non-null in each branch:
/// `then_nn` (the cond holds) and `else_nn` (it doesn't). Handles
/// `!prop.nil?` (→ then), `prop.nil?` (→ else), and `&&` of such.
fn guarded_nonnull(cond: &Expr, then_nn: &mut Vec<String>, else_nn: &mut Vec<String>) {
    let negated = negated_operand(cond);
    if let Some(inner) = negated {
        if let Some(n) = nil_test_prop(inner) {
            then_nn.push(n);
        }
        return;
    }
    match &*cond.node {
        ExprNode::BoolOp { op: BoolOpKind::And, left, right, .. } => {
            guarded_nonnull(left, then_nn, else_nn);
            guarded_nonnull(right, then_nn, else_nn);
        }
        _ => {
            if let Some(n) = nil_test_prop(cond) {
                else_nn.push(n);
            }
        }
    }
}

/// The hoisted-var declaration lines computed for the current method (see
/// `HOISTED`), to be emitted at the top of the body.
pub(super) fn hoisted_decls() -> Vec<String> {
    HOISTED.with(|h| h.borrow().clone())
}

/// Clear the method-param registry (start of an `emit` run).
pub(super) fn reset_method_params() {
    METHOD_PARAMS.with(|m| m.borrow_mut().clear());
    METHOD_PARAM_TYS.with(|m| m.borrow_mut().clear());
    CLASS_ARITY.with(|m| m.borrow_mut().clear());
    RAW_METHODS.with(|m| m.borrow_mut().clear());
    WRITERS.with_borrow_mut(|plan| *plan = WriterPlan::default());
}

pub(super) fn class_arity(name: &str) -> Option<usize> {
    CLASS_ARITY.with(|m| m.borrow().get(name).copied())
}

pub(super) fn register_class_arity(name: &str, arity: usize) {
    CLASS_ARITY.with(|m| m.borrow_mut().insert(name.to_string(), arity));
}

/// Register `Receiver.method` → its camelCased parameter names.
pub(super) fn register_method_params(receiver: &str, method: &str, params: HashSet<String>) {
    METHOD_PARAMS.with(|m| {
        m.borrow_mut().insert(format!("{receiver}.{}", camel(method)), params);
    });
}

pub(super) fn register_method_param_tys(receiver: &str, method: &str, params: &[crate::ty::Param]) {
    METHOD_PARAM_TYS.with(|m| {
        m.borrow_mut().insert(format!("{receiver}.{}", camel(method)), params.to_vec());
    });
}

pub(super) fn register_raw_method(receiver: &str, method: &crate::dialect::MethodDef) {
    let class_side = method.receiver == crate::dialect::MethodReceiver::Class;
    let key = (receiver.to_owned(), method.name.as_str().to_owned(), class_side);
    let body = if let Some(crate::Ty::Fn(sig)) = &method.signature
        && sig.params.iter().any(|p| matches!(&*p.ty, crate::Ty::Class { id, args }
            if args.is_empty() && class_arity(&type_name(id.0.as_str())).is_some()))
    {
        Some(std::rc::Rc::new(method.clone()))
    } else {
        None
    };
    RAW_METHODS.with(|m| m.borrow_mut().insert(key, body));
}

/// Resolve to the declaring class, keeping instance and singleton methods
/// separate even when only one side accepts a raw generic.
fn raw_method(receiver: &str, method: &str, class_side: bool) -> Option<(RawMethodKey, RawMethod)> {
    let mut key = (receiver.to_owned(), method.to_owned(), class_side);
    CLASS_HIERARCHY.with_borrow(|classes| RAW_METHODS.with_borrow(|methods| {
        // At most one visit per class is needed even for a malformed cycle.
        for _ in 0..=classes.len() {
            if let Some(entry) = methods.get(&key) {
                return entry.clone().map(|m| (key, m));
            }
            key.0 = classes.get(&key.0)?.0.clone()?;
        }
        None
    }))
}

fn class_side_call(recv: Option<&Expr>) -> bool {
    match recv.map(|r| &*r.node) {
        Some(ExprNode::Const { .. }) => true,
        None | Some(ExprNode::SelfRef) => CLASS_SIDE.with(|c| c.get()),
        _ => false,
    }
}

// Both the keyword names and the storage types must come from the same
// Ruby method, including self.foo and implicit foo in a companion.
fn parameter_entry<'a, T>(
    table: &'a HashMap<String, T>, receiver: &str, method: &str, class_side: bool,
) -> Option<&'a T> {
    if class_side && let Some(entry) = table.get(&format!("{receiver}.{}", camel(&format!("self.{method}")))) {
        return Some(entry);
    }
    table.get(&format!("{receiver}.{}", camel(method)))
}

fn method_params_lookup(receiver: &str, method: &str, class_side: bool) -> Option<HashSet<String>> {
    METHOD_PARAMS.with(|m| parameter_entry(&m.borrow(), receiver, method, class_side).cloned())
}

/// Resolve the callee's parameter names for a `recv.method` (or self-send)
/// call: a `Const` receiver keys directly; a `self`/implicit receiver walks
/// the current class up its ancestor chain (so a controller's `this.render`
/// finds `ActionControllerBase.render`). `None` if unregistered.
fn call_receiver_ty(recv: Option<&Expr>) -> Option<&crate::Ty> {
    let ty = recv?.ty.as_ref()?;
    // A conditional rebind can join Box and Box<Integer>. They still
    // dispatch to the same writer. Use the raw arm for input inference
    // only when every alternative has the same generic owner.
    if let crate::Ty::Union { variants } = ty
        && let Some(raw @ crate::Ty::Class { id, .. }) = variants.iter().find(|t|
            matches!(t, crate::Ty::Class { args, .. } if args.is_empty()))
        && class_arity(&type_name(id.0.as_str())).is_some()
        && variants.iter().all(|t| matches!(t, crate::Ty::Class { id: other, .. } if other == id))
    {
        return Some(raw);
    }
    // A raw local filled with ||= can still have a nullable IR type
    // after Kotlin has smart-cast it to its non-null class.
    if let class @ crate::Ty::Class { id, args } = ty.peel_nilable()
        && args.is_empty() && class_arity(&type_name(id.0.as_str())).is_some()
    {
        return Some(class);
    }
    Some(ty)
}

fn method_params_for(recv: Option<&Expr>, method: &str, class_side: bool) -> Option<HashSet<String>> {
    match recv.map(|r| &*r.node) {
        Some(ExprNode::Const { path }) => {
            let name = type_name(&path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::"));
            method_params_lookup(&name, method, class_side)
        }
        None | Some(ExprNode::SelfRef) => {
            method_params_up_chain(CURRENT_CLASS.with(|c| c.borrow().clone()), method, class_side)
        }
        // Typed value receiver — `@controller.render("err", status:
        // :unprocessable_entity)` in a test body. The annotation names
        // the class just as well as a Const does; without this arm every
        // kwarg call through a local or ivar falls back to a map literal
        // and fails to typecheck against the real parameter list. The
        // ancestor walk matters here too: the method is usually the
        // framework base's, not the stand-in subclass's.
        _ => match call_receiver_ty(recv) {
            Some(crate::ty::Ty::Class { id, .. }) => {
                method_params_up_chain(type_name(id.0.as_str()), method, false)
            }
            _ => None,
        },
    }
}

/// Walk `start` up `CLASS_HIERARCHY` looking for a registered parameter
/// list for `method`. Depth-capped against a malformed cycle.
fn method_params_up_chain(start: String, method: &str, class_side: bool) -> Option<HashSet<String>> {
    let mut cur = Some(start);
    let mut guard = 0;
    while let Some(c) = cur {
        guard += 1;
        if c.is_empty() || guard > 32 {
            break;
        }
        if let Some(p) = method_params_lookup(&c, method, class_side) {
            return Some(p);
        }
        cur = CLASS_HIERARCHY.with(|h| h.borrow().get(&c).and_then(|(parent, _)| parent.clone()));
    }
    None
}

/// Register a class's zero-arg instance-method names (camelCased) for the
/// typed-receiver call-vs-property decision. See `CLASS_INSTANCE_METHODS`.
pub(super) fn register_extension(owner: &str, method: String) {
    CLASS_INSTANCE_METHODS.with_borrow_mut(|methods| {
        methods.entry(owner.to_owned()).or_default().insert(method);
    });
}

pub(super) fn register_instance_methods(name: &str, methods: HashSet<String>) {
    CLASS_INSTANCE_METHODS.with(|m| m.borrow_mut().insert(name.to_string(), methods));
}

/// True when `method` (camelCased) is a known zero-arg instance method of
/// `class_name` or any ancestor.
/// The declared `Ty` of an instance property by camelCased name (incl.
/// body-ivar types plumbed in by `emit_library_class`); `None` if unknown.
fn instance_prop_ty(name: &str) -> Option<crate::ty::Ty> {
    INSTANCE_PROP_TYPES.with(|t| t.borrow().get(&camel(name)).cloned())
}

/// A receiver's effective element-container kind: its own `Ty` (through a
/// nullable `Union`), or — for a bare `@ivar`/local read — the declared type
/// of the same-named instance property. Lets `data.keys`/`data.length`
/// dispatch as a Map when `data` is a `Hash`-typed body ivar whose read node
/// carries no precise type.
fn recv_is_hash(r: &Expr) -> bool {
    if ty_is(r.ty.as_ref(), |t| matches!(t, crate::ty::Ty::Hash { .. })) {
        return true;
    }
    matches!(&*r.node,
        ExprNode::Ivar { name } | ExprNode::Var { name, .. }
            if matches!(instance_prop_ty(name.as_str()), Some(crate::ty::Ty::Hash { .. })))
}

fn recv_is_array(r: &Expr) -> bool {
    if ty_is(r.ty.as_ref(), |t| matches!(t, crate::ty::Ty::Array { .. })) {
        return true;
    }
    matches!(&*r.node,
        ExprNode::Ivar { name } | ExprNode::Var { name, .. }
            if matches!(instance_prop_ty(name.as_str()), Some(crate::ty::Ty::Array { .. })))
}

/// Elem type of an Array-typed receiver (ivar field table or
/// expression ty), peeling a nullable outer `Array[T]?`.
fn array_elem_ty(r: &Expr) -> Option<crate::ty::Ty> {
    // Property types apply only to `@ivar` — a local `Var` that
    // shadows must keep `r.ty` (nullable elem vs non-nullable prop).
    let from_prop = match &*r.node {
        ExprNode::Ivar { name } => instance_prop_ty(name.as_str()),
        _ => None,
    };
    let array_ty = from_prop.as_ref().or(r.ty.as_ref());
    match array_ty {
        Some(crate::ty::Ty::Array { elem }) => Some((**elem).clone()),
        Some(crate::ty::Ty::Union { variants }) => variants.iter().find_map(|t| match t {
            crate::ty::Ty::Array { elem } => Some((**elem).clone()),
            _ => None,
        }),
        _ => None,
    }
}

/// `String?` into `MutableList<String>` (HeaderStore `@vals << value`
/// after `header_value_ok?` rejects nil). Kotlin rejects the mismatch;
/// coalesce to `""` so the write typechecks. Non-string / already-
/// matching shapes pass through unchanged.
fn coerce_list_elem_arg(recv: &Expr, arg: &Expr, arg_s: &str) -> String {
    let Some(elem) = array_elem_ty(recv) else {
        return arg_s.to_string();
    };
    let elem_is_plain_str = matches!(elem, crate::ty::Ty::Str | crate::ty::Ty::Sym);
    let arg_nilable_str = matches!(
        arg.ty.as_ref(),
        Some(crate::ty::Ty::Union { variants })
            if variants.len() == 2
                && variants.iter().any(|v| matches!(v, crate::ty::Ty::Nil))
                && variants
                    .iter()
                    .any(|v| matches!(v, crate::ty::Ty::Str | crate::ty::Ty::Sym))
    );
    if elem_is_plain_str && arg_nilable_str {
        format!("({arg_s}) ?: \"\"")
    } else {
        arg_s.to_string()
    }
}

/// Ruby's `Module#<` family. `RecordNotFound < StandardError` is a
/// subclass test over two class objects, not a value comparison — the
/// classifier hands it back as [`CmpCase::ClassSubclass`] and every
/// target renders it its own way (Crystal infix, TS prototype chain).
///
/// Kotlin's answer is the JVM's: `Parent::class.java.isAssignableFrom
/// (Child::class.java)`, which covers classes and interfaces alike and
/// needs no `kotlin-reflect` dependency. `isAssignableFrom` is
/// reflexive, so the strict operators (`<`, `>`) pair it with an
/// identity guard to match Ruby.
///
/// Returns `None` — falling through to native infix — unless both
/// operands are literal constant references, the only shape that can
/// name a class literal.
fn emit_class_relation(recv: &Expr, method: &str, arg: &Expr) -> Option<String> {
    if !matches!(method, "<" | "<=" | ">" | ">=") {
        return None;
    }
    use crate::emit::shared::cmp::{classify_cmp, CmpCase};
    if !matches!(classify_cmp(recv, arg), CmpCase::ClassSubclass) {
        return None;
    }
    let (sub, sup) = if matches!(method, "<" | "<=") { (recv, arg) } else { (arg, recv) };
    let (ExprNode::Const { path: sub_path }, ExprNode::Const { path: sup_path }) =
        (&*sub.node, &*sup.node)
    else {
        return None;
    };
    let sub = format!("{}::class.java", class_relation_ref(sub_path));
    let sup = format!("{}::class.java", class_relation_ref(sup_path));
    // Strictness via a second `isAssignableFrom` rather than `sub != sup`:
    // the two operands are differently-parameterized `Class<…>` types, and
    // Kotlin rejects equality between types it can prove disjoint.
    Some(if matches!(method, "<" | ">") {
        format!("({sup}.isAssignableFrom({sub}) && !{sub}.isAssignableFrom({sup}))")
    } else {
        format!("({sup}.isAssignableFrom({sub}))")
    })
}

/// Name a class for a `::class.java` position. Mirrors the parent-clause
/// mapping in `library::emit_library_class`: Ruby's error roots have no
/// Kotlin analog, so a `< StandardError` transpile extends
/// `RuntimeException` and that is what the relation must name.
fn class_relation_ref(path: &[crate::ident::Symbol]) -> String {
    let joined = path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::");
    let named = type_name(&joined);
    match named.as_str() {
        "StandardError" | "RuntimeError" => "RuntimeException".to_string(),
        _ => named,
    }
}

/// Does the receiver's own class (or an ancestor) declare `method`? Used
/// to keep a transpiled class's real method from being rewritten into a
/// Kotlin stdlib idiom of the same Ruby name.
fn recv_declares_method(r: &Expr, method: &str) -> bool {
    let Some(crate::ty::Ty::Class { id, .. }) = r.ty.as_ref().map(|t| t.peel_nilable()) else {
        return false;
    };
    is_instance_method_of(&type_name(id.0.as_str()), method)
}

fn is_instance_method_of(class_name: &str, method: &str) -> bool {
    let cm = camel(method);
    let mut cur = Some(class_name.to_string());
    let mut guard = 0;
    while let Some(name) = cur {
        guard += 1;
        if guard > 32 {
            break;
        }
        let found = CLASS_INSTANCE_METHODS.with(|m| {
            m.borrow().get(&name).map(|set| set.contains(&cm)).unwrap_or(false)
        });
        if found {
            return true;
        }
        cur = CLASS_HIERARCHY
            .with(|h| h.borrow().get(&name).and_then(|(parent, _)| parent.clone()));
    }
    false
}

/// The simple class name of a receiver expression's type, when it's a
/// `Ty::Class` (its last `::` segment). Used to consult the instance-method
/// registry for the call-vs-property decision.
fn receiver_class_name(r: &Expr) -> Option<String> {
    // An ivar reads as `T | nil` until `initialize` assigns it.
    match r.ty.as_ref()?.peel_nilable() {
        crate::ty::Ty::Class { id, .. } => Some(type_name(id.0.as_str())),
        _ => None,
    }
}

/// Clear the class-hierarchy registry (start of an `emit` run).
pub(super) fn reset_class_hierarchy() {
    CLASS_HIERARCHY.with(|h| h.borrow_mut().clear());
    CLASS_INSTANCE_METHODS.with_borrow_mut(|methods| methods.clear());
}

/// Register a class's parent + instance-member-name set for override
/// resolution. `members` are the camelCased instance member names
/// (`[]`→`get`, `[]=`→`set`).
pub(super) fn register_class_hierarchy(name: &str, parent: Option<&str>, members: HashSet<String>) {
    CLASS_HIERARCHY
        .with(|h| h.borrow_mut().insert(name.to_string(), (parent.map(str::to_string), members)));
}

pub(super) fn inherits_from(owner: &str, ancestor: &str) -> bool {
    CLASS_HIERARCHY.with_borrow(|classes| {
        let mut current = owner;
        for _ in 0..classes.len() {
            let Some((Some(parent), _)) = classes.get(current) else { break };
            if parent == ancestor { return true }
            current = parent;
        }
        false
    })
}

/// The instance member names visible from `class_name` upward — its own
/// members unioned with all ancestors'. Call with a class's *parent* name
/// to get the set a member must be in to need an `override` modifier.
/// Unknown classes (e.g. `RuntimeException`) contribute nothing.
pub(super) fn ancestor_members(class_name: &str) -> HashSet<String> {
    let mut out = HashSet::default();
    let mut cur = Some(class_name.to_string());
    let mut guard = 0;
    while let Some(name) = cur {
        guard += 1;
        if guard > 32 {
            break; // cycle guard
        }
        let next = CLASS_HIERARCHY.with(|h| {
            h.borrow().get(&name).map(|(parent, members)| {
                out.extend(members.iter().cloned());
                parent.clone()
            })
        });
        match next {
            Some(parent) => cur = parent,
            None => break,
        }
    }
    out
}

/// The instance *property* names visible from `class_name` upward — each
/// ancestor's members minus its methods. A controller's `self.request_format`
/// (a property defined on `ActionController::Base`) must read as a property,
/// not a `()` call, even though it isn't in the subclass's own prop set.
pub(super) fn ancestor_props(class_name: &str) -> HashSet<String> {
    let mut out = HashSet::default();
    let mut cur = Some(class_name.to_string());
    let mut guard = 0;
    while let Some(name) = cur {
        guard += 1;
        if guard > 32 {
            break;
        }
        let (members, parent) = CLASS_HIERARCHY.with(|h| {
            h.borrow()
                .get(&name)
                .map(|(p, m)| (m.clone(), p.clone()))
                .unwrap_or_default()
        });
        let methods = CLASS_INSTANCE_METHODS.with(|m| m.borrow().get(&name).cloned().unwrap_or_default());
        out.extend(members.into_iter().filter(|m| !methods.contains(m)));
        cur = parent;
    }
    out
}

/// Set the class name used to resolve implicit-self `new` (see
/// `CURRENT_CLASS`); `""` disables the rewrite.
pub(super) fn set_current_class(name: &str) {
    CURRENT_CLASS.with(|c| *c.borrow_mut() = name.to_string());
}

/// Clear the object-accessor registry (start of an `emit` run).
pub(super) fn reset_object_accessors() {
    OBJECT_PROPS.with(|p| p.borrow_mut().clear());
}

/// Register `Object.prop` as a module/object-level property read.
pub(super) fn register_object_accessor(object: &str, prop: &str) {
    OBJECT_PROPS.with(|p| p.borrow_mut().insert(format!("{object}.{}", camel(prop))));
}

fn is_object_prop(object: &str, method: &str) -> bool {
    OBJECT_PROPS.with(|p| p.borrow().contains(&format!("{object}.{}", camel(method))))
}

/// Install the current class's property-name set (see `INSTANCE_PROPS`).
/// Called by `library::emit_library_class` before emitting method bodies;
/// reset to empty for `object`/module emission.
pub(super) fn set_instance_props(props: HashSet<String>) {
    INSTANCE_PROPS.with(|p| *p.borrow_mut() = props);
}

/// Install the current class's property name → `Ty` map (see
/// `INSTANCE_PROP_TYPES`); empty for object/module emission.
pub(super) fn set_instance_prop_types(types: HashMap<String, crate::ty::Ty>) {
    INSTANCE_PROP_TYPES.with(|t| *t.borrow_mut() = types);
}

/// The coercion target for a `self.<prop> = …` write: the prop's declared
/// `Ty` when it's a scalar column type (`Long`/`String`/…) the emitter can
/// convert an `Any?` value into. Returns `None` for `Any?`/object props (no
/// coercion) and unknown props.
fn instance_prop_scalar_ty(method: &str) -> Option<crate::ty::Ty> {
    use crate::ty::Ty;
    INSTANCE_PROP_TYPES.with(|t| {
        t.borrow().get(&camel(method)).and_then(|ty| match ty {
            Ty::Int | Ty::Float | Ty::Str | Ty::Sym | Ty::Bool => Some(ty.clone()),
            _ => None,
        })
    })
}

fn is_instance_prop(method: &str) -> bool {
    INSTANCE_PROPS.with(|p| p.borrow().contains(&camel(method)))
}

/// Install the current method's parameter-name set (see `PARAM_NAMES`).
/// Called by `library::emit_method` (and the `init`-block path) before the
/// body renders.
pub(super) fn set_param_names(names: HashSet<String>) {
    PARAM_NAMES.with(|p| *p.borrow_mut() = names);
}

fn is_param(method: &str) -> bool {
    PARAM_NAMES.with(|p| p.borrow().contains(&camel(method)))
}

/// Set the active labeled-return target (`None` = plain `return`).
pub(super) fn set_return_label(label: Option<&'static str>) {
    RETURN_LABEL.with(|r| *r.borrow_mut() = label);
}

pub(super) fn set_return_ty(ty: Option<&crate::ty::Ty>) {
    RETURN_TY.with(|r| *r.borrow_mut() = ty.cloned());
}

fn writer_projection<'a>(e: &Expr, types: &'a WriterProjections) -> Option<&'a String> {
    match &*e.node {
        ExprNode::Var { name, .. } => types.get(name)?.as_ref(),
        ExprNode::If { then_branch, else_branch, .. } => {
            let yes = writer_projection(then_branch, types)?;
            let no = writer_projection(else_branch, types)?;
            (yes == no).then_some(yes)
        }
        ExprNode::Case { arms, .. } => {
            let first = writer_projection(&arms.first()?.body, types)?;
            arms.iter().all(|arm| writer_projection(&arm.body, types) == Some(first)).then_some(first)
        }
        ExprNode::Seq { exprs } => writer_projection(exprs.last()?, types),
        _ => None,
    }
}

/// Keep the inferred projection if every assignment agrees. Otherwise
/// start with a star projection and let Kotlin smart-cast each assignment.
pub(super) fn set_raw_aliases(body: &Expr, mut plan: WriterPlan) {
    fn visit(e: &Expr, types: &mut WriterProjections) {
        e.node.for_each_child(&mut |child| visit(child, types));
        if let ExprNode::Assign { target: LValue::Var { name, .. }, value }
            | ExprNode::OpAssign { target: LValue::Var { name, .. }, op: OpAssignOp::OrOr, value } = &*e.node
        {
            let source = writer_projection(value, types).cloned().or_else(|| {
                let receiver @ crate::Ty::Class { args, id } = value.ty.as_ref()? else { return None };
                if args.is_empty() || class_arity(&type_name(id.0.as_str())).is_none() { return None; }
                Some(kotlin_ty(receiver))
            });
            let Some(source) = source else { return };
            types.entry(name.clone()).and_modify(|previous| {
                if previous.as_ref().is_some_and(|p| p != &source) {
                    *previous = None;
                }
            }).or_insert(Some(source));
        }
    }
    if !plan.locals.is_empty() {
        visit(body, &mut plan.locals);
    }
    WRITERS.with_borrow_mut(|current| *current = plan);
}

/// Reset per-method local-decl tracking and pre-scan the body for
/// reassignment counts. Called by `library::emit_method` before the body
/// is rendered.
pub(super) fn begin_method(body: &Expr, class_side: bool) {
    CLASS_SIDE.with(|c| c.set(class_side));
    let mut counts: HashMap<String, usize> = HashMap::default();
    let mut nil_types: HashMap<String, String> = HashMap::default();
    count_assigns(body, &mut counts, &mut nil_types);
    DECLARED.with(|d| d.borrow_mut().clear());
    REASSIGNED.with(|r| {
        let mut set = r.borrow_mut();
        set.clear();
        for (name, n) in counts {
            if n > 1 {
                set.insert(name);
            }
        }
    });
    NIL_TYPES.with(|t| *t.borrow_mut() = nil_types);
    set_return_label(None);

    let mut container_types: HashMap<String, String> = HashMap::default();
    scan_container_types(body, &mut container_types);
    CONTAINER_TYPES.with(|t| *t.borrow_mut() = container_types);

    // Locals first assigned in a nested scope but also assigned higher up
    // must hoist to the method top (else the in-branch `var` is out of scope
    // for the outer assignment). Pre-seed `DECLARED` so all their writes are
    // bare, and stash the declaration lines for `emit_method` to prepend.
    let hoist = scan_hoist(body);
    DECLARED.with(|d| {
        let mut set = d.borrow_mut();
        for (n, _) in &hoist {
            set.insert(n.clone());
        }
    });
    HOISTED.with(|h| {
        *h.borrow_mut() =
            hoist.iter().map(|(n, ty)| format!("var {n}: {ty} = {}", kt_default(ty))).collect();
    });
}

/// Default initializer for a Kotlin type *name* (string form), for hoisted
/// `var` declarations. Nullable types and unknowns default to `null`.
fn kt_default(ty: &str) -> &'static str {
    match ty {
        "Long" | "Int" => "0L",
        "Double" => "0.0",
        "Boolean" => "false",
        "String" => "\"\"",
        _ if ty.ends_with('?') => "null",
        _ if ty.starts_with("MutableList") => "mutableListOf()",
        _ if ty.starts_with("MutableMap") => "mutableMapOf()",
        _ => "null",
    }
}

/// Locals needing top-of-method hoisting (`emit::shared::hoist`), as
/// `(name, kotlin_ty)` pairs, the type taken from the first assignment's
/// value.
fn scan_hoist(body: &Expr) -> Vec<(String, String)> {
    crate::emit::shared::hoist::hoisted_locals(body)
        .into_iter()
        .map(|h| {
            let ty = match h.tys.first() {
                Some(Some(t)) => kotlin_ty(t),
                _ => "Any?".to_string(),
            };
            (camel(&h.name), ty)
        })
        .collect()
}

/// Infer element types for empty-container locals from how they're later
/// populated: `map[k] = v` → `MutableMap<K, V>`; `list << x` → `MutableList<E>`.
fn scan_container_types(e: &Expr, out: &mut HashMap<String, String>) {
    // Element/key/value types from writes. The IR types array-index reads
    // conservatively as nilable (Ruby OOB → nil), but Kotlin's list/map
    // operators return non-null, so strip the top-level nullability.
    let nn = |ty: Option<&crate::ty::Ty>| -> String {
        match ty {
            Some(crate::ty::Ty::Union { variants }) => {
                let nn: Vec<&crate::ty::Ty> =
                    variants.iter().filter(|t| !matches!(t, crate::ty::Ty::Nil)).collect();
                if nn.len() == 1 {
                    kotlin_ty(nn[0])
                } else {
                    "Any?".to_string()
                }
            }
            Some(t) => kotlin_ty(t),
            None => "Any?".to_string(),
        }
    };
    match &*e.node {
        ExprNode::Assign { target: LValue::Index { recv, index }, value } => {
            if let ExprNode::Var { name, .. } = &*recv.node {
                out.entry(camel(name.as_str()))
                    .or_insert(format!("MutableMap<{}, {}>", nn(index.ty.as_ref()), nn(value.ty.as_ref())));
            }
        }
        ExprNode::Send { recv: Some(r), method, args, .. }
            if matches!(method.as_str(), "<<" | "add" | "push" | crate::emit::shared::core_calls::APPEND_VALUE) && !args.is_empty() =>
        {
            if let ExprNode::Var { name, .. } = &*r.node {
                out.entry(camel(name.as_str()))
                    .or_insert(format!("MutableList<{}>", nn(args[0].ty.as_ref())));
            }
        }
        // `map[k] = v` lowered as a Send `[]=`.
        ExprNode::Send { recv: Some(r), method, args, .. }
            if method.as_str() == "[]=" && args.len() == 2 =>
        {
            if let ExprNode::Var { name, .. } = &*r.node {
                out.entry(camel(name.as_str()))
                    .or_insert(format!("MutableMap<{}, {}>", nn(args[0].ty.as_ref()), nn(args[1].ty.as_ref())));
            }
        }
        _ => {}
    }
    for child in children(e) {
        scan_container_types(child, out);
    }
}

fn count_assigns(
    e: &Expr,
    counts: &mut HashMap<String, usize>,
    nil_types: &mut HashMap<String, String>,
) {
    // A compound assignment always mutates → force `var`.
    if let ExprNode::OpAssign { target: LValue::Var { name, .. }, .. } = &*e.node {
        *counts.entry(camel(name.as_str())).or_insert(0) += 2;
    }
    // `buf << x` on a String local rebinds it (`buf += x`), so it is a `var` too
    if let ExprNode::Send { recv: Some(r), method, args, .. } = &*e.node
        && matches!(method.as_str(), "<<" | crate::emit::shared::core_calls::APPEND_VALUE)
        && !args.is_empty()
        && let ExprNode::Var { name, .. } = &*r.node
        && matches!(r.ty.as_ref().map(|t| t.peel_nilable()), Some(crate::ty::Ty::Str))
    {
        *counts.entry(camel(name.as_str())).or_insert(0) += 2;
    }
    if let ExprNode::Assign { target: LValue::Var { name, .. }, value } = &*e.node {
        let cn = camel(name.as_str());
        *counts.entry(cn.clone()).or_insert(0) += 1;
        // Record the first non-nil assigned type so a `nil`-first local
        // gets a real nullable declaration type.
        if !nil_types.contains_key(&cn) {
            if let Some(ty) = value.ty.as_ref() {
                if !matches!(ty, crate::ty::Ty::Nil) {
                    let mut kt = kotlin_ty(ty);
                    if !kt.ends_with('?') {
                        kt.push('?');
                    }
                    nil_types.insert(cn, kt);
                }
            }
        }
    }
    for child in children(e) {
        count_assigns(child, counts, nil_types);
    }
}

/// Shallow child-expression walk — enough for the assignment pre-scan.
fn children(e: &Expr) -> Vec<&Expr> {
    let mut v = Vec::new();
    match &*e.node {
        ExprNode::Seq { exprs } => v.extend(exprs.iter()),
        // A branch inside a returned collection can write a parameter
        // that is read again by a later element.
        ExprNode::Array { elements, .. } => v.extend(elements.iter()),
        ExprNode::Hash { entries, .. } => {
            for (key, value) in entries { v.extend([key, value]); }
        }
        ExprNode::If { cond, then_branch, else_branch } => {
            v.push(cond);
            v.push(then_branch);
            v.push(else_branch);
        }
        ExprNode::While { cond, body, .. } => {
            v.push(cond);
            v.push(body);
        }
        ExprNode::Assign { value, .. } | ExprNode::OpAssign { value, .. } => v.push(value),
        ExprNode::Case { scrutinee, arms } => {
            v.push(scrutinee);
            for a in arms {
                v.push(&a.body);
            }
        }
        ExprNode::Send { recv, args, block, .. } => {
            if let Some(r) = recv {
                v.push(r);
            }
            v.extend(args.iter());
            if let Some(b) = block {
                v.push(b);
            }
        }
        ExprNode::BoolOp { left, right, .. } => {
            v.push(left);
            v.push(right);
        }
        ExprNode::Return { value } | ExprNode::Raise { value } => v.push(value),
        ExprNode::Lambda { body, .. } => v.push(body),
        ExprNode::BeginRescue { body, rescues, else_branch, ensure, .. } => {
            v.push(body);
            v.extend(rescues.iter().map(|r| &r.body));
            v.extend(else_branch.as_deref());
            v.extend(ensure.as_deref());
        }
        _ => {}
    }
    v
}

/// Render a Kotlin value expression after shared primitive and string-builder selection.
pub fn emit_expr(e: &Expr) -> String {
    if let Some(s) = crate::emit::shared::utf8_chr::emit(e, crate::emit::shared::utf8_chr::Target::Kotlin, emit_expr) {
        return s;
    }
    if let Some(s) = crate::emit::shared::string_bytes::emit(e, crate::emit::shared::string_bytes::Target::Kotlin, emit_expr) {
        return s;
    }
    if let Some(s) = try_string_builder(e) {
        return s;
    }
    if let Some(s) = super::core_calls::emit(e) {
        return s;
    }
    emit_node(&e.node, e)
}

/// The view lowerer builds HTML by accumulating into a string buffer
/// (`io = String.new; io << chunk; …; io`), tagging the three sites with
/// `IrHint`s. Kotlin uses a `StringBuilder`:
///   - `Init`   `io = String.new`  → `val io = StringBuilder()`
///   - `Append` `io << chunk`      → `io.append(chunk)`
///   - `Result` terminal `io`      → `io.toString()`
/// Mirrors `crystal::expr::try_string_builder`. Non-hinted sites fall
/// through to the normal node emit.
fn try_string_builder(e: &Expr) -> Option<String> {
    match e.hint().as_ref()? {
        IrHint::MutableStringLiteral | IrHint::FrozenStringLiteral => None, // emitted as the plain literal
        IrHint::StrictLambdaBlock | IrHint::TakesRowApart => None,
        IrHint::StringBuilderInit => {
            if let ExprNode::Assign { target: LValue::Var { name, .. }, .. } = &*e.node {
                return Some(format!("val {} = StringBuilder()", camel(name.as_str())));
            }
            None
        }
        IrHint::StringBuilderAppend => {
            if let ExprNode::Send { recv: Some(r), method, args, .. } = &*e.node {
                if method.as_str() == "<<" && args.len() == 1 {
                    if let ExprNode::Var { name, .. } = &*r.node {
                        return Some(format!(
                            "{}.append({})",
                            camel(name.as_str()),
                            emit_expr(&args[0])
                        ));
                    }
                }
            }
            None
        }
        IrHint::StringBuilderResult => {
            if let ExprNode::Var { name, .. } = &*e.node {
                return Some(format!("{}.toString()", camel(name.as_str())));
            }
            None
        }
    }
}

pub fn emit_expr_for_runtime(e: &Expr) -> String {
    emit_expr(e)
}

/// Emit a top-level constant's value. A non-empty hash/array literal drops
/// its explicit type args so Kotlin infers the precise element type (e.g.
/// `STATUS_CODES` is `MutableMap<String, Long>`). Safe for a constant — it's
/// never passed where map/list invariance against `Any?` would bite.
pub fn emit_constant_for_runtime(e: &Expr) -> String {
    match &*e.node {
        ExprNode::Hash { entries, .. } if !entries.is_empty() => emit_hash_inferred(entries),
        ExprNode::Array { elements, .. } if !elements.is_empty() => {
            let els: Vec<String> = elements.iter().map(emit_expr).collect();
            format!("mutableListOf({})", els.join(", "))
        }
        _ => emit_expr(e),
    }
}

fn indent(s: &str) -> String {
    s.lines()
        .map(|l| if l.is_empty() { String::new() } else { format!("    {l}") })
        .collect::<Vec<_>>()
        .join("\n")
}

// An unbounded T can hold null or false. Keep the operand's type and
// evaluate it once, without calling equals(false) on a user object.
fn generic_truthy(value: &str) -> String {
    format!("({value}).takeUnless {{ it is Boolean && !it }}")
}

fn is_type_parameter(e: &Expr) -> bool {
    fn has_param(ty: &crate::ty::Ty) -> bool {
        match ty {
            crate::ty::Ty::TypeParam { .. } => true,
            crate::ty::Ty::Union { variants } => variants.iter().any(has_param),
            _ => false,
        }
    }
    e.ty.as_ref().is_some_and(has_param)
}

/// A Ruby argument typed as Any? cannot be used directly as a Kotlin
/// Boolean. Only nil and false fail the test, even for zero or empty text.
fn emit_condition(cond: &Expr) -> String {
    // Keep the normal expression renderer for entirely typed conditions.
    fn dynamic(e: &Expr) -> Option<String> {
        if let Some(inner) = negated_operand(e) {
            return dynamic(inner).map(|test| format!("!({test})"));
        }
        if let ExprNode::BoolOp { op, left, right, .. } = &*e.node {
            let (l, r) = (dynamic(left), dynamic(right));
            if l.is_none() && r.is_none() {
                return None;
            }
            let operator = match op { BoolOpKind::And => "&&", BoolOpKind::Or => "||" };
            let l = l.unwrap_or_else(|| emit_expr(left));
            let r = r.unwrap_or_else(|| emit_expr(right));
            return Some(format!("(({l}) {operator} ({r}))"));
        }
        if is_type_parameter(e) {
            return Some(format!("{} != null", generic_truthy(&emit_expr(e))));
        }
        if matches!(e.ty, None | Some(crate::ty::Ty::Untyped | crate::ty::Ty::Var { .. }))
            && matches!(&*e.node, ExprNode::Var { name, .. } if is_param(name.as_str()) || super::relation::bound_input(&e.span))
        {
            // Calling equals(false) on a Ruby object could run arbitrary user code.
            let value = emit_expr(e);
            return Some(format!("({value} != null && ({value} as? Boolean) != false)"));
        }
        None
    }
    dynamic(cond).unwrap_or_else(|| emit_expr(cond))
}

fn is_empty_branch(e: &Expr) -> bool {
    matches!(&*e.node, ExprNode::Seq { exprs } if exprs.is_empty())
        || matches!(&*e.node, ExprNode::Lit { value: Literal::Nil })
}

fn emit_node(n: &ExprNode, e: &Expr) -> String {
    match n {
        ExprNode::Lit { value } => emit_literal(value),
        ExprNode::Var { name, .. } => nonnull_read(camel(name.as_str())),
        // Instance variable → property reference. A thread-local singleton
        // field reads through `.get()`.
        ExprNode::Ivar { name } => {
            let n = camel(name.as_str());
            let shadowed = is_param(name.as_str()) || DECLARED.with_borrow(|names| names.contains(&n));
            let read = if is_object_tl_field(&n) {
                let owner = if shadowed { "this." } else { "" };
                format!("{owner}{n}.get()")
            } else if shadowed {
                // Both parameters and local declarations shadow the bare property.
                format!("this.{}", nonnull_read(n))
            } else {
                nonnull_read(n)
            };
            // Not the bare read: the property holds a union, and Kotlin smart-casts no mutable property.
            match crate::emit::shared::mixed_ivars::narrowed(name, e.ty.as_ref()) {
                Some(ty) => format!("({read} as {})", kotlin_ty(&ty)),
                None => read,
            }
        }
        ExprNode::SelfRef => "this".to_string(),
        // Classes/modules are emitted flat in `package roundhouse`, so a
        // qualified ref (`ActionDispatch::Router::MatchResult`) resolves
        // by its last segment — except colliding framework bases, which
        // `type_name` disambiguates (`ActiveRecord::Base` → `ActiveRecordBase`).
        ExprNode::Const { path } => {
            let joined = path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::");
            type_name(&joined)
        }
        ExprNode::Hash { entries, .. } => emit_hash(entries, e),
        ExprNode::Array { elements, .. } => emit_array(elements, e),
        ExprNode::StringInterp { parts } => emit_string_interp(parts),
        ExprNode::BoolOp { op, left, right, .. } => emit_bool_op(*op, left, right, e),
        ExprNode::Send { recv, method, args, block, .. } => {
            // nil.to_s is empty text, including an untyped request input.
            if method.as_str() == "to_s" && args.is_empty() && block.is_none()
                && let Some(r) = recv && super::relation::bound_input(&e.span)
            {
                return format!("roundhouse.shared.QueryParameter.text({})", emit_expr(r));
            }
            let rendered = emit_send(recv.as_ref(), method.as_str(), args, block.as_ref(), e.ty.as_ref());
            // Reading a collection through Box<*> gives a captured element
            // type. Erase it at the call so a local and a direct return
            // keep the same mutable object and the same invariant type.
            use crate::Ty;
            if let Some(ret) = &e.ty
                && matches!(ret.peel_nilable(), Ty::Array { .. } | Ty::Hash { .. })
                && let Some(Ty::Class { id, args }) = call_receiver_ty(recv.as_ref())
                && args.is_empty() && class_arity(&type_name(id.0.as_str())).is_some()
                && ret.find_type(&|t| matches!(t, Ty::Untyped)).is_some()
            {
                return format!("({rendered} as {})", kotlin_ty(ret));
            }
            coerce_nullable_finder(rendered, recv.as_ref(), method.as_str(), e.ty.as_ref())
        }
        // `("rtl" if false)` as an argument: Kotlin's `if` expression needs
        // its `else`, which is Ruby's nil.
        ExprNode::If { cond, then_branch, else_branch }
            if is_empty_branch(else_branch)
                && matches!(&*then_branch.node, ExprNode::Lit { value } if !matches!(value, Literal::Nil))
                && matches!(e.ty.as_ref(), Some(t) if !matches!(t, crate::ty::Ty::Nil)) =>
        {
            format!("(if ({}) {} else null)", emit_condition(cond), emit_expr(then_branch))
        }
        ExprNode::If { cond, then_branch, else_branch } => {
            emit_if(cond, then_branch, else_branch)
        }
        ExprNode::Case { scrutinee, arms } => emit_case(scrutinee, arms, emit_expr),
        ExprNode::Seq { exprs } => exprs
            .iter()
            .map(emit_expr)
            .collect::<Vec<_>>()
            .join("\n"),
        ExprNode::Assign { target, value } => emit_assign(target, value),
        ExprNode::OpAssign { target, op, value } => emit_op_assign(target, *op, value),
        ExprNode::Return { value } => {
            // `return nil` → `return null`, except in a `Unit` method where
            // it's a bare `return` (Kotlin `Unit` can't carry `null`).
            // Inside an `init`-block `run {}` wrapper the return is labeled
            // (`return@run`).
            let label = RETURN_LABEL.with(|r| *r.borrow());
            let nil_in_unit = RETURN_TY.with(|r| r.borrow().is_none())
                && matches!(&*value.node, ExprNode::Lit { value: Literal::Nil });
            if nil_in_unit {
                return match label {
                    Some(label) => format!("return@{label}"),
                    None => "return".to_string(),
                };
            }
            let v = emit_return_value(value);
            match label {
                Some(label) => format!("return@{label} {v}"),
                None => format!("return {v}"),
            }
        }
        ExprNode::While { cond, body, until_form } => {
            let c = emit_condition(cond);
            let c = if *until_form { format!("!({c})") } else { c };
            format!("while ({c}) {{\n{}\n}}", indent(&emit_expr(body)))
        }
        ExprNode::Raise { value } => emit_raise(value),
        // `super()` in `initialize` has no Kotlin method-body analog
        // (super-constructor calls live in the class header). Phase 2
        // emits a placeholder; Phase 3 wires the base properly.
        ExprNode::Super { .. } => "/* super() */".to_string(),
        ExprNode::Cast { value, target_ty } => emit_cast(value, target_ty),
        ExprNode::Lambda { params, body, .. } => emit_lambda(params, body, false),
        // `yield a, b` → invoke the synthesized `block` parameter (see
        // `library::emit_method`, which adds it to yielding methods).
        ExprNode::Yield { args } => {
            format!("block({})", args.iter().map(emit_expr).collect::<Vec<_>>().join(", "))
        }
        ExprNode::RescueModifier { expr, fallback } => format!(
            "try {{ {} }} catch (e: Exception) {{ {} }}",
            emit_expr(expr),
            emit_expr(fallback)
        ),
        ExprNode::Let { name, value, body, .. } => {
            format!("run {{\n{}\n}}", indent(&format!("val {} = {}\n{}", camel(name.as_str()), emit_expr(value), emit_expr(body))))
        }
        // Not `continue` alone: `next puts(x)` in an `each` still runs its value for the side effect.
        ExprNode::Next { value: Some(v) } if LOOP_DEPTH.with(|l| l.get()) > 0 && !matches!(&*v.node, ExprNode::Lit { .. } | ExprNode::Var { .. }) => {
            format!("{}\ncontinue", emit_expr(v))
        }
        ExprNode::Next { .. } if LOOP_DEPTH.with(|l| l.get()) > 0 => "continue".to_string(),
        ExprNode::BeginRescue { body, rescues, else_branch, ensure, .. } => {
            emit_begin_rescue(body, rescues, else_branch.as_deref(), ensure.as_deref())
        }
        other => crate::emit::diagnostics::report_unsupported(e.span, "kotlin", other.kind_str(), "no Kotlin form for this construct here"),
    }
}

// Not declared inside `try`: Kotlin scopes a try block's locals to it, and rescue and ensure read what the body bound
fn emit_begin_rescue(
    body: &Expr,
    rescues: &[crate::expr::RescueClause],
    else_branch: Option<&Expr>,
    ensure: Option<&Expr>,
) -> String {
    fn assigned(e: &Expr, out: &mut Vec<(String, Option<crate::ty::Ty>)>) {
        if let ExprNode::Assign { target: LValue::Var { name, .. }, value } = &*e.node {
            let n = camel(name.as_str());
            if !out.iter().any(|(m, _)| *m == n) {
                out.push((n, value.ty.clone()));
            }
        }
        if !matches!(&*e.node, ExprNode::Lambda { .. }) {
            for c in children(e) {
                assigned(c, out);
            }
        }
    }
    let mut locals = Vec::new();
    assigned(body, &mut locals);
    let declared = DECLARED.with(|d| d.borrow().clone());
    let mut prelude = String::new();
    for (n, ty) in locals.iter().filter(|(n, _)| !declared.contains(n)) {
        let kt = match ty {
            Some(t) if !matches!(t, crate::ty::Ty::Nil) => {
                let k = kotlin_ty(t);
                if k.ends_with('?') { k } else { format!("{k}?") }
            }
            _ => "Any?".to_string(),
        };
        prelude.push_str(&format!("var {n}: {kt} = null\n"));
        DECLARED.with(|d| d.borrow_mut().insert(n.clone()));
    }
    let mut try_body = emit_expr(body);
    if let Some(eb) = else_branch {
        try_body.push('\n');
        try_body.push_str(&emit_expr(eb));
    }
    // Not a `try` with neither handler: Kotlin requires a catch or a finally, and a bare `begin … end` has none
    if rescues.is_empty() && ensure.is_none() {
        return if prelude.is_empty() { try_body } else { format!("run {{\n{}\n}}", indent(&format!("{prelude}{try_body}"))) };
    }
    let mut out = format!("try {{\n{}\n}}", indent(&try_body));
    if !rescues.is_empty() {
        let mut chain = String::new();
        for (i, r) in rescues.iter().enumerate() {
            let test = if r.classes.is_empty() {
                "__rescued is RuntimeException".to_string()
            } else {
                r.classes
                    .iter()
                    .map(|c| match &*c.node {
                        ExprNode::Const { path } => {
                            let joined = path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::");
                            format!("__rescued is {}", kotlin_exception_class(&joined))
                        }
                        _ => "__rescued is Exception".to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(" || ")
            };
            let bind = r.binding.as_ref().map(|b| format!("val {} = __rescued\n", camel(b.as_str()))).unwrap_or_default();
            chain.push_str(&format!(
                "{}if ({test}) {{\n{}\n}}",
                if i == 0 { "" } else { " else " },
                indent(&format!("{bind}{}", emit_expr(&r.body)))
            ));
        }
        chain.push_str(" else {\n    throw __rescued\n}");
        // Not `Exception`: Kotlin's NotImplementedError is an Error, as Ruby's is no StandardError, and `rescue NotImplementedError` still names it
        out.push_str(&format!(" catch (__rescued: Throwable) {{\n{}\n}}", indent(&chain)));
    }
    if let Some(en) = ensure {
        out.push_str(&format!(" finally {{\n{}\n}}", indent(&emit_expr(en))));
    }
    if prelude.is_empty() { out } else { format!("run {{\n{}\n}}", indent(&format!("{prelude}{out}"))) }
}

pub(super) fn emit_literal(lit: &Literal) -> String {
    match lit {
        Literal::Nil => "null".to_string(),
        Literal::Bool { value } => value.to_string(),
        // `Ty::Int → Long`, and Kotlin won't compare/assign across
        // numeric types, so integer literals carry the `L` suffix. (The
        // hand-written `Db` primitive correspondingly takes `Long`
        // indices.)
        Literal::Int { value } => format!("{value}L"),
        Literal::Float { value } => {
            if value.fract() == 0.0 {
                format!("{value:.1}")
            } else {
                format!("{value}")
            }
        }
        Literal::Str { value } => format!("\"{}\"", escape_str(value)),
        // No symbol type in Kotlin → string.
        Literal::Sym { value } => format!("\"{}\"", escape_str(value.as_str())),
        Literal::Regex { pattern, flags } => {
            // Ruby `/[\r\n\0\t]/` carries a backslash-zero NUL escape.
            // Java `Pattern` rejects `\0` (octal needs more digits); use
            // `\u0000` which both Kotlin's string literal and Pattern accept.
            let normalized = normalize_java_regex_nul(pattern);
            let options = kotlin_regex_options(flags);
            if options.is_empty() {
                format!("Regex(\"{}\")", escape_str(&normalized))
            } else {
                format!("Regex(\"{}\", setOf({options}))", escape_str(&normalized))
            }
        }
    }
}

/// Ruby regex flags this build can reproduce exactly: `i` →
/// `RegexOption.IGNORE_CASE`. Ruby's `m` (dot-matches-newline) is
/// `RegexOption.DOT_MATCHES_ALL`. Ruby's `^`/`$` are always line
/// anchors, so a flagged `m` also adds `RegexOption.MULTILINE`.
/// Any other flag character stays an ingest-time gap, so none
/// reaches here.
fn kotlin_regex_options(flags: &str) -> String {
    let bits = crate::emit::shared::regex_literal::parse_ruby_regex_flags(flags);
    let mut parts: Vec<&str> = Vec::new();
    if bits.ignore_case {
        parts.push("RegexOption.IGNORE_CASE");
    }
    if bits.dot_matches_newline {
        parts.push("RegexOption.DOT_MATCHES_ALL");
        parts.push("RegexOption.MULTILINE");
    }
    parts.join(", ")
}

#[cfg(test)]
mod regex_flag_tests {
    #[test]
    fn rubys_m_keeps_line_anchors_as_well_as_dotall() {
        assert_eq!(kotlin_regex_options("m"), "RegexOption.DOT_MATCHES_ALL, RegexOption.MULTILINE");
    }

    use super::{emit_literal, kotlin_regex_options};
    use crate::expr::Literal;

    #[test]
    fn no_flags_drop_the_options_set() {
        let lit = Literal::Regex { pattern: "a.b".into(), flags: "".into() };
        assert_eq!(emit_literal(&lit), r#"Regex("a.b")"#);
    }

    #[test]
    fn ignore_case_maps_to_regexoption_ignore_case() {
        assert_eq!(kotlin_regex_options("i"), "RegexOption.IGNORE_CASE");
    }

    #[test]
    fn ignore_case_and_dot_matches_newline_combine_in_a_set() {
        let lit = Literal::Regex { pattern: "a.b".into(), flags: "im".into() };
        assert_eq!(
            emit_literal(&lit),
            r#"Regex("a.b", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL, RegexOption.MULTILINE))"#
        );
    }
}

/// Rewrite Ruby/PCRE `\0` (NUL) escapes to Java `\u0000` before string
/// escaping. Tracks backslash parity so a literal `\\0` (escaped
/// backslash then `0`) is left alone.
fn normalize_java_regex_nul(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek() {
                Some('\\') => {
                    // Escaped backslash — keep both; do not treat a
                    // following `0` as a NUL escape.
                    chars.next();
                    out.push('\\');
                    out.push('\\');
                }
                Some('0') => {
                    chars.next();
                    out.push_str("\\u0000");
                }
                _ => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            // Kotlin has no `\f` escape; use the unicode form.
            '\u{0C}' => out.push_str("\\u000C"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04X}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

fn emit_hash(entries: &[(Expr, Expr)], e: &Expr) -> String {
    if let Some(ty @ crate::ty::Ty::Hash { .. }) = &e.ty
        && ty.contains_class_param()
    {
        return emit_generic_literal(e, ty);
    }
    if entries.is_empty() {
        // Untyped/var empty `{}` would be MutableMap<Any?, Any?> and
        // fail Kotlin invariance against String-keyed helper params.
        if let Some(crate::ty::Ty::Hash { key, value }) = e.ty.as_ref() {
            let k = match key.as_ref() {
                crate::ty::Ty::Untyped | crate::ty::Ty::Var { .. } | crate::ty::Ty::Sym => {
                    "String".to_string()
                }
                _ => kotlin_ty(key),
            };
            let v = match value.as_ref() {
                crate::ty::Ty::Untyped | crate::ty::Ty::Var { .. } => "Any?".to_string(),
                _ => kotlin_ty(value),
            };
            return format!("mutableMapOf<{k}, {v}>()");
        }
        return "mutableMapOf<String, Any?>()".to_string();
    }
    let pairs: Vec<String> = entries
        .iter()
        .map(|(k, v)| format!("{} to {}", emit_expr(k), emit_expr(v)))
        .collect();
    // Every value nil (`{"X-Empty" => nil}`): nothing to pin, and `Any?`
    // would refuse the `MutableMap<String, String?>` the literal is passed
    // as; Kotlin infers it from that expected type.
    if matches!(e.ty.as_ref(), Some(crate::ty::Ty::Hash { value, .. }) if matches!(**value, crate::ty::Ty::Nil))
    {
        return emit_hash_inferred(entries);
    }
    // Heterogeneous `<String, Any?>` so a mixed map (Broadcasts payloads,
    // render options) type-checks against `Any?` params. A homogeneous map in
    // return position is re-typed by `wrap_return` (where map invariance is a
    // non-issue) to match its declared return type.
    format!("mutableMapOf<String, Any?>({})", pairs.join(", "))
}

/// Emit a non-empty hash literal with its ANNOTATED element types when the
/// analyzer proved both concrete, falling back to `emit_hash`'s
/// heterogeneous pin otherwise. Safe only where invariance can't bite —
/// i.e. a local's own initializer, not an argument.
fn emit_hash_precise(entries: &[(Expr, Expr)], e: &Expr) -> String {
    if let Some(crate::ty::Ty::Hash { key, value }) = e.ty.as_ref() {
        // Never pin a literal whose values are themselves containers. A
        // nested hash renders through plain `emit_hash`, which always
        // pins `<String, Any?>` — under Kotlin's Map INVARIANCE that is a
        // hard mismatch against a precise outer pin, not a warning. (The
        // swift twin of this bug reached CI once; see `is_concrete_elem`
        // there.) Flat literals are the case this exists for.
        let nested = matches!(**value, crate::ty::Ty::Hash { .. } | crate::ty::Ty::Array { .. });
        if !nested && is_concrete_elem(key) && is_concrete_elem(value) {
            let pairs: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{} to {}", emit_expr(k), emit_expr(v)))
                .collect();
            return format!(
                "mutableMapOf<{}, {}>({})",
                kotlin_ty(key),
                kotlin_ty(value),
                pairs.join(", ")
            );
        }
    }
    emit_hash(entries, e)
}

/// A type precise enough to pin a container literal to. The gradual and
/// inference-gap variants would render as `Any?` anyway, and `Nil` /
/// `Bottom` name no storable value.
fn is_concrete_elem(ty: &crate::ty::Ty) -> bool {
    use crate::ty::Ty;
    !matches!(ty, Ty::Untyped | Ty::Var { .. } | Ty::Nil | Ty::Bottom | Ty::Union { .. })
}

/// Emit a non-empty hash literal with no explicit type arguments, so the
/// surrounding context (a method's declared `MutableMap<K, V>` return type)
/// drives inference. Safe only where invariance can't bite — i.e. `return`
/// position, not an argument.
fn emit_hash_inferred(entries: &[(Expr, Expr)]) -> String {
    let pairs: Vec<String> = entries
        .iter()
        .map(|(k, v)| format!("{} to {}", emit_expr(k), emit_expr(v)))
        .collect();
    format!("mutableMapOf({})", pairs.join(", "))
}

fn nullable_list_read(e: &Expr) -> Option<String> {
    if !super::relation::emitting_host() { return None }
    let ExprNode::Send { recv: Some(rows), method, args, block: None, .. } = &*e.node else { return None };
    let [index] = args.as_slice() else { return None };
    (method.as_str() == "[]" && recv_is_array(rows) && matches!(index.ty, Some(crate::Ty::Int)))
        .then(|| format!("rhListAt({}, {})", emit_expr(rows), emit_expr(index)))
}

/// A return contract applies to each terminal expression, never to a
/// condition or an intermediate read of the same map.
pub(super) fn emit_return_value(e: &Expr) -> String {
    use crate::ty::Ty;
    if matches!(&*e.node, ExprNode::Send { method, .. } if method.as_str() == "new")
        && let Some(actual @ Ty::Class { .. }) = &e.ty
        && let Some(ret) = RETURN_TY.with(|r| r.borrow().clone())
        && let storage = crate::ty::constructor_storage(actual, Some(&ret))
        && storage != actual
    {
        let mut call = e.clone();
        call.ty = Some(storage.clone());
        return emit_expr(&call);
    }
    if matches!(&*e.node, ExprNode::Hash { .. } | ExprNode::Array { .. })
        && let Some(ty) = RETURN_TY.with(|r| r.borrow().as_ref().filter(|t| t.contains_class_param()).cloned())
    {
        return emit_generic_literal(e, &ty);
    }
    // Kotlin tuple signatures use Pair/Triple even when the Ruby terminal is an array.
    if super::relation::has_binding() && let ExprNode::Array { elements, .. } = &*e.node
        && let Some(Ty::Tuple { elems }) = RETURN_TY.with_borrow(Clone::clone)
        && elems.len() == elements.len() && matches!(elems.len(), 2 | 3)
    {
        let constructor = if elems.len() == 2 { "Pair" } else { "Triple" };
        return format!("{constructor}({})", elements.iter().map(emit_expr).collect::<Vec<_>>().join(", "));
    }
    if RETURN_TY.with_borrow(|r| r.as_ref().is_some_and(|ty| ty != ty.peel_nilable()))
        && let Some(read) = nullable_list_read(e)
    {
        return read;
    }
    match &*e.node {
        // V can itself be nullable. Hash#[] returns nil for a missing key,
        // whereas getValue throws even for Store<K, String?>.
        ExprNode::Send { recv: Some(map), method, args, .. }
            if method.as_str() == "[]" && args.len() == 1
                && let Some(Ty::Hash { key, value }) = map.ty.as_ref().map(Ty::peel_nilable)
                && (key.contains_class_param() || value.contains_class_param())
                && RETURN_TY.with(|r| r.borrow().as_ref() == Some(value.as_ref()))
                && !kotlin_ty(value).ends_with('?') =>
        {
            if matches!(value.as_ref(), Ty::TypeParam { .. }) {
                format!("{}[{}] as {}", emit_expr(map), emit_expr(&args[0]), kotlin_ty(value))
            } else {
                format!("{}.getValue({})", emit_expr(map), emit_expr(&args[0]))
            }
        }
        ExprNode::Seq { exprs } if !exprs.is_empty() => {
            let (last, prefix) = exprs.split_last().unwrap();
            let mut lines: Vec<_> = prefix.iter().map(emit_expr).collect();
            lines.push(emit_return_value(last));
            lines.join("\n")
        }
        ExprNode::If { cond, then_branch, else_branch } => emit_if_return_value(cond, then_branch, else_branch),
        ExprNode::Case { scrutinee, arms } => emit_case(scrutinee, arms, emit_return_value),
        // An Any? return supplies no type arguments to an empty literal.
        ExprNode::Hash { entries, .. } if entries.is_empty() => {
            if RETURN_TY.with(|r| matches!(r.borrow().as_ref().map(Ty::peel_nilable), Some(Ty::Hash { .. }))) {
                "mutableMapOf()".to_string()
            } else { emit_expr(e) }
        }
        ExprNode::Hash { entries, .. } => emit_hash_inferred(entries),
        ExprNode::Array { elements, .. } if elements.is_empty() => {
            if RETURN_TY.with(|r| matches!(r.borrow().as_ref().map(Ty::peel_nilable), Some(Ty::Array { .. }))) {
                "mutableListOf()".to_string()
            } else { emit_expr(e) }
        }
        _ => emit_expr(e),
    }
}

/// A value method's tail `If`, as the `return`ed Kotlin `if` expression.
/// Ruby's missing (nil) arm is Kotlin's `null` — an `if` used as a value
/// needs its `else` — and a `{}`/`[]` literal arm drops its type
/// arguments so the declared return type drives inference, as a bare
/// return-position literal does (`c ? { k: true } : {}` would otherwise
/// type one arm `<String, Any?>` against a `<String, Boolean>` return).
fn emit_if_return_value(cond: &Expr, then_branch: &Expr, else_branch: &Expr) -> String {
    let c = emit_condition(cond);
    let (mut then_nn, mut else_nn) = (Vec::new(), Vec::new());
    guarded_nonnull(cond, &mut then_nn, &mut else_nn);
    let then = with_nonnull(&then_nn, || indent(&emit_return_value(then_branch)));
    let els = if is_empty_branch(else_branch) {
        indent("null")
    } else {
        with_nonnull(&else_nn, || indent(&emit_return_value(else_branch)))
    };
    format!("if ({c}) {{\n{then}\n}} else {{\n{els}\n}}")
}

fn emit_array(elements: &[Expr], e: &Expr) -> String {
    if let Some(ty @ crate::ty::Ty::Array { .. }) = &e.ty
        && ty.contains_class_param()
    {
        return emit_generic_literal(e, ty);
    }
    if elements.is_empty() {
        // The imported library has closed expected types at calls and assignments.
        if super::relation::emitting_host() {
            return "mutableListOf()".into();
        }
        // Use the annotated element type when present, else Any?.
        if let Some(crate::ty::Ty::Array { elem }) = e.ty.as_ref() {
            return format!("mutableListOf<{}>()", storage_ty(elem));
        }
        return "mutableListOf<Any?>()".to_string();
    }
    let els: Vec<String> = elements.iter().map(emit_expr).collect();
    format!("mutableListOf({})", els.join(", "))
}

fn emit_string_interp(parts: &[InterpPart]) -> String {
    crate::emit::shared::interp::render(
        parts,
        &crate::emit::shared::interp::InterpDelims {
            open_quote: "\"",
            close_quote: "\"",
            expr_open: "${",
            expr_close: "}",
        },
        // Not the bare value: Kotlin writes a null as `null`, where Ruby's nil writes nothing.
        |e| match &e.ty {
            Some(crate::ty::Ty::Union { variants }) if variants.contains(&crate::ty::Ty::Nil) => format!("({}) ?: \"\"", emit_expr(e)),
            _ => emit_expr(e),
        },
        escape_str,
    )
}

fn emit_bool_op(op: BoolOpKind, left: &Expr, right: &Expr, e: &Expr) -> String {
    // Not bare under `&&`: Ruby's `(a || b) && c` keeps its parens only in the tree, and Kotlin's `&&` binds tighter.
    let operand = |side: &Expr| {
        let s = emit_expr(side);
        if op == BoolOpKind::And && matches!(&*side.node, ExprNode::BoolOp { op: BoolOpKind::Or, .. }) { format!("({s})") } else { s }
    };
    let l = operand(left);
    let r = operand(right);
    match op {
        // `true && "hot"` is a value, not a Boolean: the right operand when
        // the left holds, else the left's `false`.
        BoolOpKind::And
            if matches!(left.ty.as_ref(), Some(crate::ty::Ty::Bool))
                && right.ty.as_ref().is_some_and(|t| !matches!(t, crate::ty::Ty::Bool)) =>
        {
            format!("(if ({l}) ({r} as Any?) else false)")
        }
        BoolOpKind::And if is_type_parameter(left) => {
            // Keep the original false/nil and evaluate the RHS lazily.
            let mut value = "__rhLeft".to_string();
            while r.contains(&value) { value.push('_'); }
            format!("({l}).let {{ {value} -> if ({} != null) {r} else {value} }}", generic_truthy(&value))
        }
        BoolOpKind::And => format!("{l} && {r}"),
        // `||` is logical-or for Bool results, but Ruby's `x || default`
        // nil-coalescing idiom maps to Kotlin's `?:` when the result
        // isn't a Bool. `?:` binds looser than a call, so the coalesce is
        // parenthesized to stay whole as a receiver (`(x ?: "").isEmpty()`).
        BoolOpKind::Or => match crate::emit::shared::truth::or_left(left, e) {
            OrLeft::Logical => format!("{l} || {r}"),
            OrLeft::NilOnly => format!("({l} ?: {r})"),
            // Not `?:` alone: it tests null, and a `false` left takes the default in Ruby too.
            OrLeft::NilOrFalse if is_type_parameter(left) => format!("({} ?: {r})", generic_truthy(&l)),
            OrLeft::NilOrFalse => format!("(rhTruthy({l}) ?: {r})"),
        },
    }
}

fn emit_if(cond: &Expr, then_branch: &Expr, else_branch: &Expr) -> String {
    let c = emit_condition(cond);
    // Properties the condition proves non-null are read with `!!` in the
    // branch where they hold (Kotlin won't smart-cast a mutable property).
    let (mut then_nn, mut else_nn) = (Vec::new(), Vec::new());
    guarded_nonnull(cond, &mut then_nn, &mut else_nn);
    let then = with_nonnull(&then_nn, || indent(&emit_expr(then_branch)));
    if is_empty_branch(else_branch) {
        format!("if ({c}) {{\n{then}\n}}")
    } else {
        let els = with_nonnull(&else_nn, || indent(&emit_expr(else_branch)));
        format!("if ({c}) {{\n{then}\n}} else {{\n{els}\n}}")
    }
}

/// Run `f` with `props` added to `NONNULL_PROPS` (restoring afterward), so
/// reads of those properties inside `f` get a `!!`.
fn with_nonnull<F: FnOnce() -> String>(props: &[String], f: F) -> String {
    let added: Vec<String> = NONNULL_PROPS.with(|p| {
        let mut set = p.borrow_mut();
        props.iter().filter(|n| set.insert((*n).clone())).cloned().collect()
    });
    let out = f();
    NONNULL_PROPS.with(|p| {
        let mut set = p.borrow_mut();
        for n in &added {
            set.remove(n);
        }
    });
    out
}

fn emit_case(scrutinee: &Expr, arms: &[Arm], render_arm: fn(&Expr) -> String) -> String {
    let s = emit_expr(scrutinee);
    let mut lines = Vec::new();
    let mut has_else = false;
    for arm in arms {
        let body = render_arm(&arm.body);
        let body_block = if body.contains('\n') {
            format!("{{\n{}\n}}", indent(&body))
        } else {
            body
        };
        match &arm.pattern {
            Pattern::Wildcard | Pattern::Bind { .. } => {
                has_else = true;
                lines.push(format!("    else -> {body_block}"));
            }
            Pattern::Lit { value } => {
                lines.push(format!("    {} -> {body_block}", emit_literal(value)));
            }
            other => {
                let stub = crate::emit::diagnostics::report_unsupported(arm.body.span, "kotlin", "case pattern", format!("{other:?}").split([' ', '(', '{']).next().unwrap_or("").to_string());
                lines.push(format!("    else -> {{ {stub} }}"));
                has_else = true;
            }
        }
    }
    if !has_else {
        lines.push("    else -> null".to_string());
    }
    format!("when ({s}) {{\n{}\n}}", lines.join("\n"))
}

fn emit_assign(target: &LValue, value: &Expr) -> String {
    // A hash literal initializing a LOCAL takes its precise annotated
    // element types. `emit_hash` pins `<String, Any?>` everywhere else on
    // purpose — Kotlin's Map is invariant, so a precise literal can't be
    // passed where an `Any?`-valued map is expected — but a local's own
    // declaration has no such call site, and the precision is what makes
    // its `forEach` block params bind to real types instead of `Any?`
    // (`expectations.each { |sym, code| … resolve_status(sym) }` in
    // `action_controller/base_test`).
    let val = match (target, &*value.node) {
        (LValue::Var { .. }, ExprNode::Hash { entries, .. }) if !entries.is_empty() => {
            emit_hash_precise(entries, value)
        }
        (LValue::Index { recv, .. }, _) if !recv_is_hash(recv) => {
            coerce_list_elem_arg(recv, value, &emit_expr(value))
        }
        _ => emit_expr(value),
    };
    match target {
        // `_ = x`: Ruby's discard, which evaluates `x` and keeps nothing.
        // Kotlin reserves `_` as a name, and an expression statement
        // already evaluates its value and drops it.
        LValue::Var { name, .. } if name.as_str() == "_" => val,
        LValue::Var { name, .. } => {
            let n = camel(name.as_str());
            let already = DECLARED.with(|d| d.borrow().contains(&n));
            let rebound = WRITERS.with_borrow(|plan| matches!(plan.locals.get(name), Some(None)));
            // Kotlin otherwise joins even identical in-projected branches
            // as out Any?. A rebound local needs the type on the RHS.
            let projected = if matches!(&*value.node, ExprNode::If { .. } | ExprNode::Case { .. }) {
                WRITERS.with_borrow(|plan| writer_projection(value, &plan.locals).cloned())
            } else { None };
            let val = match &projected {
                Some(ty) if rebound => format!("run {{ val selected: {ty} = {val}; selected }}"),
                _ => val,
            };
            if already {
                format!("{n} = {val}")
            } else {
                let is_var = REASSIGNED.with(|r| r.borrow().contains(&n));
                DECLARED.with(|d| {
                    d.borrow_mut().insert(n.clone());
                });
                let kw = if is_var { "var" } else { "val" };
                if let Some(crate::Ty::Class { id, .. }) = &value.ty {
                    if is_var && rebound {
                        let raw = crate::Ty::Class { id: id.clone(), args: Default::default() };
                        // In `x = x` the RHS still denotes the parameter.
                        // A separate declaration would shadow it before the read.
                        if is_param(name.as_str()) {
                            return format!("val `{n} initial` = {val}\nvar {n}: {}\n{n} = `{n} initial`", kotlin_ty(&raw));
                        }
                        return format!("var {n}: {}\n{n} = {val}", kotlin_ty(&raw));
                    }
                    if let Some(t) = projected {
                        return format!("{kw} {n}: {t} = {val}");
                    }
                }
                // Empty container with an inferred element type → annotate
                // the declaration and let the bare ctor adopt it.
                let empty_hash = matches!(&*value.node, ExprNode::Hash { entries, .. } if entries.is_empty());
                let empty_arr = matches!(&*value.node, ExprNode::Array { elements, .. } if elements.is_empty());
                if empty_hash || empty_arr {
                    if let Some(t) = CONTAINER_TYPES.with(|c| c.borrow().get(&n).cloned()) {
                        let ctor = if empty_hash { "mutableMapOf()" } else { "mutableListOf()" };
                        return format!("{kw} {n}: {t} = {ctor}");
                    }
                }
                // `var x = null` infers `Nothing?`; annotate from a later
                // non-nil assignment when we have one.
                let is_nil = matches!(&*value.node, ExprNode::Lit { value: Literal::Nil });
                if is_nil {
                    if let Some(ty) = WRITERS.with_borrow(|plan| plan.locals.get(name)?.clone()) {
                        return format!("{kw} {n}: {ty}? = {val}");
                    }
                    if let Some(ty) = NIL_TYPES.with(|t| t.borrow().get(&n).cloned()) {
                        return format!("{kw} {n}: {ty} = {val}");
                    }
                    return format!("{kw} {n}: Any? = {val}");
                }
                format!("{kw} {n} = {val}")
            }
        }
        // Whole-reassign of a thread-local singleton field (`@slots = {}`) →
        // `slots.set(...)` (sets the current thread's value).
        LValue::Ivar { name } if is_object_tl_field(&camel(name.as_str())) => {
            format!("{}.set({val})", camel(name.as_str()))
        }
        _ => format!("{} = {val}", lvalue_ref(target)),
    }
}

/// Reference form of an LValue (no declaration), shared by assignment and
/// compound-assignment. Ivar writes are `this.`-qualified so they work
/// inside `init` blocks where a constructor param shadows the property.
fn lvalue_ref(target: &LValue) -> String {
    match target {
        LValue::Var { name, .. } => camel(name.as_str()),
        LValue::Ivar { name } => format!("this.{}", camel(name.as_str())),
        LValue::Attr { recv, name } => format!("{}.{}", emit_expr(recv), camel(name.as_str())),
        LValue::Index { recv, index } => {
            // List indices are `Long` in the IR; Kotlin wants `Int`.
            // Also cover module constants like `FORGERY_SLOT[0] =` whose
            // recv ty may not be stamped as Array yet.
            let idx = if list_index_needs_int_cast(recv, index) {
                format!("({}).toInt()", emit_expr(index))
            } else {
                emit_expr(index)
            };
            format!("{}[{}]", emit_expr(recv), idx)
        }
        LValue::Const { path } => path.iter().map(|s| s.to_string()).collect::<Vec<_>>().join("."),
    }
}

/// True when `recv[index]` is a List/Array access (not a Hash) that
/// needs a Kotlin `Int` index cast from the IR's `Long`.
fn list_index_needs_int_cast(recv: &Expr, index: &Expr) -> bool {
    if recv_is_hash(recv) {
        return false;
    }
    recv_is_array(recv) || matches!(index.ty.as_ref(), Some(crate::ty::Ty::Int))
}

fn target_may_be_false(target: &LValue) -> bool {
    match target {
        LValue::Ivar { name } => crate::emit::shared::truth::ty_may_be_false(instance_prop_ty(name.as_str()).as_ref()),
        _ => true,
    }
}

fn emit_op_assign(target: &LValue, op: OpAssignOp, value: &Expr) -> String {
    let lhs = lvalue_ref(target);
    let v = emit_expr(value);
    match op {
        OpAssignOp::OrOr if target_may_be_false(target) => format!("{lhs} = rhTruthy({lhs}) ?: {v}"),
        OpAssignOp::OrOr => format!("{lhs} = {lhs} ?: {v}"),
        OpAssignOp::AndAnd => format!("if ({lhs} != null) {{ {lhs} = {v} }}"),
        OpAssignOp::Add => format!("{lhs} += {v}"),
        OpAssignOp::Sub => format!("{lhs} -= {v}"),
        OpAssignOp::Mul => format!("{lhs} *= {v}"),
        OpAssignOp::Div => format!("{lhs} /= {v}"),
        OpAssignOp::Mod => format!("{lhs} %= {v}"),
        other => crate::emit::diagnostics::report_unsupported(value.span, "kotlin", "OpAssign", format!("{other:?}")),
    }
}

/// Call-site nullability coercion for the nullable model finders: the
/// synthesized companion `last()`/`findBy()` return `T?`, but the IR
/// stamps a call like `Article.last` with the non-nil model type when
/// the typed registry proves the context expects an instance (member
/// chains: `Article.last().title`). Append `!!` so the Kotlin surface
/// matches the stamp — the Ruby contract is "nil only when the table is
/// empty", and a wrong assumption fails the test with an NPE rather
/// than a compile error, same as Ruby's NoMethodError on nil.
fn coerce_nullable_finder(
    rendered: String,
    recv: Option<&Expr>,
    method: &str,
    result_ty: Option<&crate::ty::Ty>,
) -> String {
    use crate::ty::Ty;
    if !matches!(method, "last" | "find_by") {
        return rendered;
    }
    let Some(r) = recv else { return rendered };
    if !matches!(&*r.node, ExprNode::Const { .. }) {
        return rendered;
    }
    // Class stamp, the Union{Class,Nil} the registry stamps on
    // `Article.last`, or — when the stamp is missing entirely — the
    // RECEIVER being a registered class (the swift emitter's
    // receiver-class fallback: Ruby's contract for a model finder is
    // `-> instance`; a nil traps either way, matching Ruby's
    // NoMethodError-on-nil at the member chain).
    let is_model_stamp = match result_ty {
        Some(Ty::Class { .. }) => true,
        Some(Ty::Union { variants }) => {
            let non_nil: Vec<&Ty> = variants.iter().filter(|v| !matches!(v, Ty::Nil)).collect();
            matches!(non_nil.as_slice(), [Ty::Class { .. }])
        }
        None | Some(Ty::Untyped) | Some(Ty::Var { .. }) => {
            let ExprNode::Const { path } = &*r.node else { return rendered };
            let cls = type_name(
                &path.iter().map(|s| s.to_string()).collect::<Vec<_>>().join("::"),
            );
            CLASS_HIERARCHY.with(|h| h.borrow().contains_key(&cls))
        }
        Some(_) => false,
    };
    if is_model_stamp {
        return format!("{rendered}!!");
    }
    rendered
}

fn emit_raise(value: &Expr) -> String {
    match &*value.node {
        ExprNode::Lit { value: Literal::Str { .. } } | ExprNode::StringInterp { .. } => {
            format!("throw RuntimeException({})", emit_expr(value))
        }
        _ => format!("throw {}", emit_expr(value)),
    }
}

/// Kotlin's `as` is a checked reference cast — it does NOT convert
/// between numeric types or stringify. The lowerer inserts `Cast` at
/// untyped-row boundaries to mean "coerce to this column type", so map
/// numeric/string targets to the conversion functions; reference targets
/// keep `as`.
/// True when `arg` is already the target scalar type, so a `self.<col> =`
/// coercion would be redundant: either the IR already typed it (the value
/// carries `target_ty`) or it's an explicit `Cast` to that type (the
/// `from_row` shape). Guards against double-coercion.
fn arg_already_ty(arg: &Expr, target_ty: &crate::ty::Ty) -> bool {
    if let ExprNode::Cast { target_ty: t, .. } = &*arg.node {
        return t == target_ty;
    }
    arg.ty.as_ref() == Some(target_ty)
}

fn emit_cast(value: &Expr, target_ty: &crate::ty::Ty) -> String {
    use crate::ty::Ty;
    let v = emit_expr(value);
    match target_ty {
        Ty::Int => format!("({v}).toString().toLong()"),
        Ty::Float => format!("({v}).toString().toDouble()"),
        Ty::Str | Ty::Sym => format!("({v}).toString()"),
        _ => format!("({v} as {})", kotlin_ty(target_ty)),
    }
}

/// `recv[begin..]` / `recv[begin..end]` → Kotlin `substring`. Indices are
/// `Long` (Ty::Int → Long), so `.toInt()` for the String API.
fn emit_slice_range(
    rs: &str,
    begin: Option<&Expr>,
    end: Option<&Expr>,
    exclusive: bool,
) -> String {
    let b = begin.map(emit_expr).unwrap_or_else(|| "0L".to_string());
    match end {
        None => format!("{rs}.substring(({b}).toInt())"),
        Some(e) => {
            let e = emit_expr(e);
            let end_idx = if exclusive {
                format!("({e}).toInt()")
            } else {
                format!("(({e}) + 1).toInt()")
            };
            // Ruby clamps the end of a range slice to the string's
            // length (`"abc"[1..10]` is `"bc"`); `substring` throws.
            format!(
                "{rs}.let {{ __s -> __s.substring(({b}).toInt(), minOf({end_idx}, __s.length)) }}"
            )
        }
    }
}

/// A name for a generated row parameter that no local or param of `body` already spells.
fn fresh_row_name(params: &[crate::ident::Symbol], body: &Expr) -> String {
    fn mentions(e: &Expr, name: &str) -> bool {
        let here = match &*e.node {
            ExprNode::Var { name: n, .. } | ExprNode::Ivar { name: n } => n.as_str() == name || camel(n.as_str()) == name,
            ExprNode::Assign { target: LValue::Var { name: n, .. } | LValue::Ivar { name: n }, .. }
            | ExprNode::OpAssign { target: LValue::Var { name: n, .. } | LValue::Ivar { name: n }, .. } => {
                n.as_str() == name || camel(n.as_str()) == name
            }
            _ => false,
        };
        let mut found = here;
        e.node.for_each_child(&mut |c| found |= mentions(c, name));
        found
    }
    (0..)
        .map(|i| if i == 0 { "__row".to_string() } else { format!("__row{i}") })
        .find(|n| !params.iter().any(|p| camel(p.as_str()) == *n || p.as_str() == n) && !mentions(body, n))
        .expect("an unused row name")
}

pub(super) fn emit_lambda(params: &[crate::ident::Symbol], body: &Expr, destructure: bool) -> String {
    // A local the block declares is the block's own (Ruby scopes it the
    // same way), so a sibling block assigning the same name declares its
    // own too. See `emit::shared::hoist`.
    let outer = DECLARED.with(|d| d.borrow().clone());
    let loops = LOOP_DEPTH.with(|l| l.replace(0));
    let body_s = emit_expr(body);
    LOOP_DEPTH.with(|l| l.set(loops));
    DECLARED.with(|d| *d.borrow_mut() = outer);
    if params.is_empty() {
        format!("{{ {body_s} }}")
    } else {
        let ps: Vec<String> = params.iter().map(|p| camel(p.as_str())).collect();
        // Not destructured past five: a List has `component1` through `component5` only.
        if destructure && ps.len() > 5 {
            let row = fresh_row_name(params, body);
            // Not bound under `_`: Kotlin reserves it. Not `val`: the block may reassign its param.
            let binds: Vec<String> = ps.iter().enumerate().filter(|(_, p)| p.as_str() != "_").map(|(i, p)| format!("var {p} = {row}[{i}]")).collect();
            return format!("{{ {row} -> {}\n{body_s} }}", binds.join("\n"));
        }
        // Kotlin `Map.forEach` yields a single `Map.Entry`; destructure it.
        let head = if destructure {
            format!("({})", ps.join(", "))
        } else {
            ps.join(", ")
        };
        format!("{{ {head} -> {body_s} }}")
    }
}

/// Methods that look like 0-arg attribute reads but are real method calls
/// (need `()` in Kotlin). Everything else with a receiver and no args is
/// emitted as property access.
fn forces_parens(method: &str) -> bool {
    matches!(
        method,
        "save" | "save!" | "destroy" | "destroy!" | "reload" | "validate" | "dup" | "clone"
    )
}

/// Test a receiver's type with `pred`, looking through a nullable
/// `Union{T, Nil}` to the underlying `T`. A `pins: Array[…]?` receiver still
/// dispatches as an Array (the call site has already null-guarded it).
fn ty_is(ty: Option<&crate::ty::Ty>, pred: impl Fn(&crate::ty::Ty) -> bool) -> bool {
    match ty {
        Some(crate::ty::Ty::Union { variants }) => variants
            .iter()
            .filter(|t| !matches!(t, crate::ty::Ty::Nil))
            .any(|t| pred(t)),
        Some(t) => pred(t),
        None => false,
    }
}

fn emit_send(
    recv: Option<&Expr>,
    method: &str,
    args: &[Expr],
    block: Option<&Expr>,
    result_ty: Option<&crate::ty::Ty>,
) -> String {
    if let Some(recv) = crate::emit::shared::fn_call::function_receiver(recv, method, block) {
        let args_s: Vec<String> = args.iter().map(emit_expr).collect();
        return format!("{}({})", emit_expr(recv), args_s.join(", "));
    }
    // A bare implicit-self zero-arg send that names a parameter is a
    // reference to that local, not a method call — emit the identifier
    // without `()`. (See `PARAM_NAMES`: the view lowerer renders a partial
    // local in argument position as a `Send`.)
    if recv.is_none() && args.is_empty() && block.is_none() && is_param(method) {
        return camel(method);
    }

    // Ruby logical-not `!x` lowers to a no-receiver `!` send with one arg
    // (e.g. `any?`/`present?` normalize to `! …empty?` / `! …nil?`).
    if recv.is_none() && method == "!" && args.len() == 1 {
        if is_type_parameter(&args[0]) {
            return format!("({} == null)", generic_truthy(&emit_expr(&args[0])));
        }
        return format!("!({})", emit_expr(&args[0]));
    }

    // Constructor: `X.new(...)` → `X(...)`. Implicit-self `new(...)` (a
    // companion factory) resolves to the current class's constructor. But a
    // view module with an actual `new` method (the `new.html.erb` render,
    // `Views::Articles.new`) is a method call — keep it, backtick-escaping
    // the keyword.
    if method == "new" {
        // self.class.new inside an instance method uses the same constructor
        // and keyword parameter table as new inside a companion factory.
        let recv = recv.filter(|r| !matches!(&*r.node,
            ExprNode::Send { recv: Some(inner), method, args, .. }
                if method.as_str() == "class" && args.is_empty() && matches!(&*inner.node, ExprNode::SelfRef)));
        if let Some(r) = recv && method_params_for(recv, "new", class_side_call(recv)).is_some() {
            return format!("{}.`new`({})", emit_expr(r), emit_call_args(recv, "new", args, None));
        }
        let cls = match recv {
            Some(r) if !matches!(&*r.node, ExprNode::SelfRef) => emit_expr(r),
            _ => CURRENT_CLASS.with(|c| c.borrow().clone()),
        };
        if !cls.is_empty() {
            use crate::ty::Ty;
            // Kotlin cannot infer constructor parameters from a later call.
            let arity = class_arity(&cls);
            let types = match (arity, result_ty) {
                (Some(n), Some(Ty::Class { args, .. })) if n == args.len() => {
                    // Singleton and wide tuples use List<Any?>, so a
                    // subsequent call cannot recover their type parameters.
                    let erased = METHOD_PARAM_TYS.with(|m| {
                        parameter_entry(&m.borrow(), &cls, "initialize", false).is_some_and(|params| {
                            params.iter().any(|p| p.ty.find_type(&|t| matches!(t,
                                Ty::Tuple { elems } if !matches!(elems.len(), 2 | 3) && t.contains_class_param()
                            )).is_some())
                        })
                    });
                    if erased || args.iter().any(|t| matches!(t, Ty::Untyped)) {
                        format!("<{}>", args.iter().map(storage_ty).collect::<Vec<_>>().join(", "))
                    } else { String::new() }
                }
                (Some(n), _) if !matches!(result_ty, Some(Ty::SelfInstance)) =>
                    format!("<{}>", vec!["Any?"; n].join(", ")),
                _ => String::new(),
            };
            let params = emit_call_args(recv, "initialize", args, Some(result_ty.unwrap_or(&Ty::Untyped)));
            return format!("{cls}{types}({params})");
        }
    }

    // Ordinary calls use emit_call_args below. An eager preview would
    // register locals before their actual declaration in a typed argument.
    let args_s = std::cell::LazyCell::new(|| args.iter().map(|a| match &*a.node {
        ExprNode::Range { .. } => String::new(), // slice paths read the bounds
        _ => emit_expr(a),
    }).collect::<Vec<_>>());

    // `self.class.METHOD(...)` → unqualified `METHOD(...)`. Ruby's
    // `self.class` reflection has no Kotlin analog, but a per-model class
    // method lives on the companion, and Kotlin lets an instance method
    // call companion members by simple name. (`self.class.schema_columns`
    // in `fill_timestamps` → `schemaColumns()`.)
    if let Some(r) = recv {
        if let ExprNode::Send { recv: Some(inner), method: m2, args: a2, .. } = &*r.node {
            if m2.as_str() == "class"
                && a2.is_empty()
                && matches!(&*inner.node, ExprNode::SelfRef)
            {
                // An instance method can shadow its companion counterpart.
                let class = CURRENT_CLASS.with(|c| c.borrow().clone());
                if CLASS_ARITY.with(|m| m.borrow().contains_key(&class)) {
                    return format!("{class}.{}({})", camel(method), args_s.join(", "));
                }
                return format!("{}({})", camel(method), args_s.join(", "));
            }
        }
    }

    // Stdlib module calls with no roundhouse runtime object: map directly
    // to the JVM. `Base64.strict_encode64(x)` → java.util.Base64;
    // `JSON.generate(x)` → the transpiled `JsonBuilder.encodeValue`.
    if let Some(r) = recv {
        if let ExprNode::Const { path } = &*r.node {
            match (path.last().map(|s| s.as_str()), method) {
                (Some("Base64"), "strict_encode64") => {
                    return format!(
                        "java.util.Base64.getEncoder().encodeToString(({}).toByteArray())",
                        args_s[0]
                    );
                }
                (Some("JSON"), "generate") => {
                    return format!("JsonBuilder.encodeValue({})", args_s[0]);
                }
                // Temporal reader intrinsic: `ActiveSupport.parse_db_time(s)`
                // parses stored ISO-8601 text into a native `OffsetDateTime`.
                // Renders to the hand-written `RhDateTime.parse` (nil-safe:
                // `String?` → `OffsetDateTime?`). The argument is the column's
                // `String` storage backing (an ivar that `emit_node` already
                // redirects to `<name>Raw`).
                (Some("ActiveSupport"), "parse_db_time") if args.len() == 1 => {
                    return format!("RhDateTime.parse({})", args_s[0]);
                }
                // Temporal writer intrinsic: `ActiveSupport.db_now` — current
                // UTC time in Rails' exact storage form ("YYYY-MM-DD
                // HH:MM:SS.ffffff"). `fill_timestamps` stamps with it so a
                // column's TEXT values stay homogeneous — and
                // lexicographically ordered — when a roundhouse-emitted app
                // shares a database with a real Rails app.
                (Some("ActiveSupport"), "db_now") if args.is_empty() => {
                    return "RhDateTime.dbNow()".to_string();
                }
                // Temporal writer normalize intrinsic: `ActiveSupport.
                // format_db_time(v)` — native `OffsetDateTime` → the
                // same storage text `dbNow` produces. The runtime
                // helper is non-null in and out; the argument's
                // stamped optionality picks the call form: a NOT NULL
                // column's writer passes a plain `Time` (direct call,
                // `String`), a nullable column's passes `Time|Nil`
                // (`?.let` the helper over it, `String?`). Both align
                // with the raw storage field's nullability-derived
                // type.
                (Some("ActiveSupport"), "format_db_time") if args.len() == 1 => {
                    return if matches!(args[0].ty, Some(crate::ty::Ty::Time)) {
                        format!("RhDateTime.formatDbTime({})", args_s[0])
                    } else {
                        format!("{}?.let {{ RhDateTime.formatDbTime(it) }}", args_s[0])
                    };
                }
                _ => {}
            }
        }
    }

    // `raise Class, msg` → `throw Class(msg)`; `raise Class` → `throw
    // Class()`; `raise Class, obj` → `throw Class(obj)`. The exception
    // classes (`NotImplementedError` is Kotlin stdlib; `RecordNotFound` /
    // `RecordInvalid` live in `Errors.kt`) take the message/record as a
    // constructor arg. Bare `raise "str"` arrives as a `Raise` node and is
    // handled by `emit_raise`.
    if method == "raise" && recv.is_none() && !args.is_empty() {
        if let ExprNode::Const { path } = &*args[0].node {
            let joined = path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::");
            // Not `ArgumentError(...)`: Kotlin has no such class, and its stdlib spelling is IllegalArgumentException.
            let cls = match joined.as_str() {
                "" => "RuntimeException".to_string(),
                other => kotlin_exception_class(other),
            };
            return format!("throw {cls}({})", args_s[1..].join(", "));
        }
        return format!("throw RuntimeException({})", args_s.join(", "));
    }

    // Attribute setter: `recv.foo = v` arrives as a Send named `foo=`.
    if let (Some(r), 1) = (recv, args.len()) {
        if method.ends_with('=') && !matches!(method, "==" | "!=" | "<=" | ">=") {
            let base = &method[..method.len() - 1];
            // `self.<col> = <untyped>` (assign_from_row / initialize /
            // update read `row[k]`/`attrs[k]` as `Any?`) — coerce to the
            // column's scalar type. Only for a `self` receiver: `from_row`
            // writes to an `instance.` local and already carries the Cast,
            // and other-receiver setters target a different class's props.
            if matches!(&*r.node, ExprNode::SelfRef) {
                if let Some(ty) = instance_prop_scalar_ty(base) {
                    if !arg_already_ty(&args[0], &ty) {
                        return format!("this.{} = {}", camel(base), emit_cast(&args[0], &ty));
                    }
                }
                // Nilable scalar slot (a nullable column): same coercion
                // need as above, but it must PRESERVE null rather than
                // substitute the type's zero — `Any?` doesn't assign to
                // `String?` / `Long?` without one.
                if let Some(conv) = nilable_prop_conversion(base, &args[0]) {
                    return format!("this.{} = {}", camel(base), conv);
                }
            }
            // A custom writer (`def foo=(v)`) is a method (`fooSet`) on the
            // receiver's class, not a property the assignment could land in.
            if let Some(cls) = receiver_class_name(r) {
                if ancestor_members(&cls).contains(&camel(method)) {
                    return format!("{}.{}({})", emit_expr(r), camel(method), args_s[0]);
                }
            }
            return format!("{}.{} = {}", emit_expr(r), camel(base), args_s[0]);
        }
    }

    // `equal?` is BasicObject identity. Kotlin has no such method on a
    // transpiled class (`equalPred`); `===` is referential equality,
    // which is what `assert_same` lowered to this call to ask.
    if method == "equal?" && args.len() == 1 {
        if let Some(r) = recv {
            return format!("(({}) === ({}))", emit_expr(r), args_s[0]);
        }
    }

    // `is_a?(Class)` → Kotlin `is` / boolean compare.
    if method == "is_a?" && args.len() == 1 {
        if let (Some(r), ExprNode::Const { path }) = (recv, &*args[0].node) {
            let rs = emit_expr(r);
            let last = path.last().map(|s| s.as_str()).unwrap_or("");
            return match last {
                "TrueClass" => format!("({rs} == true)"),
                "FalseClass" => format!("({rs} == false)"),
                "Integer" => format!("{rs} is Long"),
                "Float" => format!("{rs} is Double"),
                "String" => format!("{rs} is String"),
                // Not `is Symbol`: a Symbol is emitted as a String, so the two read alike here
                "Symbol" => format!("{rs} is String"),
                "Numeric" => format!("{rs} is Number"),
                "Hash" => format!("{rs} is Map<*, *>"),
                "Array" => format!("{rs} is List<*>"),
                other => format!("{rs} is {}", type_name(other)),
            };
        }
    }

    // `recv.gsub(regexp, "literal")` → `regexp.replace(recv, "literal")`.
    // Only for a Regexp pattern (a String needle is not a `Regex`
    // receiver), and only for a literal with no `\`: a Ruby `\1`/`\0`
    // back-reference keeps the previous path rather than coming out as
    // literal text. Kotlin reads `$` as a group reference, so a literal
    // holding one goes through `Regex.escapeReplacement`.
    if method == "gsub" && args.len() == 2 {
        if let (Some(r), ExprNode::Lit { value: Literal::Str { value: repl } }) = (recv, &*args[1].node) {
            if !repl.contains('\\') && crate::emit::shared::regex_literal::is_regexp_pattern(&args[0]) {
                let repl_s = if repl.contains('$') {
                    format!("Regex.escapeReplacement({})", args_s[1])
                } else {
                    args_s[1].clone()
                };
                return format!("{}.replace({}, {repl_s})", args_s[0], emit_expr(r));
            }
        }
    }

    // A String pattern is a needle: `String.replace` replaces every occurrence, as `gsub` does. A backslash in the
    // replacement is a Ruby back-reference, which `replace` would write literally.
    if method == "gsub" && args.len() == 2 {
        let string_pattern = matches!(&*args[0].node, ExprNode::Lit { value: Literal::Str { .. } })
            || matches!(args[0].ty, Some(crate::ty::Ty::Str));
        if let (Some(r), true, ExprNode::Lit { value: Literal::Str { value: repl } }) = (recv, string_pattern, &*args[1].node)
            && !repl.contains('\\')
        {
            return format!("({}).replace({}, {})", emit_expr(r), args_s[0], args_s[1]);
        }
    }

    // `recv.gsub(pattern, hash)` → regex replace with a map lookup.
    if method == "gsub" && args.len() == 2 {
        if let Some(r) = recv {
            return format!(
                "{}.replace({}) {{ (({})[it.value] ?: it.value).toString() }}",
                args_s[0],
                emit_expr(r),
                args_s[1]
            );
        }
    }

    if super::relation::emitting_host() && method == "split" && let Some(r) = recv
        && let [sep, limit] = args
        && matches!(&*sep.node, ExprNode::Lit { value: Literal::Str { value } } if !value.is_empty() && value != " ")
        && let ExprNode::Lit { value: Literal::Int { value } } = &*limit.node
        && *value > 0
    {
        return format!("{}.split({}, limit = {value}).toMutableList()", emit_expr(r), args_s[0]);
    }

    // A negative split limit preserves trailing empty fields in Ruby.
    if super::relation::emitting_host() && method == "split" && let Some(r) = recv
        && matches!(r.ty, Some(crate::Ty::Str))
        && let [sep, limit] = args
        && matches!(&*sep.node, ExprNode::Lit { value: Literal::Str { value } } if !value.is_empty() && value != " ")
        && matches!(&*limit.node, ExprNode::Lit { value: Literal::Int { value } } if *value < 0)
    {
        return format!("{}.let {{ if (it.isEmpty()) mutableListOf() else it.split({}).toMutableList() }}", emit_expr(r), args_s[0]);
    }

    // String predicates with one arg.
    if let (Some(r), 1) = (recv, args.len()) {
        match method {
            "start_with?" => return format!("{}.startsWith({})", emit_expr(r), args_s[0]),
            "end_with?" => return format!("{}.endsWith({})", emit_expr(r), args_s[0]),
            "include?" => return format!("{}.contains({})", emit_expr(r), args_s[0]),
            // Not indexOf as it is: Ruby answers nil, not -1, for a miss
            "index" if recv_is_array(r) => {
                return format!("{}.indexOf({}).let {{ __at -> if (__at < 0) null else __at.toLong() }}", emit_expr(r), args_s[0]);
            }
            "rindex" if !recv_is_array(r) && !recv_is_hash(r) => {
                return format!("{}.lastIndexOf({}).let {{ __at -> if (__at < 0) null else __at.toLong() }}", emit_expr(r), args_s[0]);
            }
            // `String#match?(re)` → `re.containsMatchIn(s)`. Kotlin's
            // `Regex` is the receiver; a bare `matchPred` on String
            // does not exist (same flip TypeScript/`re.test` uses).
            "match?" => {
                // Require Regexp ty or a regex literal — not bare Const
                // shape (a String-valued PATTERN must not flip).
                let arg_is_regexp = matches!(
                    args[0].ty.as_ref(),
                    Some(crate::ty::Ty::Class { id, .. }) if id.0.as_str() == "Regexp"
                ) || matches!(&*args[0].node, ExprNode::Lit { value: Literal::Regex { .. } });
                let recv_is_regexp = matches!(
                    r.ty.as_ref(),
                    Some(crate::ty::Ty::Class { id, .. }) if id.0.as_str() == "Regexp"
                );
                if arg_is_regexp && !recv_is_regexp {
                    return format!("{}.containsMatchIn({})", args_s[0], emit_expr(r));
                }
                if recv_is_regexp {
                    return format!("{}.containsMatchIn({})", emit_expr(r), args_s[0]);
                }
            }
            "join" => return format!("{}.joinToString({})", emit_expr(r), args_s[0]),
            // Kotlin's own `String.split` returns a read-only `List<String>`,
            // but `Array[String]` is declared `MutableList<String>` — Ruby
            // arrays are mutable, and every field/param/local holding one is
            // spelled that way. The two agreed only while a split result was
            // consumed in the expression that produced it; store one on an
            // object or pass it to a function (a router that splits its
            // patterns once at construction rather than once per request) and
            // it is an assignment-type mismatch. `toMutableList()` makes the
            // value match the type the rest of the emit already assumes.
            // Not Kotlin's own `split` on a String: it keeps the trailing empty strings Ruby drops (`"/v720/"` is two segments).
            "split" if matches!(r.ty.as_ref(), Some(crate::ty::Ty::Str)) => {
                return format!("{}.split({}).dropLastWhile {{ it.isEmpty() }}.toMutableList()", emit_expr(r), args_s[0])
            }
            "split" => return format!("{}.split({}).toMutableList()", emit_expr(r), args_s[0]),
            _ => {}
        }
    }

    // Indexing / slicing.
    if method == "[]" {
        if let Some(r) = recv {
            let rs = emit_expr(r);
            if args.len() == 1 {
                // `str[a..]` / `str[a..b]` slice.
                if let ExprNode::Range { begin, end, exclusive } = &*args[0].node {
                    return emit_slice_range(&rs, begin.as_ref(), end.as_ref(), *exclusive);
                }
                let field = match &*r.node {
                    ExprNode::Ivar { name } => instance_prop_ty(name.as_str()),
                    _ => None,
                };
                if let Some((selection, elems)) = field.as_ref().or(r.ty.as_ref()).and_then(|ty| ty.tuple_index(&args[0])) {
                    use crate::ty::TupleIndex;
                    // Kotlin cannot smart-cast a mutable property after a nil guard.
                    let rs = if field.as_ref().is_some_and(|ty| ty != ty.peel_nilable()) { format!("({rs})!!") } else { rs };
                    let read = |base: &str, at: usize| match elems.len() {
                        2 | 3 => format!("{base}.{}", ["first", "second", "third"][at]),
                        _ => format!("({base}[{at}] as {})", storage_ty(&elems[at])),
                    };
                    return match selection {
                        TupleIndex::Field(at) => read(&format!("({rs})"), at),
                        TupleIndex::Missing => format!("({rs}).let {{ null }}"),
                        TupleIndex::Dynamic => {
                            let arms = (0..elems.len()).map(|i| {
                                let neg = elems.len() - i;
                                format!("{i}L, -{neg}L -> {}", read("__rhTuple", i))
                            }).collect::<Vec<_>>().join("; ");
                            format!("({rs}).let {{ __rhTuple -> when ({}) {{ {arms}; else -> null }} }}", args_s[0])
                        }
                    };
                }
                // List/Array index needs an Int (indices are `Long`).
                if recv_is_array(r) {
                    return format!("{rs}[({}).toInt()]", args_s[0]);
                }
                // Not `s[i]`, a Char at an Int: Ruby answers a one-character String, or nil past the end
                if matches!(r.ty.as_ref().map(|t| t.peel_nilable()), Some(crate::ty::Ty::Str)) {
                    return format!("rhStrAt({rs}, ({}).toLong())", args_s[0]);
                }
                return format!("{rs}[{}]", args_s[0]);
            }
            if args.len() == 2 {
                // Ruby `str[start, len]` → `substring(start, start + len)`,
                // with the end clamped to the length the way Ruby clamps
                // it (`"abc"[1, 10]` is `"bc"`; `substring` throws).
                let start = &args_s[0];
                let len = &args_s[1];
                // Ruby's Array#[](start, length): nil past the end, clamped otherwise
                if recv_is_array(r) {
                    return format!("rhListSlice({rs}, ({start}).toLong(), ({len}).toLong())");
                }
                return format!(
                    "{rs}.let {{ __s -> __s.substring(minOf(({start}).toInt(), __s.length), minOf((({start}) + ({len})).toInt(), __s.length)) }}"
                );
            }
        }
    }

    // Binary operators with a receiver and one arg.
    if let (Some(r), 1) = (recv, args.len()) {
        if let Some(rel) = emit_class_relation(r, method, &args[0]) {
            return rel;
        }
        match crate::emit::shared::ops::classify_binop(method) {
            crate::emit::shared::ops::BinopCase::NativeInfix(op) => {
                if let Some(divides) = crate::emit::shared::operand::floors(op, r, &args[0]) {
                    return format!("{}({}, {})", if divides { "Math.floorDiv" } else { "Math.floorMod" }, emit_expr(r), args_s[0]);
                }
                let left = crate::emit::shared::operand::grouped_operand(op, r, false, emit_expr(r));
                let right = crate::emit::shared::operand::grouped_operand(op, &args[0], true, args_s[0].clone());
                return format!("{left} {op} {right}");
            }
            // Not `.add` on a String: Kotlin strings are immutable, so `buf << x` rebinds the buffer
            crate::emit::shared::ops::BinopCase::Append
                if matches!(r.ty.as_ref().map(|t| t.peel_nilable()), Some(crate::ty::Ty::Str)) =>
            {
                return format!("{} += {}", emit_expr(r), args_s[0]);
            }
            // `<<` / `push` → MutableList.add.
            crate::emit::shared::ops::BinopCase::Append => {
                let arg = coerce_list_elem_arg(r, &args[0], &args_s[0]);
                return format!("{}.add({})", emit_expr(r), arg);
            }
            crate::emit::shared::ops::BinopCase::NotBinop => {}
        }
        // Hash key test — only on an actual Map receiver. On a user type
        // (Flash's `has_key?` delegating to its own `key?`) it stays a call.
        if (method == "key?" || method == "has_key?") && recv_is_hash(r) {
            return format!("{}.containsKey({})", emit_expr(r), args_s[0]);
        }
        // `Hash#delete(k)` → `MutableMap.remove(k)` — only on an actual
        // Map receiver (same gate as `key?`): the controller-test
        // `delete(path)` HTTP helper is a real method on the inherited
        // RoundhouseTestCase and must stay a call.
        if method == "delete" && recv_is_hash(r) {
            return format!("{}.remove({})", emit_expr(r), args_s[0]);
        }
        // `Hash#merge(other)` → a new map (`+` yields a read-only Map; the
        // runtime treats it mutably, so re-wrap). Used by the form/link
        // helpers (`{href: …}.merge(opts)`).
        if method == "merge" && method_params_for(recv, method, class_side_call(recv)).is_none() {
            return format!("({} + {}).toMutableMap()", emit_expr(r), args_s[0]);
        }
    }
    if let (Some(r), 2) = (recv, args.len()) {
        if method == "[]=" {
            let idx = if list_index_needs_int_cast(r, &args[0]) {
                format!("({}).toInt()", args_s[0])
            } else {
                args_s[0].clone()
            };
            let val = if recv_is_hash(r) {
                args_s[1].clone()
            } else {
                coerce_list_elem_arg(r, &args[1], &args_s[1])
            };
            return format!("{}[{}] = {}", emit_expr(r), idx, val);
        }
        // `Hash#fetch(k, default)` → `(recv[k] ?: default)` (Ruby returns
        // the value or the default; Kotlin map-get is null for missing).
        if method == "fetch" {
            return format!("({}[{}] ?: {})", emit_expr(r), args_s[0], args_s[1]);
        }
        // `String#tr(from, to)` → `replace` (single-char translation, the
        // only shape the runtime uses: `key.tr("_", "-")`).
        if method == "tr" {
            return format!("{}.replace({}, {})", emit_expr(r), args_s[0], args_s[1]);
        }
    }

    // Zero-arg receiver sends: builtin coercions, then property vs method.
    if let (Some(r), true) = (recv, args.is_empty() && block.is_none()) {
        let rs = if method == "!" { emit_expr(r) } else { crate::emit::shared::core_calls::infix_receiver(r, emit_expr(r)) };
        // A transpiled class that declares the name itself wins over the
        // builtin coercion below. `flash.length` / `flash.empty?` are
        // real methods on the transpiled `ActionDispatch::Flash` — the
        // Ruby source spells them out precisely so every target has
        // them — and rewriting either to Kotlin's `.size` / `.isEmpty()`
        // names something the class doesn't have. A sentinel scrutinee
        // (no arm matches it) drops through to the general call path
        // below, which still sees the real `method`.
        let coercible = if recv_declares_method(r, method) { "\0" } else { method };
        // Namespaced library methods have a qualified registry entry.
        // Honor their own implementation before applying core coercions.
        if let Some(crate::Ty::Class { id, .. }) = r.ty.as_ref().map(crate::Ty::peel_nilable)
            && id.0.as_str().contains("::") && is_instance_method_of(id.0.as_str(), method)
        {
            return format!("{rs}.{}()", camel(method));
        }
        match coercible {
            // `arr.pop` (HeaderStore#delete) drops the last element.
            "pop" if recv_is_array(r) => return format!("{rs}.removeLast()"),
            // A receiver that is statically nil (a Unit call: `assert_nil
            // controller.head(:no_content)`) is evaluated, and is nil.
            "nil?" if matches!(r.ty.as_ref(), Some(crate::ty::Ty::Nil)) => {
                return format!("run {{ {rs}; true }}")
            }
            "nil?" => return format!("({rs} == null)"),
            "!" if is_type_parameter(r) => return format!("({} == null)", generic_truthy(&rs)),
            "!" => return format!("!({rs})"),
            // Ruby's `nil.to_s` is "" where Kotlin's `null.toString()` is
            // "null": a receiver typed as possibly nil defaults first.
            "to_s" => {
                let may_be_nil = match r.ty.as_ref() {
                    Some(crate::ty::Ty::Nil) => true,
                    Some(crate::ty::Ty::Union { variants }) => {
                        variants.iter().any(|v| matches!(v, crate::ty::Ty::Nil))
                    }
                    _ => false,
                };
                return if may_be_nil {
                    let rs = nullable_list_read(r).unwrap_or(rs);
                    format!("({rs} ?: \"\").toString()")
                } else {
                    format!("{rs}.toString()")
                };
            }
            // Symbols are Strings in every target's lowering, so
            // `to_sym` is the identity — drop the call and return the
            // receiver. Same rule as crystal/typescript; without it
            // `action_name.to_sym` renders as a `.toSym` property read
            // that resolves to nothing.
            "to_sym" => return rs,
            "to_i" => return format!("{rs}.toString().toLong()"),
            "to_f" => return format!("{rs}.toString().toDouble()"),
            "empty?" if super::relation::emitting_host() => return format!("rhEmpty({rs})"),
            "empty?" => return format!("{rs}.isEmpty()"),
            "any?" => return format!("{rs}.isNotEmpty()"),
            // An element that is never nil or false makes `none?` mean no elements at all
            "none?" if matches!(
                r.ty.as_ref(),
                Some(crate::ty::Ty::Array { elem })
                    if matches!(**elem, crate::ty::Ty::Str | crate::ty::Ty::Int | crate::ty::Ty::Float | crate::ty::Ty::Sym)
            ) => return format!("{rs}.isEmpty()"),
            "upcase" => return format!("{rs}.uppercase()"),
            "downcase" => return format!("{rs}.lowercase()"),
            "strip" => return format!("{rs}.trim()"),
            "lstrip" => return format!("{rs}.trimStart()"),
            "rstrip" => return format!("{rs}.trimEnd()"),
            "abs" => return format!("kotlin.math.abs({rs})"),
            // Not `.first` / `.last` properties: Ruby answers nil on an empty Array
            "first" if recv_is_array(r) => return format!("{rs}.firstOrNull()"),
            "last" if recv_is_array(r) => return format!("{rs}.lastOrNull()"),
            // `Array#join` with no separator → `joinToString("")`.
            "join" => return format!("{rs}.joinToString(\"\")"),
            // `.length`/`.size`: collections use `.size`, strings `.length`.
            // Both are Kotlin `Int`; `.toLong()` keeps them in the
            // Long-everywhere world (Ruby Integer → Long) so `==` against a
            // Long literal works (`<`/`>` already cross Int/Long, but `==`
            // does not).
            "length" | "size" => {
                return if recv_is_array(r) || recv_is_hash(r) {
                    format!("{rs}.size.toLong()")
                } else {
                    format!("{rs}.length.toLong()")
                };
            }
            // `count` with no args on a collection is `size` (Kotlin's
            // `.count()` extension also works but `.size` avoids a call).
            "count" if recv_is_array(r) || recv_is_hash(r) => {
                return format!("{rs}.size.toLong()");
            }
            // Ruby `Hash#keys`/`#values` return Arrays (ordered, indexable);
            // Kotlin's are a Set/Collection, so materialize a MutableList.
            "keys" if recv_is_hash(r) => return format!("{rs}.keys.toMutableList()"),
            "values" if recv_is_hash(r) => return format!("{rs}.values.toMutableList()"),
            // `freeze`/`to_a` are no-ops. `dup` on a Hash must shallow-
            // copy: `attrs = opts.to_h.dup; attrs.delete(:method)` must
            // leave `opts[:method]` readable (form_with). Identity dup
            // aliases the MutableMap and the delete erases the fetch.
            "dup" if recv_is_hash(r) => return format!("{rs}.toMutableMap()"),
            "freeze" | "dup" | "to_a" => return rs,
            // `to_h` is a no-op on a Hash; on a user type (e.g. `Session`,
            // `Flash`) it's a real `toH()` method — fall through to the call.
            "to_h" if recv_is_hash(r) => return rs,
            _ => {}
        }
        // A `Const` receiver (a class / object like `Db`, `Broadcasts`)
        // means a 0-arg *method* call — unless it names a module/object
        // accessor property (`ActiveRecord.adapter`), which reads as a
        // Kotlin property.
        if matches!(&*r.node, ExprNode::Const { .. }) {
            if is_object_prop(&rs, method) {
                return format!("{rs}.{}", camel(method));
            }
            return format!("{rs}.{}()", camel(method));
        }
        // A `self` receiver: a 0-arg send is a Kotlin method call (`()`)
        // unless it names an accessor-backed property of this class. In
        // Ruby every `self.x` is a method call; the only ones that became
        // Kotlin properties are the `attr_*` / body-ivar fields. This is
        // why `self.before_validation` / `self._adapter_insert` /
        // `self.table_name` (companion) must keep their parens.
        if matches!(&*r.node, ExprNode::SelfRef) {
            return if is_instance_prop(method) {
                format!("{rs}.{}", camel(method))
            } else {
                format!("{rs}.{}()", camel(method))
            };
        }
        // A typed-`Class` receiver whose member is a known zero-arg
        // instance *method* (not a column/accessor property) keeps its
        // `()` — `article.comments` (has-many loader) → `article.comments()`.
        if let Some(cls) = receiver_class_name(r) {
            if is_instance_method_of(&cls, method) {
                return format!("{rs}.{}()", camel(method));
            }
        }
        if !forces_parens(method) && !method.ends_with('?') && !method.ends_with('!') {
            // Attribute read on a non-self instance receiver (its concrete
            // property set isn't known here; default to the read form).
            return format!("{rs}.{}", camel(method));
        }
    }

    // Block → Kotlin trailing lambda. `.each` maps to `.forEach` on
    // Kotlin collections (List: 1 param; Map: destructured `(k, v)`); on
    // a user type (e.g. Flash/Session, whose `each` takes a block param)
    // it stays `each`.
    if let Some(b) = block {
        let recv_arr = recv.is_some_and(|r| ty_is(r.ty.as_ref(), |t| matches!(t, crate::ty::Ty::Array { .. })));
        let recv_hash = recv.is_some_and(|r| ty_is(r.ty.as_ref(), |t| matches!(t, crate::ty::Ty::Hash { .. })));
        // Not bare `a, b` over a List of Lists: that is a lambda of several arguments, where Ruby splats one row.
        // Not `inject` / `each_with_index`: their block takes the row beside another value, not split.
        let recv_rows = crate::emit::shared::row_block::yields_one_row(method) && recv.is_some_and(|r| {
            ty_is(r.ty.as_ref(), |t| matches!(t, crate::ty::Ty::Array { elem } if matches!(&**elem, crate::ty::Ty::Array { .. })))
        });
        let unpack = |params: &[crate::ident::Symbol]| recv_hash || (recv_rows && params.len() > 1);
        // Not `forEach`: the JVM backend's inliner crashes on a loop nested in a large inlined lambda, and `next` needs a loop to continue
        if method == "each"
            && args.is_empty()
            && let (Some(r), ExprNode::Lambda { params, body, .. }) = (recv, &*b.node)
            && ((recv_arr && (params.len() == 1 || (recv_rows && params.len() > 1))) || (recv_hash && params.len() == 2))
        {
            let ps: Vec<String> = params.iter().map(|p| camel(p.as_str())).collect();
            // Not destructured past five: a List has `component1` through `component5` only.
            let row = (recv_rows && ps.len() > 5).then(|| fresh_row_name(params, body));
            let head = match &row {
                Some(row) => row.clone(),
                None if unpack(params) => format!("({})", ps.join(", ")),
                None => ps[0].clone(),
            };
            let outer = DECLARED.with(|d| d.borrow().clone());
            LOOP_DEPTH.with(|l| l.set(l.get() + 1));
            let mut body_s = emit_expr(body);
            LOOP_DEPTH.with(|l| l.set(l.get() - 1));
            DECLARED.with(|d| *d.borrow_mut() = outer);
            if let Some(row) = &row {
                // Not bound under `_`: Kotlin reserves it. Not `val`: the block may reassign its param.
                let binds: Vec<String> = ps.iter().enumerate().filter(|(_, p)| p.as_str() != "_").map(|(i, p)| format!("var {p} = {row}[{i}]")).collect();
                body_s = format!("{}\n{body_s}", binds.join("\n"));
            }
            return format!("for ({head} in {}) {{\n{}\n}}", emit_expr(r), indent(&body_s));
        }
        let kt_method = if method == "each" && (recv_arr || recv_hash) {
            "forEach".to_string()
        } else {
            camel(method)
        };
        let lam = match &*b.node {
            ExprNode::Lambda { params, body, .. } => emit_lambda(params, body, unpack(params)),
            _ => emit_expr(b),
        };
        let base = match recv {
            Some(r) => format!("{}.{kt_method}", crate::emit::shared::core_calls::infix_receiver(r, emit_expr(r))),
            None => kt_method,
        };
        // Kotlin `.map` yields a read-only `List`; roundhouse models arrays
        // as `MutableList`, so coerce back to match declared types.
        let tail = if method == "map" { ".toMutableList()" } else { "" };
        if args.is_empty() {
            return format!("{base} {lam}{tail}");
        }
        return format!("{base}({}) {lam}{tail}", emit_call_args(recv, method, args, None));
    }

    // General call. A trailing `kwargs: true` hash splats into Kotlin named
    // arguments (`truncate(body, length = 100)`) when the callee is known to
    // have matching named params; otherwise it stays a map literal.
    let name = camel(method);
    let call_args = emit_call_args(recv, method, args, None);
    match recv {
        Some(r) => format!("{}.{name}({call_args})", crate::emit::shared::core_calls::infix_receiver(r, emit_expr(r))),
        None => format!("{name}({call_args})"),
    }
}

/// Render a call's argument list, splatting a trailing keyword-args hash
/// (`Hash { kwargs: true }`) into Kotlin named arguments — `key = value` per
/// entry, the `key` camelCased to match the parameter. Only splats when the
/// callee (`receiver.method`) is registered and the keys are a subset of its
/// params; otherwise (Map-param callees like `Broadcasts.append`, or
/// unregistered receivers) the hash stays a map literal. The `kwargs` flag
/// is set by ingest, so it never misfires on a sym-keyed map arg.
fn emit_call_args(recv: Option<&Expr>, method: &str, args: &[Expr], constructed: Option<&crate::ty::Ty>) -> String {
    // Constructor inference has already unified all arguments. A single
    // literal such as [nil] may not constrain the element type on its own.
    // X.new uses instance initialize, even if X.initialize also exists.
    let class_side = constructed.is_none() && class_side_call(recv);
    let receiver_ty = constructed.or_else(|| call_receiver_ty(recv));
    let mut parts = Vec::new();
    visit_call_args(args, || method_params_for(recv, method, class_side), |slot, arg| {
        let value = emit_argument(recv, method, class_side, slot, arg, receiver_ty);
        parts.push(match slot {
            ArgSlot::Keyword(k) => format!("{k} = {value}"),
            ArgSlot::Positional(_) => value,
        });
    });
    parts.join(", ")
}

// Rendering and raw write inference must agree on whether a trailing
// keyword hash fills named slots or a single positional map parameter.
fn visit_call_args(args: &[Expr], params: impl FnOnce() -> Option<HashSet<String>>,
                   mut visit: impl FnMut(ArgSlot<'_>, &Expr)) {
    if let (head, Some(entries)) = crate::emit::shared::args::split_trailing_kwargs(args)
        && !entries.is_empty()
        && let Some(params) = params()
        && let Some(keys) = entries.iter().map(|(key, _)| match &*key.node {
            ExprNode::Lit { value: Literal::Sym { value } } => Some(camel(value.as_str())),
            _ => None,
        }).collect::<Option<Vec<_>>>()
        && keys.iter().all(|k| params.contains(k))
    {
        for (i, arg) in head.iter().enumerate() { visit(ArgSlot::Positional(i), arg); }
        for (k, (_, v)) in keys.iter().zip(entries) { visit(ArgSlot::Keyword(k), v); }
        return;
    }
    for (i, arg) in args.iter().enumerate() { visit(ArgSlot::Positional(i), arg); }
}

#[derive(Clone, Copy)]
enum ArgSlot<'a> {
    Positional(usize),
    Keyword(&'a str),
}

fn emit_argument(
    recv: Option<&Expr>, method: &str, class_side: bool, slot: ArgSlot<'_>, arg: &Expr, receiver_ty: Option<&crate::ty::Ty>,
) -> String {
    use crate::Ty;
    if let Some(ty) = method_param_ty(recv, method, class_side, &slot)
        && (matches!(&*arg.node, ExprNode::Hash { .. } | ExprNode::Array { .. })
            || ty.tuple_branches(arg).is_some() || ty.tuple_sequence(arg).is_some() || ty.accepts_tuple_union(arg)
            || matches!(arg.ty.as_ref().map(crate::ty::Ty::peel_nilable),
                Some(crate::ty::Ty::Tuple { .. } | crate::ty::Ty::Array { .. } | crate::ty::Ty::Hash { .. })))
    {
        if ty.contains_class_param() {
            if let Some(receiver @ crate::ty::Ty::Class { id, args }) = receiver_ty
                && !args.is_empty() && ty.class_binder(id).is_some()
            {
                return emit_generic_literal(arg, &ty.subst_self(receiver));
            }
            let raw = method != "initialize" && matches!(receiver_ty, Some(Ty::Class { args, .. }) if args.is_empty());
            if method == "initialize" || raw {
                // All writes contribute to the receiver type. A named list
                // must use that final storage even if this argument alone
                // suggests a narrower type. Preserve the list's identity.
                let contextual = raw && matches!(ty.peel_nilable(), Ty::Array { .. } | Ty::Hash { .. });
                let storage = if contextual {
                    WRITERS.with_borrow(|plan| plan.writes.get(&arg.span)?.as_ref().map(|r| ty.subst_self(r)))
                } else {
                    None
                };
                if let Some(storage) = storage.or_else(|| ty.argument_storage_type(arg)) {
                    // T itself can widen to Any?, leaving an empty list
                    // without an expected element type. Pin that literal.
                    return emit_storage_value(arg, &storage, contextual);
                }
            }
        }
        if matches!(slot, ArgSlot::Positional(_))
            && let ExprNode::Hash { entries, kwargs: false } = &*arg.node
            && let Some(pinned) = try_emit_pinned_hash(entries, &ty)
        {
            return pinned;
        }
    }
    emit_expr(arg)
}

/// A generic constructor infers its invariant mutable containers from
/// the argument. Pin nested literals to the same storage types as the IR.
pub(super) fn emit_generic_literal(arg: &Expr, ty: &crate::ty::Ty) -> String {
    emit_storage_value(arg, ty, false)
}

fn emit_storage_value(arg: &Expr, ty: &crate::ty::Ty, infer: bool) -> String {
    use crate::ty::Ty;
    if let ExprNode::Seq { exprs } = &*arg.node
        && (infer || ty.tuple_sequence(arg).is_some())
        && let Some((last, prefix)) = exprs.split_last()
    {
        let outer = DECLARED.with(|d| d.borrow().clone());
        let stmts = prefix.iter().map(|e| format!("{}; ", emit_expr(e))).collect::<String>();
        let value = emit_storage_value(last, ty, infer);
        DECLARED.with(|d| *d.borrow_mut() = outer);
        return format!("run {{ {stmts}{value} }}");
    }
    if let ExprNode::If { cond, then_branch: yes, else_branch: no } = &*arg.node
        && (infer || ty.tuple_branches(arg).is_some())
    {
        let (mut then_nn, mut else_nn) = (Vec::new(), Vec::new());
        guarded_nonnull(cond, &mut then_nn, &mut else_nn);
        let yes = with_nonnull(&then_nn, || emit_storage_value(yes, ty, infer));
        let no = with_nonnull(&else_nn, || emit_storage_value(no, ty, infer));
        let test = emit_expr(cond);
        let test = match cond.ty.as_ref() {
            Some(Ty::Bool) => test,
            Some(t) if matches!(t.peel_nilable(), Ty::Bool) => format!("({test}) == true"),
            Some(t) if !t.contains_class_param() && !crate::emit::shared::truth::ty_may_be_false(Some(t)) =>
                format!("({test}) != null"),
            _ => format!("when ({test} as Any?) {{ null, false -> false; else -> true }}"),
        };
        return format!("if ({test}) {{ {yes} }} else {{ {no} }}");
    }
    // Pair and Triple are covariant but mutable collection fields
    // are invariant. Preserve the Ruby collection's identity on widening.
    let widened = !matches!(&*arg.node, ExprNode::Array { .. } | ExprNode::Hash { .. })
        && arg.ty.as_ref().is_some_and(|actual| actual.peel_nilable() != ty.peel_nilable())
        && ty.find_type(&|t| matches!(t, Ty::Array { .. } | Ty::Hash { .. })).is_some();
    // Union values can come from an array literal (List) or an already
    // typed tuple. Evaluate once and restore the target tuple representation.
    if ty.accepts_tuple_union(arg) && let Ty::Tuple { elems } = ty.peel_nilable()
        && matches!(elems.len(), 2 | 3)
    {
        let tuple = if elems.len() == 2 { "Pair(it[0], it[1])" } else { "Triple(it[0], it[1], it[2])" };
        return format!("(({}).let {{ if (it is List<*>) {tuple} else it }} as {})",
            emit_expr(arg), storage_ty(ty));
    }
    if widened || ty.accepts_tuple_union(arg) {
        return format!("({} as {})", emit_expr(arg), storage_ty(ty));
    }
    if let Some(pairs) = ty.tuple_literal(arg) {
        let ctor = match pairs.len() { 2 => "Pair", 3 => "Triple", _ => "listOf" };
        let items = pairs.map(|(ty, item)| emit_storage_value(item, ty, infer)).collect::<Vec<_>>();
        return format!("{ctor}({})", items.join(", "));
    }
    match (&*arg.node, ty.peel_nilable()) {
        (ExprNode::Hash { entries, .. }, Ty::Hash { key, value }) => {
            let pairs = entries.iter().map(|(k, v)| {
                format!("{} to {}", emit_storage_value(k, key, infer), emit_storage_value(v, value, infer))
            }).collect::<Vec<_>>();
            let types = if infer { String::new() } else { format!("<{}, {}>", storage_ty(key), storage_ty(value)) };
            format!("mutableMapOf{types}({})", pairs.join(", "))
        }
        (ExprNode::Array { elements, .. }, Ty::Array { elem }) => {
            let items = elements.iter().map(|e| emit_storage_value(e, elem, infer)).collect::<Vec<_>>();
            let types = if infer { String::new() } else { format!("<{}>", storage_ty(elem)) };
            format!("mutableListOf{types}({})", items.join(", "))
        }
        _ => emit_expr(arg),
    }
}

/// A raw `Box` accepts any instantiation until a method consumes T. A call
/// like `box.put(42)` needs `Box<in Long>`: callers may pass `Box<Long>` or
/// `Box<Any?>`, and reads still have type `Any?` without an unchecked cast.
pub(super) fn parameter_ty(
    ty: &crate::Ty, name: &crate::Symbol, owner: &str, method: &crate::dialect::MethodDef,
    plan: &mut WriterPlan,
) -> String {
    use crate::Ty;
    let Ty::Class { id, args } = ty else { return kotlin_ty(ty) };
    let class = type_name(id.0.as_str());
    let Some(arity) = class_arity(&class).filter(|_| args.is_empty()) else { return kotlin_ty(ty) };

    // Resolve implicit sends relative to the method being scanned, even
    // when it is on another class. Instantiate inputs in that receiver.
    struct Scope<'a> {
        owner: &'a str,
        class_side: bool,
        receiver: Option<Ty>,
        sites: Option<&'a RefCell<HashSet<crate::span::Span>>>,
    }
    impl Scope<'_> {
        fn bind(&self, ty: &Ty) -> Ty {
            self.receiver.as_ref().map_or_else(|| ty.clone(), |r| ty.subst_self(r))
        }
    }

    #[derive(Clone, Default)]
    struct Input {
        ty: Option<Ty>,
        invariant: bool,
    }

    impl Input {
        fn record(&mut self, ty: Ty, invariant: bool) {
            self.invariant |= invariant;
            self.ty = Some(match self.ty.take() {
                Some(previous) if previous == ty => previous,
                Some(previous) if matches!(ty, Ty::Nil) || matches!(previous, Ty::Nil)
                    || previous.peel_nilable() == ty.peel_nilable() =>
                    crate::analyze::union_of(previous, ty),
                Some(_) => Ty::Untyped,
                _ => ty,
            });
        }
    }

    fn is_alias(e: &Expr, aliases: &HashSet<crate::Symbol>) -> bool {
        match &*e.node {
            ExprNode::Var { name, .. } => aliases.contains(name),
            ExprNode::Assign { value, .. } => is_alias(value, aliases),
            ExprNode::If { then_branch, else_branch, .. } =>
                is_alias(then_branch, aliases) || is_alias(else_branch, aliases),
            ExprNode::Case { arms, .. } => arms.iter().any(|arm| is_alias(&arm.body, aliases)),
            ExprNode::Seq { exprs } => exprs.last().is_some_and(|last| is_alias(last, aliases)),
            _ => false,
        }
    }

    // Kotlin infers a fresh literal against the captured input of
    // Store<in T>. An existing mutable collection needs the exact T.
    fn fresh_collection(formal: &Ty, arg: &Expr) -> bool {
        if !formal.contains_class_param() || matches!(formal.peel_nilable(), Ty::TypeParam { .. }) {
            return true;
        }
        match (&*arg.node, formal.peel_nilable()) {
            (ExprNode::Array { elements, .. }, Ty::Array { elem }) =>
                elements.iter().all(|e| fresh_collection(elem, e)),
            (ExprNode::Hash { entries, .. }, Ty::Hash { key, value }) =>
                entries.iter().all(|(k, v)| fresh_collection(key, k) && fresh_collection(value, v)),
            (ExprNode::If { then_branch, else_branch, .. }, _) =>
                fresh_collection(formal, then_branch) && fresh_collection(formal, else_branch),
            (ExprNode::Seq { exprs }, _) => exprs.last().is_some_and(|last| fresh_collection(formal, last)),
            _ => false,
        }
    }

    // Infer each alternative before their joined type erases the difference
    // between an empty collection (no evidence) and an untyped element.
    fn bind_collection(formal: &Ty, id: &crate::ClassId, arg: &Expr, slots: &mut [Option<Ty>]) {
        match &*arg.node {
            ExprNode::If { then_branch, else_branch, .. } => {
                bind_collection(formal, id, then_branch, slots);
                bind_collection(formal, id, else_branch, slots);
            }
            ExprNode::Seq { exprs } => {
                if let Some(last) = exprs.last() { bind_collection(formal, id, last, slots); }
            }
            _ => formal.bind_expr_argument(id, arg, slots),
        }
    }

    // A loop may run zero times, or a later iteration may write through
    // an alias established at the end of an earlier one.
    fn repeat(aliases: &mut HashSet<crate::Symbol>, mut iteration: impl FnMut(&mut HashSet<crate::Symbol>)) {
        loop {
            let mut next = aliases.clone();
            iteration(&mut next);
            let before = aliases.len();
            aliases.extend(next);
            if aliases.len() == before { break; }
        }
    }

    fn scan(e: &Expr, aliases: &mut HashSet<crate::Symbol>, id: &crate::ClassId, scope: &Scope<'_>,
            inputs: &mut [Input], active: &mut HashSet<(RawMethodKey, usize)>) {
        match &*e.node {
            ExprNode::OpAssign { target: LValue::Var { name, .. }, op: OpAssignOp::OrOr, value } => {
                let mut fallback = aliases.clone();
                scan(value, &mut fallback, id, scope, inputs, active);
                if is_alias(value, &fallback) { fallback.insert(name.clone()); }
                aliases.extend(fallback);
                return;
            }
            ExprNode::Assign { target: LValue::Var { name, .. }, value } => {
                scan(value, aliases, id, scope, inputs, active);
                if is_alias(value, aliases) {
                    aliases.insert(name.clone());
                } else {
                    aliases.remove(name);
                }
                return;
            }
            ExprNode::Lambda { params, rest_param, extra_params, block_param, block_locals, body, .. } => {
                let shadowed = params.iter().chain(rest_param).chain(block_param).chain(block_locals)
                    .chain(extra_params.iter().map(|p| &p.name));
                repeat(aliases, |captured| {
                    for name in shadowed.clone() { captured.remove(name); }
                    scan(body, captured, id, scope, inputs, active);
                    for name in shadowed.clone() { captured.remove(name); }
                });
                return;
            }
            ExprNode::While { cond, body, .. } => {
                repeat(aliases, |iteration| {
                    scan(cond, iteration, id, scope, inputs, active);
                    scan(body, iteration, id, scope, inputs, active);
                });
                return;
            }
            ExprNode::Case { scrutinee, arms } => {
                scan(scrutinee, aliases, id, scope, inputs, active);
                let mut joined = HashSet::default();
                for arm in arms {
                    let mut branch = aliases.clone();
                    if let Some(guard) = &arm.guard {
                        scan(guard, &mut branch, id, scope, inputs, active);
                    }
                    scan(&arm.body, &mut branch, id, scope, inputs, active);
                    joined.extend(branch);
                }
                if arms.iter().any(|arm| arm.guard.is_none() && matches!(arm.pattern, Pattern::Wildcard | Pattern::Bind { .. })) {
                    aliases.clear();
                }
                aliases.extend(joined);
                return;
            }
            ExprNode::If { cond, then_branch, else_branch } => {
                scan(cond, aliases, id, scope, inputs, active);
                let mut otherwise = aliases.clone();
                scan(then_branch, aliases, id, scope, inputs, active);
                scan(else_branch, &mut otherwise, id, scope, inputs, active);
                aliases.extend(otherwise);
                return;
            }
            _ => {}
        }
        if let ExprNode::Send { recv, method, args, block, .. } = &*e.node {
            // The receiver may establish a local alias before the send.
            if let Some(r) = recv { scan(r, aliases, id, scope, inputs, active); }
            let implicit = matches!(recv.as_ref().map(|r| &*r.node), None | Some(ExprNode::SelfRef));
            let owner = if implicit { scope.owner.to_owned() } else { parameter_owner(recv.as_ref()).unwrap_or_default() };
            let side = if implicit { scope.class_side } else { class_side_call(recv.as_ref()) };
            let constructor = method.as_str() == "new" && method_params_lookup(&owner, "new", side).is_none();
            let (key, side) = if constructor { ("initialize", false) } else { (method.as_str(), side) };
            let callee = raw_method(&owner, key, side);
            let params = || match &callee {
                Some((_, m)) => Some(m.params.iter().filter(|p| !constructor || p.keyword || p.from_keyword)
                    .map(|p| camel(p.name.as_str())).collect()),
                None => method_params_up_chain(owner.clone(), key, side),
            };
            visit_call_args(args, params, |slot, arg| {
                // A raw argument forwarded to a writer must accept the same
                // inputs. Stop at cycles and keep separate specializations.
                if is_alias(arg, aliases) {
                    if let Some((decl, m)) = &callee && let Some(Ty::Fn(sig)) = &m.signature
                        && let Some(i) = param_index(&sig.params, &slot)
                        && let Some(param) = m.params.get(i)
                        && matches!(&*sig.params[i].ty, Ty::Class { id: other, args } if other == id && args.is_empty())
                    {
                        let key = (decl.clone(), i);
                        if active.insert(key.clone()) {
                            let receiver = if constructor {
                                e.ty.as_ref().map(|t| scope.bind(t))
                            } else if implicit {
                                scope.receiver.clone()
                            } else {
                                recv.as_ref().and_then(|r| r.ty.as_ref()).map(|t| scope.bind(t))
                            };
                            let next = Scope { owner: &decl.0, class_side: side, receiver, sites: None };
                            let mut forwarded = [param.name.clone()].into_iter().collect();
                            scan(&m.body, &mut forwarded, id, &next, inputs, active);
                            active.remove(&key);
                        }
                    }
                }
                let Some(r) = recv.as_ref() else { return };
                if !is_alias(r, aliases) { return; }
                let Some(formal) = method_param_ty(Some(r), method.as_str(), false, &slot) else { return };
                if let Ty::TypeParam { binder, index } = formal.peel_nilable() {
                    if &binder.owner != id { return; }
                    let Some(input) = inputs.get_mut(*index) else { return };
                    let bound = scope.bind(arg.ty.as_ref().unwrap_or(&Ty::Untyped));
                    let mut actual = &bound;
                    if matches!(formal, Ty::Union { .. }) {
                        if matches!(actual, Ty::Nil) { return; }
                        actual = actual.peel_nilable();
                    }
                    input.record(actual.clone(), false);
                } else if matches!(formal.peel_nilable(), Ty::Array { .. } | Ty::Hash { .. })
                    && let Some(binder) = formal.class_binder(id)
                {
                    let invariant = !fresh_collection(&formal, arg);
                    let mut slots = vec![None; binder.names.len()];
                    if let Some(sites) = scope.sites && !arg.span.is_synthetic() {
                        sites.borrow_mut().insert(arg.span);
                    }
                    bind_collection(&formal, id, arg, &mut slots);
                    for (input, slot) in inputs.iter_mut().zip(slots) {
                        if let Some(ty) = slot {
                            input.record(scope.bind(&ty), invariant);
                        }
                    }
                }
            });
            for arg in args { scan(arg, aliases, id, scope, inputs, active); }
            if let Some(b) = block { scan(b, aliases, id, scope, inputs, active); }
            return;
        }
        e.node.for_each_child(&mut |child| scan(child, aliases, id, scope, inputs, active));
    }

    let mut inputs = vec![Input::default(); arity];
    let sites = RefCell::new(HashSet::default());
    let scope = Scope {
        sites: Some(&sites),
        owner,
        class_side: method.receiver == crate::dialect::MethodReceiver::Class,
        receiver: None,
    };
    let mut aliases = [name.clone()].into_iter().collect();
    scan(&method.body, &mut aliases, id, &scope, &mut inputs, &mut HashSet::default());
    let params = inputs.iter().map(|input| match &input.ty {
        Some(ty) if input.invariant || matches!(ty, Ty::Untyped) => storage_ty(ty),
        Some(ty) => format!("in {}", storage_ty(ty)),
        None => "*".to_string(),
    }).collect::<Vec<_>>();
    let declaration = format!("{class}<{}>", params.join(", "));
    let receiver = Ty::Class {
        id: id.clone(),
        args: inputs.into_iter().map(|input| input.ty.unwrap_or(Ty::Untyped)).collect(),
    };
    for site in sites.into_inner() {
        plan.writes.entry(site).and_modify(|previous| {
            if previous.as_ref() != Some(&receiver) { *previous = None; }
        }).or_insert_with(|| Some(receiver.clone()));
    }
    plan.locals.insert(name.clone(), Some(declaration.clone()));
    declaration
}

fn parameter_owner(recv: Option<&Expr>) -> Option<String> {
    let start = match recv.map(|r| &*r.node) {
        Some(ExprNode::Const { path }) => {
            type_name(&path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::"))
        }
        None | Some(ExprNode::SelfRef) => CURRENT_CLASS.with(|c| c.borrow().clone()),
        _ => match call_receiver_ty(recv) {
            Some(crate::ty::Ty::Class { id, .. }) => type_name(id.0.as_str()),
            _ => return None,
        },
    };
    Some(start)
}

fn param_index(params: &[crate::ty::Param], slot: &ArgSlot<'_>) -> Option<usize> {
    use crate::ty::ParamKind;
    match slot {
        ArgSlot::Keyword(name) => params.iter().position(|p|
            matches!(p.kind, ParamKind::Keyword { .. }) && camel(p.name.as_str()) == *name),
        ArgSlot::Positional(i) => params.iter().enumerate().filter(|(_, p)|
            matches!(p.kind, ParamKind::Required | ParamKind::Optional)).nth(*i).map(|(i, _)| i),
    }
}

fn method_param_ty(
    recv: Option<&Expr>,
    method: &str,
    class_side: bool,
    slot: &ArgSlot<'_>,
) -> Option<crate::ty::Ty> {
    let start = parameter_owner(recv)?;
    let mut cur = Some(start);
    let mut guard = 0;
    while let Some(c) = cur {
        guard += 1;
        if c.is_empty() || guard > 32 {
            break;
        }
        let found = METHOD_PARAM_TYS.with(|m| {
            parameter_entry(&m.borrow(), &c, method, class_side)
                .and_then(|params| param_index(params, slot).map(|i| &params[i]))
                .map(|p| (*p.ty).clone())
        });
        if found.is_some() {
            return found;
        }
        cur = CLASS_HIERARCHY.with(|h| h.borrow().get(&c).and_then(|(parent, _)| parent.clone()));
    }
    None
}

/// Build a hash literal as `MutableMap<K, V>` for a concrete parameter
/// type. Values are assigned into the map (`also`) so a `String` literal
/// is accepted as `String?` without an unchecked cast, and a wrong value
/// still fails to compile. `None` when the type is not a pinnable hash
/// — the caller keeps `emit_hash`'s `<String, Any?>` pin.
fn try_emit_pinned_hash(entries: &[(Expr, Expr)], ty: &crate::ty::Ty) -> Option<String> {
    use crate::ty::Ty;
    let Ty::Hash { key, value } = ty else { return None };
    if matches!(key.as_ref(), Ty::Hash { .. } | Ty::Array { .. })
        || matches!(value.as_ref(), Ty::Hash { .. } | Ty::Array { .. })
        || !hash_elem_pinnable(key)
        || !hash_elem_pinnable(value)
    {
        return None;
    }
    let k = kotlin_ty(key);
    let v = kotlin_ty(value);
    if entries.is_empty() {
        return Some(format!("mutableMapOf<{k}, {v}>()"));
    }
    let puts: Vec<String> = entries
        .iter()
        .map(|(ek, ev)| format!("__rhMap[{}] = {}", emit_expr(ek), emit_expr(ev)))
        .collect();
    Some(format!("mutableMapOf<{k}, {v}>().also {{ __rhMap -> {} }}", puts.join("; ")))
}

fn hash_elem_pinnable(ty: &crate::ty::Ty) -> bool {
    use crate::ty::Ty;
    match ty {
        Ty::Untyped | Ty::Var { .. } | Ty::Bottom | Ty::Nil => false,
        Ty::Union { variants } => {
            !variants.is_empty()
                && variants.iter().any(|v| !matches!(v, Ty::Nil))
                && variants.iter().all(|v| match v {
                    Ty::Nil => true,
                    Ty::Untyped | Ty::Var { .. } | Ty::Bottom | Ty::Union { .. } => false,
                    _ => true,
                })
        }
        _ => true,
    }
}

/// Coercion for assigning an untyped value into a nilable scalar
/// property, null preserved. `None` when the property isn't a nilable
/// scalar or the value is already typed.
fn nilable_prop_conversion(base: &str, value: &Expr) -> Option<String> {
    use crate::ty::Ty;
    let rhs_untyped = match value.ty.as_ref() {
        None | Some(Ty::Untyped) => true,
        Some(Ty::Union { variants }) => variants.iter().any(|v| matches!(v, Ty::Untyped)),
        _ => false,
    };
    if !rhs_untyped {
        return None;
    }
    let Some(Ty::Union { variants }) = instance_prop_ty(base) else { return None };
    if !variants.iter().any(|v| matches!(v, Ty::Nil)) {
        return None;
    }
    let inner = variants.iter().find(|v| !matches!(v, Ty::Nil))?;
    let v = emit_expr(value);
    match inner {
        Ty::Str | Ty::Sym => Some(format!("{v}?.toString()")),
        Ty::Int => Some(format!("{v}?.toString()?.toLong()")),
        Ty::Float => Some(format!("{v}?.toString()?.toDouble()")),
        Ty::Bool => Some(format!("{v}?.toString()?.toBoolean()")),
        _ => None,
    }
}

#[cfg(test)]
mod equal_and_hash_pin_tests {
    use super::*;
    use crate::expr::{Expr, ExprNode, Literal};
    use crate::ident::{ClassId, Symbol, VarId};
    use crate::span::Span;
    use crate::ty::Ty;

    fn var(name: &str) -> Expr {
        Expr::new(
            Span::synthetic(),
            ExprNode::Var { id: VarId(0), name: Symbol::from(name) },
        )
    }

    fn send(recv: Expr, method: &str, args: Vec<Expr>) -> Expr {
        Expr::new(
            Span::synthetic(),
            ExprNode::Send {
                recv: Some(recv),
                method: Symbol::from(method),
                args,
                block: None,
                parenthesized: true,
            },
        )
    }

    fn str_lit(s: &str) -> Expr {
        Expr::new(
            Span::synthetic(),
            ExprNode::Lit { value: Literal::Str { value: s.to_string() } },
        )
    }

    fn quota_hash() -> Expr {
        Expr::new(
            Span::synthetic(),
            ExprNode::Hash {
                entries: vec![
                    (str_lit("X-Quota-Remaining"), str_lit("5")),
                    (str_lit("X-New"), str_lit("ok")),
                ],
                kwargs: false,
            },
        )
    }

    #[test]
    fn equal_is_reference_identity() {
        let out = emit_expr(&send(var("store"), "equal?", vec![var("result")]));
        assert_eq!(out, "((store) === (result))");
    }

    #[test]
    fn merge_hash_pins_to_string_nilable_param() {
        reset_method_params();
        register_method_param_tys(
            "HeaderStore",
            "merge!",
            &[crate::ty::Param {
                name: Symbol::from("headers"),
                kind: crate::ty::ParamKind::Required,
                ty: Ty::Hash {
                    key: std::sync::Arc::new(Ty::Str),
                    value: std::sync::Arc::new(Ty::Union { variants: vec![Ty::Str, Ty::Nil].into() }),
                }.into(),
            }],
        );
        let mut recv = var("headers");
        recv.ty = Some(Ty::Class {
            id: ClassId(Symbol::from("ActionController::HeaderStore")),
            args: vec![].into(),
        });
        let out = emit_expr(&send(recv, "merge!", vec![quota_hash()]));
        reset_method_params();
        assert_eq!(
            out,
            "headers.mergeBang(mutableMapOf<String, String?>().also { __rhMap -> __rhMap[\"X-Quota-Remaining\"] = \"5\"; __rhMap[\"X-New\"] = \"ok\" })"
        );
    }

    #[test]
    fn unregistered_hash_arg_keeps_any_pin() {
        reset_method_params();
        let out = emit_expr(&send(var("headers"), "merge!", vec![quota_hash()]));
        assert!(out.contains("mutableMapOf<String, Any?>("), "{out}");
        assert!(!out.contains(".also"), "{out}");
    }
}

/// The Kotlin class a Ruby core exception raises and is subclassed as.
pub(super) fn kotlin_exception_class(name: &str) -> String {
    match name {
        "StandardError" | "RuntimeError" => "RuntimeException".to_string(),
        "ArgumentError" => "IllegalArgumentException".to_string(),
        "IndexError" => "IndexOutOfBoundsException".to_string(),
        other => type_name(other),
    }
}

#[cfg(test)]
mod gsub_string_replacement_tests {
    use super::emit_expr;
    use crate::expr::{Expr, ExprNode, Literal};
    use crate::ident::{ClassId, Symbol, VarId};
    use crate::span::Span;
    use crate::ty::Ty;

    fn node(n: ExprNode) -> Expr {
        Expr::new(Span::synthetic(), n)
    }

    /// A pattern constant, typed `Regexp` as the analyzer types one.
    fn regexp_const() -> Expr {
        let mut e = node(ExprNode::Const { path: vec![Symbol::from("PATTERN")] });
        e.ty = Some(Ty::Class { id: ClassId(Symbol::from("Regexp")), args: vec![].into() });
        e
    }

    fn regex_lit() -> Expr {
        node(ExprNode::Lit { value: Literal::Regex { pattern: "[ab]".into(), flags: "".into() } })
    }

    /// A String-typed variable used as the pattern (a needle, not a Regex).
    fn string_var() -> Expr {
        let mut e = node(ExprNode::Var { id: VarId(1), name: Symbol::from("needle") });
        e.ty = Some(Ty::Str);
        e
    }

    fn gsub_with(pattern: Expr, repl: &str) -> Expr {
        node(ExprNode::Send {
            recv: Some(node(ExprNode::Var { id: VarId(0), name: Symbol::from("name") })),
            method: Symbol::from("gsub"),
            args: vec![pattern, node(ExprNode::Lit { value: Literal::Str { value: repl.to_string() } })],
            block: None,
            parenthesized: true,
        })
    }

    fn gsub(repl: &str) -> Expr {
        gsub_with(regexp_const(), repl)
    }

    /// A String replacement is the replacement, not a table to look the
    /// match up in (`("_")[it.value]` does not compile).
    #[test]
    fn a_string_replacement_is_passed_to_regex_replace() {
        assert_eq!(emit_expr(&gsub("_")), "PATTERN.replace(name, \"_\")");
        assert!(emit_expr(&gsub_with(regex_lit(), "_")).ends_with(".replace(name, \"_\")"));
    }

    /// `$` is a group reference to `Regex.replace`.
    #[test]
    fn a_replacement_with_a_dollar_is_escaped() {
        assert!(emit_expr(&gsub("$")).starts_with("PATTERN.replace(name, Regex.escapeReplacement("));
    }

    /// A String-typed pattern is a needle: not this arm.
    #[test]
    fn a_string_pattern_does_not_take_the_regex_arm() {
        assert!(!emit_expr(&gsub_with(string_var(), "_")).contains("needle.replace(name, \"_\")"));
    }

    /// A Ruby back-reference (`\\1`) keeps the previous path.
    #[test]
    fn a_back_reference_does_not_take_the_regex_arm() {
        let out = emit_expr(&gsub("(\\1)"));
        assert!(!out.contains("PATTERN.replace(name, "), "{out}");
    }

    /// A String pattern, literal or variable, replaces every occurrence of the needle.
    #[test]
    fn a_string_pattern_is_string_replace() {
        let lit = node(ExprNode::Lit { value: Literal::Str { value: "\"".into() } });
        assert_eq!(emit_expr(&gsub_with(lit, "&quot;")), "(name).replace(\"\\\"\", \"&quot;\")");
        assert_eq!(emit_expr(&gsub_with(string_var(), "_")), "(name).replace(needle, \"_\")");
    }
}
