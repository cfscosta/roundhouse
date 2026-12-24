//! A model body's `if column_names.include?("status")`, `if table_exists?` and the like: `db/schema.rb` answers them, and
//! Rails asks them once, as the class loads. The branch Rails runs is read as a statement of the body.

use ruby_prism::Node;

use super::prism_api::PrismLocation;
use super::util::{constant_id_str, flatten_statements, string_value};
use crate::schema::Table;

/// `source` with each settled condition taken out and its branch left where it stood, or None where the body has none.
// Not the statements picked out of the tree: a dozen readers of the body flatten it themselves, and all would have to be told.
pub(super) fn settled(source: &[u8], body: Node<'_>, table: &Table) -> Option<Vec<u8>> {
    // Not the schema's own list then: `column_names` leaves those out.
    if source.windows(15).any(|w| w == b"ignored_columns") {
        return None;
    }
    let mut out = source.to_vec();
    let mut any = false;
    for statement in flatten_statements(body) {
        let Some(kept) = branch(&statement, table) else { continue };
        let at = statement.location();
        // A heredoc's lines stand after the statement that opens it, and would be left as code.
        if kept.is_none() && source[at.start_offset()..at.end_offset()].windows(2).any(|w| w == b"<<") {
            continue;
        }
        for i in at.start_offset()..at.end_offset() {
            if out[i] != b'\n' && !kept.as_ref().is_some_and(|k| k.contains(&i)) {
                out[i] = b' ';
            }
        }
        any = true;
    }
    any.then_some(out)
}

/// Where the statements that run stand (none, where nothing does), for a condition the table settles.
fn branch(statement: &Node<'_>, table: &Table) -> Option<Option<std::ops::Range<usize>>> {
    let range = |s: Option<ruby_prism::StatementsNode<'_>>| s.map(|s| s.location().start_offset()..s.location().end_offset());
    if let Some(node) = statement.as_if_node() {
        if answer(&node.predicate(), table)? {
            return Some(range(node.statements()));
        }
        return match node.subsequent() {
            None => Some(None),
            // Not an `elsif`: what is left of it would be no statement.
            Some(rest) => Some(range(rest.as_else_node()?.statements())),
        };
    }
    let node = statement.as_unless_node()?;
    if answer(&node.predicate(), table)? {
        return Some(node.else_clause().and_then(|e| range(e.statements())));
    }
    Some(range(node.statements()))
}

fn answer(condition: &Node<'_>, table: &Table) -> Option<bool> {
    if let Some(both) = condition.as_and_node() {
        return match (answer(&both.left(), table), answer(&both.right(), table)) {
            (Some(false), _) => Some(false),
            (Some(true), right) => right,
            (None, _) => None,
        };
    }
    if let Some(either) = condition.as_or_node() {
        return match (answer(&either.left(), table), answer(&either.right(), table)) {
            (Some(true), _) => Some(true),
            (Some(false), right) => right,
            (None, _) => None,
        };
    }
    if let Some(group) = condition.as_parentheses_node() {
        let inside = flatten_statements(group.body()?);
        let [one] = inside.as_slice() else { return None };
        return answer(one, table);
    }
    let call = condition.as_call_node()?;
    if call.block().is_some() || call.is_safe_navigation() {
        return None;
    }
    let args: Vec<Node<'_>> = call.arguments().map(|a| a.arguments().iter().collect()).unwrap_or_default();
    let on_self = |receiver: Option<Node<'_>>| receiver.is_none_or(|r| r.as_self_node().is_some());
    match (constant_id_str(&call.name()), args.as_slice()) {
        ("!", []) => answer(&call.receiver()?, table).map(|a| !a),
        ("table_exists?", []) if on_self(call.receiver()) => Some(true),
        (question @ ("include?" | "key?" | "has_key?" | "member?"), [name]) => {
            let list = call.receiver()?.as_call_node()?;
            if !on_self(list.receiver()) || list.arguments().is_some() || list.block().is_some() {
                return None;
            }
            match constant_id_str(&list.name()) {
                "column_names" if matches!(question, "include?" | "member?") => {}
                "columns_hash" => {}
                _ => return None,
            }
            // Not a Symbol: both hold Strings, so Rails' answer is a false nobody meant.
            let name = string_value(name)?;
            Some(table.columns.iter().any(|c| c.name.as_str() == name))
        }
        _ => None,
    }
}
