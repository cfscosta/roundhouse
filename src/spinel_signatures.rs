//! The runtime signatures Spinel gives up on, taken out of the tree it compiles (`spinel_loose_signatures.txt`).

use crate::det::{HashMap, HashSet};
use ruby_rbs::node::{MethodDefinitionKind, Node};
use std::ops::Range;

/// Owner, whether a class method, and name.
type Method = (String, bool, String);
/// The parameter's name, or its place where the signature gives none, or `None` for the return.
type Slot = Option<String>;

static TABLE: std::sync::LazyLock<HashMap<Method, HashSet<Slot>>> =
    std::sync::LazyLock::new(|| table(include_str!("spinel_loose_signatures.txt")));

fn table(text: &str) -> HashMap<Method, HashSet<Slot>> {
    let mut out: HashMap<Method, HashSet<Slot>> = HashMap::default();
    for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (method, slot) = line.rsplit_once(' ').expect("a method and a slot");
        // Not the last separator: `[]` and `<=>` hold neither, but an owner always ends before the first.
        let at = method.find(['#', '.']).expect("an owner");
        let key = (method[..at].to_string(), method[at..].starts_with('.'), method[at + 1..].to_string());
        out.entry(key).or_default().insert((slot != "->").then(|| slot.to_string()));
    }
    out
}

/// Take the listed types out of every signature file of the tree.
pub(crate) fn loosen(files: &mut [(String, String)]) {
    for (path, text) in files.iter_mut() {
        if path.starts_with("runtime/") && path.ends_with(".rbs")
            && let Some(loosened) = loosened(text, &TABLE)
        {
            *text = loosened;
        }
    }
}

/// The listed slots no signature file of `files` declares.
pub fn undeclared(files: &[(String, String)]) -> Vec<String> {
    let mut left: Vec<(Method, Slot)> = TABLE.iter().flat_map(|(method, slots)| slots.iter().map(|slot| (method.clone(), slot.clone()))).collect();
    for (_, text) in files.iter().filter(|(path, _)| path.ends_with(".rbs")) {
        // (a signature already untyped still has the slot)
        left.retain(|(method, slot)| {
            let one = [(method.clone(), [slot.clone()].into_iter().collect())].into_iter().collect();
            loosened(text, &one).is_none()
        });
    }
    let shown = |((owner, singleton, name), slot): (Method, Slot)| {
        format!("{owner}{}{name} {}", if singleton { "." } else { "#" }, slot.as_deref().unwrap_or("->"))
    };
    let mut out: Vec<String> = left.into_iter().map(shown).collect();
    out.sort();
    out
}

fn loosened(text: &str, table: &HashMap<Method, HashSet<Slot>>) -> Option<String> {
    let signature = ruby_rbs::node::parse(text).ok()?;
    let mut spans = Vec::new();
    collect(signature.declarations().iter(), "", table, &mut spans);
    if spans.is_empty() {
        return None;
    }
    spans.sort_by_key(|span| std::cmp::Reverse(span.start));
    let mut out = text.to_string();
    for span in spans {
        out.replace_range(span, "untyped");
    }
    Some(out)
}

fn collect<'a>(nodes: impl Iterator<Item = Node<'a>>, parent: &str, table: &HashMap<Method, HashSet<Slot>>, spans: &mut Vec<Range<usize>>) {
    for node in nodes {
        let (name, members) = match node {
            Node::Class(c) => (c.name(), c.members()),
            Node::Module(m) => (m.name(), m.members()),
            Node::MethodDefinition(method) => {
                let singleton = matches!(method.kind(), MethodDefinitionKind::Singleton);
                if let Some(slots) = table.get(&(parent.to_string(), singleton, method.name().as_str().to_string())) {
                    method.overloads().iter().for_each(|overload| types(overload, slots, spans));
                }
                continue;
            }
            _ => continue,
        };
        let mut parts: Vec<String> = Vec::new();
        if !name.namespace().absolute() && !parent.is_empty() {
            parts.push(parent.to_string());
        }
        parts.extend(name.namespace().path().iter().filter_map(|part| if let Node::Symbol(s) = part { Some(s.as_str().to_string()) } else { None }));
        parts.push(name.name().as_str().to_string());
        collect(members.iter(), &parts.join("::"), table, spans);
    }
}

fn types(overload: Node<'_>, slots: &HashSet<Slot>, spans: &mut Vec<Range<usize>>) {
    let Node::MethodDefinitionOverload(overload) = overload else { return };
    let Node::MethodType(method) = overload.method_type() else { return };
    let Node::FunctionType(function) = method.type_() else { return };
    let span = |ty: Node<'_>| {
        let at = ty.location();
        at.start() as usize..at.end() as usize
    };
    if slots.contains(&None) {
        spans.push(span(function.return_type()));
    }
    let positionals = function.required_positionals().iter().chain(function.optional_positionals().iter());
    for (place, param) in positionals.enumerate() {
        let Node::FunctionParam(param) = param else { continue };
        if slots.contains(&Some(param.name().map_or(place.to_string(), |name| name.as_str().to_string()))) {
            spans.push(span(param.type_()));
        }
    }
    for keywords in [function.required_keywords(), function.optional_keywords()] {
        for (name, param) in keywords.iter() {
            if let (Node::Symbol(name), Node::FunctionParam(param)) = (name, param)
                && slots.contains(&Some(name.as_str().to_string()))
            {
                spans.push(span(param.type_()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_listed_parts_of_a_signature_are_loosened() {
        let table = table("# why\nA::B#m x\nA::B#m ->\nA::B.m k\nA::B#[]= v\nA::B#n 1\n");
        let text = "module A\n  class B\n    def m: (Integer x, ?Integer y) -> Array[Integer]\n    def self.m: (Integer x, k: Integer, ?j: String) -> Integer\n    def []=: (Symbol k, Integer v) -> Integer\n    def n: (Integer, Integer) -> Integer\n  end\n  class C\n    def m: (Integer x) -> Integer\n  end\nend\n";
        assert_eq!(
            loosened(text, &table).unwrap(),
            "module A\n  class B\n    def m: (untyped x, ?Integer y) -> untyped\n    def self.m: (Integer x, k: untyped, ?j: String) -> Integer\n    def []=: (Symbol k, untyped v) -> Integer\n    def n: (Integer, untyped) -> Integer\n  end\n  class C\n    def m: (Integer x) -> Integer\n  end\nend\n"
        );
        assert_eq!(loosened("class D\n  def m: () -> Integer\nend\n", &table), None);
    }
}
