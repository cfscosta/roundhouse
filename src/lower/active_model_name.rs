//! `ActiveModel::Name.new(self, nil, "Post")` in a library class (a form object answering `model_name` as another
//! model), lowered to the runtime's own constructor: the name and the forms Rails derives from it, each written in.
//!
//! The runtime's `ActiveModel::Name` holds the six forms the model lowering computes (`schema::push_schema_methods`);
//! it derives none, as a strict target has no inflector. Rails' `(klass, namespace, name)` is a different signature, so
//! the call raised ArgumentError (given 3, expected 6) the first time a form was built. Only the literal-name shape is
//! claimed: `Name.new(self)` names the class itself, and a name read at run time has no forms to write in.

use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;
use crate::span::Span;

pub fn lower_active_model_name(app: &mut crate::app::App) {
    for lc in &mut app.library_classes {
        for method in &mut lc.methods {
            rewrite(&mut method.body);
        }
    }
}

fn rewrite(expr: &mut Expr) {
    expr.node.for_each_child_mut(&mut |c| rewrite(c));
    let ExprNode::Send { recv: Some(recv), method, args, .. } = &mut *expr.node else { return };
    let is_name = matches!(&*recv.node, ExprNode::Const { path } if path.iter().map(|s| s.as_str()).eq(["ActiveModel", "Name"]));
    if !is_name || method.as_str() != "new" || args.len() != 3 {
        return;
    }
    let literal = |e: &Expr| match &*e.node {
        ExprNode::Lit { value: Literal::Str { value } } => Some(value.clone()),
        _ => None,
    };
    let namespace_nil = matches!(&*args[1].node, ExprNode::Lit { value: Literal::Nil });
    let (true, true, Some(name)) = (matches!(&*args[0].node, ExprNode::SelfRef), namespace_nil, literal(&args[2])) else { return };
    let span = expr.span;
    let underscored = crate::naming::snake_case(&name.replace("::", "/"));
    let singular = underscored.replace('/', "_");
    let element = crate::naming::snake_case(name.rsplit("::").next().unwrap_or(&name));
    let str_lit = |value: String| Expr::new(span, ExprNode::Lit { value: Literal::Str { value } });
    *args = vec![
        str_lit(name.clone()),
        str_lit(crate::i18n::humanize(&element)),
        str_lit(element),
        str_lit(singular.clone()),
        str_lit(crate::naming::pluralize(&singular)),
        Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: Symbol::from(underscored.as_str()) } }),
    ];
}
