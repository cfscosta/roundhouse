//! Shared operand-type test for the binary-operator classifiers
//! (`add`, `sub`, `mul`, `div_pow`, `modulo`, `cmp`).
//!
//! Each classifier switches on the two operands' `.ty` annotations and,
//! for a concretely-typed pair Ruby has no operator for, returns
//! `Incompatible` — which both refuses emission (a target-side raise)
//! and surfaces an `incompatible_binop` diagnostic. That refusal is only
//! correct when we actually *know* both operand types. When an operand
//! is gradual/unknown we must fall through to native infix instead:
//! flagging it would mis-report valid code (`untyped <= Integer`,
//! `untyped + 1`) as an error and emit a runtime raise on a perfectly
//! good operation.
//!
//! "Gradual/unknown" is four cases:
//!   * `None` — the body-typer left no annotation.
//!   * `Ty::Var` — an unresolved inference variable.
//!   * `Ty::Untyped` — the explicit gradual escape hatch (RBS `untyped`,
//!     or a type the analyzer couldn't refine past it).
//!   * `Ty::Union` with any gradual arm — one gradual variant means we
//!     can't prove the whole value is incompatible (e.g.
//!     `(Float | untyped) * Float`). Checked recursively so nested
//!     unions collapse the same way.

use crate::expr::{Expr, ExprNode};
use crate::ty::Ty;

/// Whether an operand type should suppress binop classification — i.e.
/// the classifier should treat it as `Unknown` and let the emitter fall
/// back to native infix rather than returning `Incompatible`. See the
/// module docs for the four gradual/unknown cases.
pub fn is_gradual_operand(t: Option<&Ty>) -> bool {
    match t {
        None | Some(Ty::Var { .. }) | Some(Ty::Untyped) => true,
        // Not `Incompatible`: a request-params value is whatever the request carried, so its operators are the native ones.
        Some(Ty::Class { id, .. }) if id.0.as_str() == crate::analyze::PARAM_VALUE => true,
        Some(Ty::Union { variants }) => {
            variants.iter().any(|v| is_gradual_operand(Some(v)))
        }
        _ => false,
    }
}

/// Admission comes from the operator's defining method, never the class label.
pub fn is_user_operator_receiver(receiver: &crate::expr::Expr) -> bool {
    receiver.decisions & crate::expr::RESOLVED_OPERATOR_RECEIVER != 0
}

/// An ordered number: `Int`, `Float`, `Numeric`/`BigDecimal`/`Rational`, or
/// a union whose every arm is one (`Float | Integer`, `Numeric | Integer`).
/// Ruby's arithmetic and comparison are defined between any two of them, so
/// for these the classifiers treat the pair like `Int` and `Float`.
pub fn is_number(ty: &Ty) -> bool {
    match ty {
        Ty::Int | Ty::Float => true,
        Ty::Class { id, .. } => matches!(id.0.as_str(), "Numeric" | "BigDecimal" | "Rational"),
        Ty::Union { variants } => !variants.is_empty() && variants.iter().all(is_number),
        _ => false,
    }
}

/// Only the lhs is checked: `Array - Set` raises `TypeError` in Ruby.
pub fn is_set_receiver(t: Option<&Ty>) -> bool {
    matches!(t, Some(Ty::Class { id, .. }) if id.0.as_str() == "Set")
}

/// An infix operator's strength in Ruby, loosest first, for the ones a target writes infix too.
fn infix_strength(method: &str) -> Option<u8> {
    Some(match method {
        "==" | "!=" | "<" | "<=" | ">" | ">=" => 0,
        "|" | "^" => 1,
        "&" => 2,
        "<<" | ">>" => 3,
        "+" | "-" => 4,
        "*" | "/" | "%" => 5,
        _ => return None,
    })
}

/// `emitted`, the text of `operand` of the infix operator `parent`, in parentheses where the text alone would be read as
/// another expression: Ruby's tree has `(a + b) % c`, and `a + b % c` is not it. `right` is the argument's side.
pub fn grouped_operand(parent: &str, operand: &Expr, right: bool, emitted: String) -> String {
    let ExprNode::Send { recv: Some(_), method, args, block: None, .. } = &*operand.node else { return emitted };
    let (Some(outer), Some(inner)) = (infix_strength(parent), infix_strength(method.as_str())) else { return emitted };
    // A target may write the operator as a call, which needs none. Crystal's floored `/` is infix still.
    let infix = emitted.contains(&format!(" {} ", method.as_str())) || method.as_str() == "/" && emitted.contains(" // ");
    if args.len() != 1 || !infix || is_wrapped(&emitted) {
        return emitted;
    }
    // The bitwise operators' strength against the others is not the same in every target.
    let bitwise = |s: u8| (1..=3).contains(&s);
    // Joining Strings to the right makes no difference, and is how a long one is built.
    let joins = parent == "+" && method.as_str() == "+" && matches!(operand.ty, Some(Ty::Str));
    let needs = inner < outer || inner == outer && (right && !joins || inner == 0) || inner != outer && (bitwise(inner) || bitwise(outer));
    if needs { format!("({emitted})") } else { emitted }
}

/// An Integer's `/` or `%` by an Integer, which Ruby floors (`-7 / 2` is -4, `-7 % 3` is 2) and most targets' own operator
/// does not: `Some(true)` for the division.
pub fn floors(method: &str, lhs: &Expr, rhs: &Expr) -> Option<bool> {
    match method {
        "/" if matches!(super::div_pow::classify_div_pow(lhs, rhs), super::div_pow::DivPowCase::IntFloor) => Some(true),
        "%" if matches!(super::modulo::classify_modulo(lhs, rhs), super::modulo::ModuloCase::IntFloor) => Some(false),
        _ => None,
    }
}

/// Whether the text is one parenthesized expression already.
fn is_wrapped(s: &str) -> bool {
    if !s.starts_with('(') || !s.ends_with(')') {
        return false;
    }
    let mut depth = 0i32;
    // Not the parentheses of a String in the text.
    let (mut quoted, mut escaped) = (false, false);
    for (i, c) in s.char_indices() {
        if quoted {
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
            continue;
        }
        match c {
            '"' => quoted = true,
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 && i + 1 < s.len() {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrapper_encloses_the_whole_text() {
        assert!(is_wrapped("(a + (b))"));
        assert!(is_wrapped("(\")\" + a)"));
        assert!(!is_wrapped("(a) + (b)"));
        assert!(!is_wrapped("(\"(\".size | 1) + b(2)"));
    }

    #[test]
    fn missing_var_and_untyped_are_gradual() {
        assert!(is_gradual_operand(None));
        assert!(is_gradual_operand(Some(&Ty::Var {
            var: crate::ident::TyVar(0),
        })));
        assert!(is_gradual_operand(Some(&Ty::Untyped)));
    }

    #[test]
    fn concrete_types_are_not_gradual() {
        assert!(!is_gradual_operand(Some(&Ty::Int)));
        assert!(!is_gradual_operand(Some(&Ty::Str)));
    }

    #[test]
    fn union_is_gradual_iff_an_arm_is() {
        // A union of fully-concrete arms is NOT gradual — Ruby may still
        // raise on it (e.g. `Int | Nil`), so the classifier keeps
        // checking.
        let concrete = Ty::Union {
            variants: vec![Ty::Int, Ty::Nil].into(),
        };
        assert!(!is_gradual_operand(Some(&concrete)));

        // One gradual arm makes the whole union gradual.
        let with_untyped = Ty::Union {
            variants: vec![Ty::Float, Ty::Untyped].into(),
        };
        assert!(is_gradual_operand(Some(&with_untyped)));

        // Nesting collapses recursively.
        let nested = Ty::Union {
            variants: vec![
                Ty::Union {
                    variants: vec![Ty::Untyped, Ty::Untyped].into(),
                },
                Ty::Int,
            ].into(),
        };
        assert!(is_gradual_operand(Some(&nested)));
    }
}
