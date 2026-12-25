//! A model reopened in its own file (#1000):
//!
//! ```ruby
//! class Widget < ApplicationRecord
//!   def label = name
//! end
//!
//! class Widget
//!   def extra = "extra"
//! end
//! ```
//!
//! Ruby adds the second body to the class, so the model ingest reads one
//! class whose body goes on through it: the text between the two bodies is
//! blanked, which leaves every offset where the file has it. The classes the
//! blanked text declares are registered from the file as written.

use ruby_prism::Node;

use super::util::{class_name_path, find_all_classes_with_nesting, node_span};
use crate::ingest::prism_api::PrismLocation;

/// The later openings of the class `full`, with whether each is in the lexical scope of the first (`nesting`).
fn reopenings<'pr>(root: &Node<'pr>, first: &ruby_prism::ClassNode<'pr>, full: &[String], nesting: &[String]) -> Vec<(bool, ruby_prism::ClassNode<'pr>)> {
    find_all_classes_with_nesting(root)
        .into_iter()
        .filter(|(scope, _, class)| {
            class.location().start_offset() >= first.location().end_offset()
                && class.body().is_some()
                && class_name_path(class).is_some_and(|path| scope.iter().chain(&path).eq(full))
        })
        .map(|(_, at, class)| (at == nesting, class))
        .collect()
}

/// `source` with each reopening's body made part of the first's; `None` when there is none to add.
pub(super) fn merged(
    source: &[u8],
    root: &Node<'_>,
    first: &ruby_prism::ClassNode<'_>,
    full: &[String],
    nesting: &[String],
) -> Option<Vec<u8>> {
    let mut out = source.to_vec();
    let mut close = first.end_keyword_loc().start_offset();
    let mut any = false;
    for (_, class) in reopenings(root, first, full, nesting).into_iter().filter(|(same_scope, _)| *same_scope) {
        let keyword = class.class_keyword_loc().start_offset();
        let header_end = class.superclass().map_or(class.constant_path().location().end_offset(), |s| s.location().end_offset());
        for byte in out[close..header_end].iter_mut().filter(|b| **b != b'\n') {
            *byte = b' ';
        }
        out[close] = b';';
        // A bare `private` above ends with its own body; `class X` is as long as this.
        out[keyword..keyword + 7].copy_from_slice(b"public;");
        close = class.end_keyword_loc().start_offset();
        any = true;
    }
    (any && super::prism::parse_silent(&out).errors().next().is_none()).then_some(out)
}

/// Reports each reopening [`merged`] left out: its body is not in the model.
pub(super) fn report_left_out(root: &Node<'_>, file: &str, first: &ruby_prism::ClassNode<'_>, full: &[String], nesting: &[String]) {
    for (_, class) in reopenings(root, first, full, nesting) {
        super::prism::push(crate::diagnostic::Diagnostic::unsupported(
            node_span(&class.constant_path(), file),
            None,
            "model reopening",
            format!(
                "`class {}` reopens the model above it from another lexical scope, where its constants are looked up differently, so its body is not added to the model",
                full.join("::")
            ),
        ));
    }
}
