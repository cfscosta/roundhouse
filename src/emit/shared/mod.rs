//! Cross-target emitter helpers.
//!
//! Logic used by more than one per-target emitter (`crystal/`, `go/`, …)
//! lives here — classifiers that reduce a shared decision to a small
//! enum, renderers that produce target-neutral text the emitters embed
//! verbatim, etc. This keeps the top of `emit/` as one entry per target
//! plus this module, and gives a clear home for shared code that
//! doesn't fit the structured-to-structured lowering pattern in
//! `crate::lower`.

pub mod add;
pub mod args;
pub mod cmp;
pub mod div_pow;
pub mod eq;
pub mod fn_call;
pub mod hoist;
pub mod interp;
pub mod modulo;
pub mod mul;
pub mod operand;
pub mod regex_literal;
pub mod row_block;
pub mod ops;
pub mod schema_sql;
pub mod seed_sql;
pub mod set_op;
pub mod string_bytes;
pub mod sub;

pub mod utf8_chr;

/// Some targets put both Ruby receivers in one namespace. Check the
/// target's actual dispatch key and leave a visible stub even when the
/// caller is outside the diagnostic collection scope.
pub(super) fn receiver_collision<K: Eq + std::hash::Hash>(
    seen: &mut crate::det::HashMap<K, crate::dialect::MethodReceiver>,
    key: K,
    class: &crate::dialect::LibraryClass,
    method: &crate::dialect::MethodDef,
    target: &str,
) -> Option<String> {
    let previous = seen.insert(key, method.receiver)?;
    (previous != method.receiver).then(|| {
        super::diagnostics::report_unsupported(
            method.body.span,
            target,
            "instance and class method collision",
            format!("{}.{}", class.name.0, method.name),
        )
    })
}
