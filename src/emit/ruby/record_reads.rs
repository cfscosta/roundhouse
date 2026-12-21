//! What a page asks of the records it reads, answered without building it again each time.
//!
//! A chain on an association (`room.messages.where(…)`) asks each row `has_attribute?` before it seats the owner on
//! it (`inverse_seating`), which reads the model's lists of columns. The shared model lowering writes a list in the
//! shape every target lowers, an Array built by the method that answers it: on a Ruby VM, two new Arrays per row.
//!
//! CRuby and JRuby trees only, last of the model passes: the strict targets and Spinel keep the shared shape.

use crate::dialect::{LibraryClass, MethodDef, MethodReceiver};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;

/// The class-level lists of column names a record's reads consult.
const NAME_LISTS: [&str; 2] = ["schema_columns", "schema_attribute_api_names"];

pub(super) fn apply(lcs: &mut [LibraryClass]) {
    for method in lcs.iter_mut().flat_map(|lc| lc.methods.iter_mut()) {
        freeze_name_list(method);
    }
}

/// `[:id, :title]` -> `[:id, :title].freeze`: a literal of names frozen where it is written is one Array on CRuby,
/// made when the method is compiled. Only a body that is nothing but a list of names, so a method that computes
/// its answer keeps computing it.
fn freeze_name_list(method: &mut MethodDef) {
    if method.receiver != MethodReceiver::Class || !NAME_LISTS.contains(&method.name.as_str()) {
        return;
    }
    let ExprNode::Array { elements, .. } = &*method.body.node else { return };
    if !elements.iter().all(|e| matches!(&*e.node, ExprNode::Lit { value: Literal::Sym { .. } })) {
        return;
    }
    let list = method.body.clone();
    let freeze = Symbol::from("freeze");
    let frozen = ExprNode::Send { recv: Some(list.clone()), method: freeze, args: vec![], block: None, parenthesized: false };
    method.body = Expr { node: Box::new(frozen), ..list };
}
