//! What a send on the receiver of `inherited(child)` runs.
//!
//! The hook runs before `child`'s own body, so `child.label` is answered by the class `child` was made from: the hook's
//! owner or a class under it, then their ancestors. A `label` outside that family never runs there.

use crate::App;
use crate::det::HashSet;
use crate::dialect::{MethodDef, MethodReceiver};
use crate::expr::{Expr, ExprNode, SINGLETON_BODY};
use crate::ident::{ClassId, Symbol};

use super::SourceContractIndex;
use super::constructor::{ConstructorMutationContext, changes_lookup, literal_method_name};

/// Of the methods `hook` calls on its receiver, the ones the owner's family answers with definitions that all leave
/// constructor lookup alone. Empty where that cannot be told.
pub(super) fn harmless_methods(
    app: &App,
    index: &SourceContractIndex<'_>,
    context: &ConstructorMutationContext<'_>,
    owner: &ClassId,
    hook: &MethodDef,
) -> HashSet<Symbol> {
    let (mut called, mut given_code) = (HashSet::default(), HashSet::default());
    if let Some(receiver) = hook.params.first().map(|param| &param.name) {
        called_on(&hook.body, receiver, &mut called, &mut given_code);
    }
    called.retain(|name| context.app_methods.contains(name) && !given_code.contains(name));
    if called.is_empty() {
        return called;
    }
    let family = Family::of(index, owner);
    let Some(extended) = family.extended_modules(app, index, context) else { return HashSet::default() };
    called.retain(|name| {
        let mut answered = false;
        let harmless = super::methods(app).filter(|(_, method)| method.name == *name).all(|(class, method)| {
            let runs = match method.receiver {
                MethodReceiver::Class => family.classes.contains(class) || family.modules.contains(class),
                MethodReceiver::Instance => extended.contains(class),
            };
            answered |= runs && method.receiver == MethodReceiver::Class && family.line.contains(class);
            !runs || !changes_lookup(method, context)
        });
        harmless && answered
    });
    called
}

/// The methods called by name on `receiver` itself, and those of them that some call may hand code to run: a block, or
/// an argument that isn't a literal. What that code does to the receiver isn't in the method's own body.
fn called_on(expr: &Expr, receiver: &Symbol, called: &mut HashSet<Symbol>, given_code: &mut HashSet<Symbol>) {
    if let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &*expr.node
        && matches!(&*recv.node, ExprNode::Var { name, .. } if name == receiver)
    {
        called.insert(method.clone());
        if block.is_some() || !args.iter().all(|arg| matches!(&*arg.node, ExprNode::Lit { .. })) {
            given_code.insert(method.clone());
        }
    }
    expr.node.for_each_child(&mut |child| called_on(child, receiver, called, given_code));
}

struct Family {
    /// The hook's owner and its ancestors: what answers unless something nearer does.
    line: HashSet<ClassId>,
    /// `line` and every class under the owner, each of which may be the one `child` was made from.
    classes: HashSet<ClassId>,
    /// The modules `classes` include: a concern's hook extends its includer, and its `class_methods` are the includer's.
    modules: HashSet<ClassId>,
}

impl Family {
    fn of(index: &SourceContractIndex<'_>, owner: &ClassId) -> Self {
        let mut line = HashSet::default();
        let mut next = Some(owner);
        while let Some(class) = next.filter(|class| line.insert((*class).clone())) {
            next = index.parent(class);
        }
        let mut classes = line.clone();
        let mut pending: Vec<&ClassId> = index.children.get(owner).into_iter().flatten().collect();
        while let Some(class) = pending.pop() {
            if classes.insert(class.clone()) {
                pending.extend(index.children.get(class).into_iter().flatten());
            }
        }
        let modules = with_included(index, classes.iter().flat_map(|class| index.includes(class)).cloned().collect());
        Self { line, classes, modules }
    }

    /// The app's modules some class of the family may be extended with, or `None` where one is not named. Read as the
    /// scan of constructor lookup reads a mixin: on the class itself, on its constant, or on a hook's receiver.
    fn extended_modules(
        &self,
        app: &App,
        index: &SourceContractIndex<'_>,
        context: &ConstructorMutationContext<'_>,
    ) -> Option<HashSet<ClassId>> {
        let mut found = Extended { family: self, app, index, context, modules: HashSet::default(), unnamed: false };
        crate::lower::for_each_owned_hook_body_ref(app, &mut |owner, body| found.visit(owner, body));
        (!found.unnamed).then(|| with_included(index, found.modules))
    }
}

/// `modules` and the modules they include.
fn with_included(index: &SourceContractIndex<'_>, modules: HashSet<ClassId>) -> HashSet<ClassId> {
    let mut all = HashSet::default();
    let mut pending: Vec<ClassId> = modules.into_iter().collect();
    while let Some(module) = pending.pop() {
        if all.insert(module.clone()) {
            pending.extend(index.includes(&module).iter().cloned());
        }
    }
    all
}

struct Extended<'a> {
    family: &'a Family,
    app: &'a App,
    index: &'a SourceContractIndex<'a>,
    context: &'a ConstructorMutationContext<'a>,
    modules: HashSet<ClassId>,
    unnamed: bool,
}

impl Extended<'_> {
    fn resolve(&self, spelling: &str) -> Vec<ClassId> {
        let name = spelling.trim_start_matches("::");
        self.context.owner_aliases.resolve(name, name.len() != spelling.len()).cloned().collect()
    }

    fn names_family(&self, spelling: &str) -> bool {
        self.resolve(spelling).iter().any(|class| self.family.classes.contains(class))
    }

    fn add(&mut self, spelling: &str) {
        let modules = self.resolve(spelling);
        let leaf = spelling.rsplit("::").next().unwrap_or(spelling);
        // `Mixer = Labels; extend Mixer`: the constant is another name of some module.
        self.unnamed |= modules.is_empty()
            && super::classes(self.app).any(|class| class.constants.iter().any(|(name, _)| name.as_str() == leaf));
        self.modules.extend(modules.into_iter().filter(|module| self.index.modules.contains(module)));
    }

    fn visit(&mut self, owner: Option<&ClassId>, expr: &Expr) {
        if let ExprNode::Send { recv, method, args, .. } = &*expr.node {
            self.mixin(owner, expr, recv.as_ref(), method.as_str(), args);
        }
        expr.node.for_each_child(&mut |child| self.visit(owner, child));
    }

    fn mixin(&mut self, owner: Option<&ClassId>, expr: &Expr, recv: Option<&Expr>, method: &str, args: &[Expr]) {
        if matches!(method, "send" | "public_send" | "__send__") {
            if let Some((name, rest)) = args.split_first().and_then(|(first, rest)| Some((literal_method_name(first)?, rest))) {
                self.mixin(owner, expr, recv, name, rest);
            }
            return;
        }
        let singleton = recv.and_then(|recv| match &*recv.node {
            ExprNode::Send { recv, method, .. } if method.as_str() == "singleton_class" => Some(recv.as_ref()),
            _ => None,
        });
        let target = match method {
            "extend" => recv,
            "include" | "prepend" if singleton.is_some() => singleton.flatten(),
            "include" | "prepend" if recv.is_none() && expr.decisions & SINGLETON_BODY != 0 => None,
            _ => return,
        };
        let on_family = match target.map(|target| &*target.node) {
            None | Some(ExprNode::SelfRef) => {
                if !owner.is_some_and(|owner| self.family.classes.contains(owner) || self.family.modules.contains(owner)) {
                    return;
                }
                true
            }
            Some(ExprNode::Const { .. }) => {
                if !target.and_then(spelling).is_some_and(|name| self.names_family(&name)) {
                    return;
                }
                true
            }
            // A hook's receiver, where the hook is a module's the family includes. Any other may still be one of them.
            Some(_) => owner.is_some_and(|owner| self.family.modules.contains(owner) || self.family.classes.contains(owner)),
        };
        for arg in args {
            match (&*arg.node, spelling(arg)) {
                (_, Some(name)) => self.add(&name),
                (ExprNode::SelfRef, _) => self.modules.extend(owner.cloned()),
                _ => self.unnamed |= on_family,
            }
        }
    }
}

/// A constant as written, with its leading `::`.
fn spelling(expr: &Expr) -> Option<String> {
    let ExprNode::Const { path } = &*expr.node else { return None };
    Some(path.iter().map(|part| part.as_str()).collect::<Vec<_>>().join("::"))
}
