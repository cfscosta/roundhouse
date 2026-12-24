//! A model body's `if column_names.include?("status")`, `if table_exists?` and the like: `db/schema.rb` answers them, and
//! Rails asks them once, as the class loads. The branch Rails runs is read as a statement of the body.

use ruby_prism::Node;

use super::prism_api::PrismLocation;
use super::util::{constant_id_str, flatten_statements, string_value};
use crate::schema::Table;

/// The settings that make `column_names` and `columns_hash` other than the table's own list.
const FILTERS: [&str; 2] = ["ignored_columns", "only_columns"];

/// What the app's files do to Rails' own answers.
#[derive(Default)]
pub(super) struct Exceptions {
    /// Classes and modules of the files that write one of [`FILTERS`].
    ignoring: crate::det::HashSet<String>,
    /// Those of the files that define one of the questions themselves (active_hash's `column_names`).
    answering: crate::det::HashSet<String>,
    /// What any file extends an object with, by its last name: `ancestry_of` follows no `extend`.
    extended: crate::det::HashSet<String>,
    /// A file does either for a class it does not name.
    unnamed: bool,
}

fn holds(source: &[u8], text: &str) -> bool {
    source.windows(text.len()).any(|w| w == text.as_bytes())
}

impl Exceptions {
    pub(super) fn record(&mut self, source: &[u8]) {
        // The whole name: `def self.column_names_for_export` answers nothing here.
        let whole = |text: String| {
            source.windows(text.len()).enumerate().any(|(at, w)| {
                w == text.as_bytes() && !source.get(at + text.len()).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'?' | b'!' | b'='))
            })
        };
        let filters = FILTERS.iter().any(|name| holds(source, name));
        let answers = ["column_names", "columns_hash", "table_exists?"]
            .iter()
            .any(|name| ["def ", "def self.", "define_method(:"].iter().any(|before| whole(format!("{before}{name}"))));
        let extends = holds(source, "extend");
        if !filters && !answers && !extends {
            return;
        }
        let mut names = Names::default();
        ruby_prism::Visit::visit(&mut names, &super::prism::parse_silent(source).node());
        self.extended.extend(names.extended);
        self.unnamed |= (filters || answers) && names.owners.is_empty();
        if filters {
            self.ignoring.extend(names.owners.iter().cloned());
        }
        if answers {
            self.answering.extend(names.owners);
        }
    }

    fn touch(&self, ancestry: Option<crate::det::HashSet<String>>) -> bool {
        let Some(ancestry) = ancestry else { return true };
        self.unnamed
            || self.answering.iter().any(|name| self.extended.contains(name.rsplit("::").next().unwrap_or(name)))
            || ancestry.iter().any(|name| {
                let name = name.trim_start_matches("::");
                self.ignoring.contains(name) || self.answering.contains(name)
            })
    }
}

/// The classes and modules a file declares, or makes a [`FILTERS`] write on, by their whole names: `ActiveHash::Base` is not
/// `ActiveRecord::Base`.
#[derive(Default)]
struct Names {
    nesting: Vec<String>,
    owners: crate::det::HashSet<String>,
    extended: crate::det::HashSet<String>,
}

impl Names {
    fn open(&mut self, path: &Node<'_>) {
        let written = super::model::EnumConstants::path(path).unwrap_or_default();
        let name = match (written.strip_prefix("::"), self.nesting.last()) {
            (Some(top), _) => top.to_string(),
            (None, Some(outer)) => format!("{outer}::{written}"),
            (None, None) => written,
        };
        self.owners.insert(name.clone());
        self.nesting.push(name);
    }
}

impl<'pr> ruby_prism::Visit<'pr> for Names {
    fn visit_class_node(&mut self, node: &ruby_prism::ClassNode<'pr>) {
        self.open(&node.constant_path());
        ruby_prism::visit_class_node(self, node);
        self.nesting.pop();
    }
    fn visit_module_node(&mut self, node: &ruby_prism::ModuleNode<'pr>) {
        self.open(&node.constant_path());
        ruby_prism::visit_module_node(self, node);
        self.nesting.pop();
    }
    // `ApplicationRecord.ignored_columns = …`, from an initializer.
    fn visit_call_node(&mut self, node: &ruby_prism::CallNode<'pr>) {
        let name = constant_id_str(&node.name());
        if FILTERS.iter().any(|filter| name.starts_with(filter)) {
            let on = node.receiver().and_then(|r| super::model::EnumConstants::path(&r));
            self.owners.extend(on.map(|path| path.trim_start_matches("::").to_string()));
        } else if name == "extend" {
            let modules = node.arguments().into_iter().flat_map(|a| a.arguments().iter().filter_map(|a| super::model::EnumConstants::path(&a)).collect::<Vec<_>>());
            self.extended.extend(modules.map(|path| path.rsplit("::").next().unwrap_or_default().to_string()));
        }
        ruby_prism::visit_call_node(self, node);
    }
}

/// `source` with each settled condition taken out and its branch left where it stood, or None where the body has none.
// Not the statements picked out of the tree: a dozen readers of the body flatten it themselves, and all would have to be told.
/// `named_at`: where the body sets `self.table_name`; a condition before it asks another table.
pub(super) fn settled(
    source: &[u8],
    body: Node<'_>,
    table: &Table,
    named_at: Option<usize>,
    class: &str,
    constants: &super::model::EnumConstants,
) -> Option<Vec<u8>> {
    if !["column_names", "columns_hash", "table_exists?"].iter().any(|name| holds(source, name))
        || FILTERS.iter().any(|name| holds(source, name))
        || constants.column_exceptions.touch(constants.ancestry_of(class))
    {
        return None;
    }
    let mut out = source.to_vec();
    let mut any = false;
    for statement in flatten_statements(body) {
        let Some(kept) = branch(&statement, table) else { continue };
        let at = statement.location();
        if named_at.is_some_and(|named| at.start_offset() < named) {
            continue;
        }
        // A heredoc's lines stand after the statement that opens it: they would be left as code, or lost from the branch kept.
        if source[at.start_offset()..at.end_offset()].windows(2).any(|w| w == b"<<") {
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
