//! The statements that ran on a class, in one list.
//!
//! A `LibraryClass` keeps its constants, class variables, calls, includes and
//! methods in lists apart, so no one of them says what ran before what, and a
//! source offset doesn't either: a Concern's `included do` runs at the
//! `include`, and a class macro's body at its call. `LibraryClass::ran` says
//! it. The walk of the body adds each statement as it takes it, a block what
//! it runs at the `include`, and an expanded macro what it ran in place of its
//! call. A model's is read off its body ([`of_model`]).
//!
//! It stands beside those lists and points at their items by span. A pass that
//! drops an item has nothing to keep in step, as it is not asked for. One that
//! adds an item calls [`record`], or [`record_at`] for what an `include`
//! brought. Left unrecorded, the item is placed by its own offset, wrong for
//! one another file wrote; the `emit_and_run` harness fails on it
//! ([`unrecorded`]). A class a pass puts together may have no list, and is
//! ordered by offsets alone.

use serde::{Deserialize, Serialize};

use crate::dialect::{LibraryClass, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode, LValue, MacroStep};
use crate::span::{FileId, Span};

/// One statement that ran on the class, or one item of it: a constant is its
/// value, a method its name.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyStatement {
    /// Where it is written, which may be in a Concern or a macro.
    pub span: Span,
    /// The macro call that ran it (`ExprCold::macro_step`): two calls run one
    /// written statement twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<MacroStep>,
    /// Where in the class's own file it ran: its own start, or the end of the
    /// `include` or call that ran it.
    pub at: u32,
}

impl BodyStatement {
    /// One the class writes itself.
    pub fn own(span: Span) -> Self {
        BodyStatement { span, step: None, at: span.start }
    }
}

/// Puts each of `late` where its `at` says: after what ran there or before.
pub fn insert(ran: &mut Vec<BodyStatement>, late: Vec<BodyStatement>) {
    for statement in late {
        let index = ran.iter().rposition(|s| s.at <= statement.at).map_or(0, |i| i + 1);
        ran.insert(index, statement);
    }
}

/// What ran on a model, whose body is in order already. What its Concerns'
/// blocks gave it stands after the `include`.
pub fn of_model(model: &Model) -> Vec<BodyStatement> {
    let mut at = 0;
    let items = model.body.iter().map(|item| match item {
        ModelBodyItem::Method { method, .. } => (method.name_span, None),
        ModelBodyItem::Unknown { expr, .. } => {
            let statement = match &*expr.node {
                ExprNode::Assign { target: LValue::Const { .. }, value } => value,
                _ => expr,
            };
            (statement.span, statement.cold().macro_step)
        }
        _ => (item.span(), None),
    });
    let mut ran: Vec<BodyStatement> = Vec::new();
    for (span, step) in items.filter(|(span, _)| !span.is_synthetic()) {
        let own = step.map_or(span, |step| step.at);
        if own.file == model.span.file && own.start < at {
            // A macro call's own argument, which Ruby evaluates ahead of all the call runs.
            insert(&mut ran, vec![BodyStatement { span, step, at: own.start }]);
            continue;
        }
        if own.file == model.span.file {
            at = own.start;
        }
        ran.push(BodyStatement { span, step, at });
    }
    // `mattr_*` defaults are kept beside the body.
    let seeds = model.class_attr_defaults.values().filter(|value| !value.span.is_synthetic()).map(|value| {
        let step = value.cold().macro_step;
        let own = step.map_or(value.span, |step| step.at);
        BodyStatement { span: value.span, step, at: if own.file == model.span.file { own.start } else { 0 } }
    });
    insert(&mut ran, seeds.collect());
    ran
}

/// Records what a pass has just given `lc`, each where it is written in the
/// class's own file. For what another file wrote, [`record_at`].
pub fn record(lc: &mut LibraryClass) {
    let late = unrecorded(lc).map(|(_, s)| s).collect();
    insert(&mut lc.ran, late);
}

/// The same for what ran at `at` in the class's file, wherever it is written:
/// the end of the `include` that brought it.
pub fn record_at(lc: &mut LibraryClass, at: u32) {
    let late = unrecorded(lc).map(|(_, s)| BodyStatement { at, ..s }).collect();
    insert(&mut lc.ran, late);
}

/// What `lc` holds and `ran` does not have, with its kind. Not what no source
/// file wrote, whose offsets say nothing, nor its methods, most of which a
/// pass generates.
pub fn unrecorded(lc: &LibraryClass) -> impl Iterator<Item = (&'static str, BodyStatement)> {
    let of = |kind: &'static str, e: &Expr| {
        let step = e.cold().macro_step;
        (kind, BodyStatement { span: e.span, step, at: step.map_or(e.span.start, |step| step.at.start) })
    };
    lc.constants
        .iter()
        .map(move |(_, value)| of("constant", value))
        .chain(lc.class_ivar_initializers.iter().map(move |e| of("class variable", e)))
        .chain(lc.unknown_calls.iter().map(move |e| of("call", e)))
        .chain(lc.include_spans.iter().map(|span| ("include", BodyStatement::own(*span))))
        .filter(|(_, s)| s.span.file != FileId(0) && !lc.ran.iter().any(|r| r.span == s.span && r.step == s.step))
}
