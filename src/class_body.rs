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
//! brought, or [`record_before`] for what runs ahead of another statement. Left unrecorded, the item is placed by its own offset, wrong for
//! one another file wrote; the `emit_and_run` harness fails on it
//! ([`unrecorded`]). A class a pass puts together may have no list, and is
//! ordered by offsets alone.

use serde::{Deserialize, Serialize};

use crate::dialect::{LibraryClass, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode, LValue, MacroStep};
use crate::span::{FileId, Span};

/// A class's list, as what orders the class reads it.
#[derive(Clone, Copy, Debug)]
pub struct ClassBody<'a> {
    /// The file of a model's own statements. What another file wrote, and no
    /// block ran, is ahead of them.
    pub file: Option<FileId>,
    /// In run order.
    pub statements: &'a [BodyStatement],
}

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

/// The expression the list knows a statement by: a constant is its value.
fn statement_of(expr: &Expr) -> &Expr {
    match &*expr.node {
        ExprNode::Assign { target: LValue::Const { .. }, value } => value,
        _ => expr,
    }
}

/// What ran on a model: its body, which is in run order already. What a
/// Concern's block or a macro gave it stands after the `include` or call.
pub fn of_model(model: &Model) -> Vec<BodyStatement> {
    let mut at = 0;
    let items = model.body.iter().map(|item| match item {
        ModelBodyItem::Method { method, .. } => (method.name_span, None),
        ModelBodyItem::Unknown { expr, .. } => {
            let statement = statement_of(expr);
            (statement.span, statement.cold().macro_step)
        }
        _ => (item.span(), None),
    });
    let mut ran: Vec<BodyStatement> = Vec::new();
    for (span, step) in items.filter(|(span, _)| !span.is_synthetic()) {
        let own = step.map_or(span, |step| step.at);
        // One written above where the body has come to is what an `include` or a call ran there.
        if own.file == model.span.file {
            at = at.max(own.start);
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

/// Where an item of a class body runs. Compares within one class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BodyPlace {
    index: usize,
    /// Whether the list has it; if not, it is ahead of the statement at `index`.
    listed: bool,
    /// Its own start, among those of one `index`.
    start: u32,
}

impl ClassBody<'_> {
    /// Where the item `span` names runs.
    pub fn place(&self, span: Span) -> BodyPlace {
        self.find(span, None).unwrap_or_else(|| {
            let foreign = self.file.is_some_and(|file| span.file != file);
            self.place_at(if foreign { 0 } else { span.start })
        })
    }

    /// The same for a statement, which a macro's call may have run.
    pub fn place_of(&self, statement: &Expr) -> BodyPlace {
        let statement = statement_of(statement);
        match statement.cold().macro_step {
            Some(step) => self.find(statement.span, Some(step)).unwrap_or_else(|| self.place(step.at)),
            None => self.place(statement.span),
        }
    }

    /// Whether `a` runs no later than `b`; none when the list has not both,
    /// and two files wrote them.
    pub fn runs_by(&self, a: &Expr, b: &Expr) -> Option<bool> {
        let (first, second) = (self.place_of(a), self.place_of(b));
        ((first.listed && second.listed) || a.span.file == b.span.file).then(|| first <= second)
    }

    /// Where the class's own statement at `offset` runs; with none there,
    /// after those ahead of it.
    pub fn place_at(&self, offset: u32) -> BodyPlace {
        let own = self.statements.iter().position(|s| s.step.is_none() && s.at == offset && s.span.start == offset);
        let index = own.unwrap_or_else(|| self.statements.iter().rposition(|s| s.at < offset).map_or(0, |i| i + 1));
        BodyPlace { index, listed: own.is_some(), start: offset }
    }

    /// The statement that is, or most closely holds, `span`.
    fn find(&self, span: Span, step: Option<MacroStep>) -> Option<BodyPlace> {
        let index = self
            .statements
            .iter()
            .enumerate()
            .filter(|(_, s)| s.step == step && s.span.contains(span))
            .min_by_key(|(_, s)| s.span.end - s.span.start)?
            .0;
        Some(BodyPlace { index, listed: true, start: span.start })
    }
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

/// The same for what runs right ahead of `next`, a statement `lc` has, and
/// where `next` does, whichever file wrote it.
pub fn record_before(lc: &mut LibraryClass, next: Span) {
    let Some(index) = lc.ran.iter().position(|s| s.span == next) else { return record(lc) };
    let at = lc.ran[index].at;
    let late: Vec<_> = unrecorded(lc).map(|(_, s)| BodyStatement { at, ..s }).collect();
    lc.ran.splice(index..index, late);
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
