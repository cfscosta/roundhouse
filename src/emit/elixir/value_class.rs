//! Value semantics for the linked Ruby classes. Thread a method's receiver
//! and locals through branches and folds. No process-global object store.
use crate::{
    dialect::{LibraryClass, MethodDef, MethodReceiver},
    expr::{BoolOpKind, Expr, ExprNode as N, InterpPart, LValue, Literal, OpAssignOp},
};
use std::fmt::Write;

fn quote(text: &str) -> String {
    serde_json::to_string(text).unwrap().replace("#{", "\\#{")
}

pub(super) fn compile(class: &LibraryClass, module: &str) -> Result<String, String> {
    let mut out = format!(
        "defmodule {module} do\n  @moduledoc false\n  alias Roundhouse.RelationHost, as: H\n  import Kernel, except: [spawn: 1]\n"
    );
    if module == "ActiveRecord.Relation" {
        out += include_str!("../../../runtime/elixir/v2/relation_api.ex.inc");
        for method in class.methods() {
            let name = method.name.as_str();
            match name {
                "count" | "distinct" | "none" | "take" | "second" | "last" | "exists?"
                | "delete_all" | "first_or_create" => writeln!(
                    out,
                    "  def {name}(rows) when is_map(rows), do: elem(run_{name}(rows),1)"
                )
                .unwrap(),
                "offset" | "limit" | "minimum" | "maximum" | "sum_integer" | "where_missing"
                | "where_associated" => {
                    writeln!(out, "  def {name}(rows,x), do: elem(run_{name}(rows,x),1)").unwrap()
                }
                "joins" | "left_outer_joins" | "left_joins" | "preload" | "includes" => writeln!(
                    out,
                    "  def {name}(rows,x), do: elem(run_{name}(rows,List.wrap(x)),1)"
                )
                .unwrap(),
                "having" => {
                    out += "  def having(rows,sql,args), do: elem(run_having(rows,sql,args),1)\n"
                }
                "update_all" => {
                    out += "  def update_all(rows,attrs) when is_map(rows), do: elem(run_update_all(rows,H.columns(attrs)),1)\n"
                }
                _ => {}
            }
        }
        if class
            .methods()
            .any(|m| m.name.as_str() == "write_in_batches")
        {
            out += "  def in_batches(rows,n), do: {:batch,rows,n}\n  def delete_all({:batch,rows,n}), do: elem(run_write_in_batches(rows,n,%{},true),1)\n  def update_all({:batch,rows,n},attrs), do: elem(run_write_in_batches(rows,n,H.columns(attrs),false),1)\n";
        }
    }
    for method in class.methods() {
        Compiler { class }.method(&mut out, method)?;
    }
    out.push_str("end\n");
    Ok(out)
}

struct Compiler<'a> {
    class: &'a LibraryClass,
}

impl Compiler<'_> {
    fn method(&self, out: &mut String, m: &MethodDef) -> Result<(), String> {
        let name = m.name.as_str();
        let static_method = m.receiver == MethodReceiver::Class;
        let ctor = name == "initialize";
        let mut params = vec![];
        let mut initial = vec![];
        if !ctor && !static_method {
            params.push("record".to_owned());
            initial.push("record: record".to_owned());
        } else {
            initial.push("record: %{}".to_owned());
        }
        for p in &m.params {
            let id = format!("v_{}", p.name);
            initial.push(format!("{id}: {id}"));
            let default = match &p.default {
                Some(e) if !m.params.iter().any(|x| x.rest) => format!(r" \\ {}", self.expr(e)?),
                _ => String::new(),
            };
            params.push(format!("{id}{default}"));
        }
        let public = if ctor {
            "new".into()
        } else if static_method || matches!(name, "to_a" | "first") {
            name.to_owned()
        } else {
            format!("run_{name}")
        };
        let body = self.expr(&m.body).map_err(|e| format!("{name}: {e}"))?;
        let result = if ctor {
            "s.record"
        } else if static_method {
            "answer"
        } else {
            "{s.record, answer}"
        };
        let answer = if ctor { "_" } else { "answer" };
        let returns = crate::lower::model_to_library::contains_return(&m.body);
        let body = if returns {
            let caught = if static_method { "_record" } else { "record" };
            let value = if static_method {
                "value"
            } else {
                "{record, value}"
            };
            format!(
                "try do\n{answer} = ({body})\n{result}\ncatch {{:returned, {caught}, value}} -> {value}\nend"
            )
        } else {
            format!("{answer} = ({body})\n{result}")
        };
        writeln!(
            out,
            "  def {public}({}) do\n    s = %{{{}}}\n    {}\n  end",
            params.join(", "),
            initial.join(", "),
            body.replace('\n', "\n    ")
        )
        .unwrap();
        Ok(())
    }

    fn expr(&self, e: &Expr) -> Result<String, String> {
        let render = |v: &Expr| self.expr(v);
        let join = |vs: &[Expr], sep: &str| {
            Ok::<_, String>(
                vs.iter()
                    .map(render)
                    .collect::<Result<Vec<_>, _>>()?
                    .join(sep),
            )
        };
        Ok(match &*e.node {
            N::Lit { value } => match value {
                Literal::Nil => "nil".into(),
                Literal::Bool { value } => value.to_string(),
                Literal::Int { value } => value.to_string(),
                Literal::Float { value } => format!("{value:?}"),
                Literal::Str { value } => quote(value),
                Literal::Sym { value } => quote(value.as_str()),
                Literal::Regex { pattern, .. } => format!(
                    "Regex.compile!({}, \"u\")",
                    quote(&pattern.replace("\\u0085", "\\x{85}"))
                ),
            },
            N::Var { name, .. } => format!("s.v_{name}"),
            N::SelfRef => "s.record".into(),
            N::Ivar { name } => format!("s.record.{name}"),
            N::Const { path } => path
                .iter()
                .map(|n| n.as_str())
                .collect::<Vec<_>>()
                .join("."),
            N::Array { elements, .. } => format!("[{}]", join(elements, ", ")?),
            N::Hash { entries, .. } => {
                let mut pairs = Vec::new();
                for (k, v) in entries {
                    pairs.push(format!("{} => {}", render(k)?, render(v)?));
                }
                format!("%{{{}}}", pairs.join(", "))
            }
            N::StringInterp { parts } => {
                let mut fields = Vec::new();
                for p in parts {
                    fields.push(match p {
                        InterpPart::Text { value } => quote(value),
                        InterpPart::Expr { expr } => format!("to_string({})", render(expr)?),
                    });
                }
                format!("IO.iodata_to_binary([{}])", fields.join(", "))
            }
            N::BoolOp {
                op, left, right, ..
            } => format!(
                "({} {} {})",
                render(left)?,
                if *op == BoolOpKind::And { "&&" } else { "||" },
                render(right)?
            ),
            N::Seq { exprs } if exprs.is_empty() => "nil".into(),
            N::Seq { exprs } => format!("({})", join(exprs, "\n")?),
            N::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let (cond, yes, no) = (render(cond)?, render(then_branch)?, render(else_branch)?);
                format!(
                    "({{s, v}} = if {cond} do\nv = {yes}\n{{s, v}}\nelse\nv = {no}\n{{s, v}}\nend\nv)"
                )
            }
            N::While {
                cond,
                body,
                until_form: false,
            } => format!(
                "(s = H.loop(s, fn s -> {} end, fn s ->\n_ = {}\ns\nend)\nnil)",
                render(cond)?,
                render(body)?
            ),
            N::Return { value } => format!(
                "(v = {}\nthrow({{:returned, s.record, v}}))",
                render(value)?
            ),
            N::Assign { target, value } | N::OpAssign { target, value, .. } => {
                let id = match target {
                    LValue::Var { name, .. } => format!("s.v_{name}"),
                    LValue::Ivar { name } => format!("s.record.{name}"),
                    _ => return Err("unsupported assignment".into()),
                };
                let rhs = render(value)?;
                let rhs = match &*e.node {
                    N::OpAssign {
                        op: OpAssignOp::Add,
                        ..
                    } => format!("H.add({id}, {rhs})"),
                    N::OpAssign {
                        op: OpAssignOp::Sub,
                        ..
                    } => format!("({id} - {rhs})"),
                    N::OpAssign { .. } => return Err("unsupported compound assignment".into()),
                    _ => rhs,
                };
                Self::update(&id, &rhs)?
            }
            N::Cast { value, .. } => render(value)?,
            N::Send {
                recv,
                method,
                args,
                block,
                ..
            } => self.send(recv.as_ref(), method.as_str(), args, block.as_ref())?,
            _ => return Err(format!("unlinked expression at {:?}", e.span)),
        })
    }

    fn update(target: &str, rhs: &str) -> Result<String, String> {
        Ok(if let Some(field) = target.strip_prefix("s.record.") {
            format!("(v = {rhs}\ns = %{{s | record: Map.put(s.record, :{field}, v)}}\nv)")
        } else {
            let key = target
                .strip_prefix("s.")
                .ok_or("mutation requires an addressable receiver")?;
            format!("(v = {rhs}\ns = Map.put(s, :{key}, v)\nv)")
        })
    }

    fn send(
        &self,
        recv: Option<&Expr>,
        name: &str,
        args: &[Expr],
        block: Option<&Expr>,
    ) -> Result<String, String> {
        let r = recv
            .map(|v| self.expr(v))
            .transpose()?
            .unwrap_or_else(|| "s.record".into());
        let xs = args
            .iter()
            .map(|v| self.expr(v))
            .collect::<Result<Vec<_>, _>>()?;
        let a = xs.first().map_or("", String::as_str);
        let b = xs.get(1).map_or("", String::as_str);
        let tail = if xs.is_empty() {
            String::new()
        } else {
            format!(", {}", xs.join(", "))
        };
        if let Some(block) = block {
            let N::Lambda { params, body, .. } = &*block.node else {
                return Err("non-lambda block".into());
            };
            let keys = params.iter().map(|v| format!("v_{v}")).collect::<Vec<_>>();
            let arg = if keys.len() == 1 {
                keys[0].clone()
            } else {
                format!("{{{}}}", keys.join(", "))
            };
            let init = keys
                .iter()
                .map(|k| format!("s = Map.put(s, :{k}, {k})"))
                .collect::<Vec<_>>()
                .join("\n");
            let body = self.expr(body)?;
            return Ok(match name {
                "each" => format!(
                    "(s = Enum.reduce({r}, s, fn {arg},s ->\n{init}\n_ = {body}\ns\nend)\nnil)"
                ),
                "map" | "any?" => format!("Enum.{name}({r}, fn {arg} ->\n{init}\n{body}\nend)"),
                _ => return Err(format!("unlinked iterator {name}")),
            });
        }
        if name == "last" && xs.len() == 1 {
            return Ok(format!("Enum.take({r}, -({a}))"));
        }
        if self.class.methods().any(|m| m.name.as_str() == name) {
            let method = if matches!(name, "first" | "to_a") {
                name.to_owned()
            } else {
                format!("run_{name}")
            };
            let call = format!("__MODULE__.{method}({r}{tail})");
            return Ok(
                if recv.is_none_or(|v| matches!(*v.node, N::SelfRef | N::Var { .. })) {
                    let key = &r[2..];
                    format!(
                        "({{updated, answer}} = {call}\ns = Map.put(s, :{key}, updated)\nanswer)"
                    )
                } else {
                    format!("elem({call}, 1)")
                },
            );
        }
        Ok(match name {
            "clone" | "dup" | "to_sym" => r,
            "adapter" => "H".into(),
            "raise" => format!("raise({})", xs.last().ok_or("missing error message")?),
            "to_i" => format!("H.integer({r})"),
            "to_s" => format!("H.string({r})"),
            "inspect" => format!("inspect({r})"),
            "nil?" => format!("is_nil({r})"),
            "!" => format!("(!({r}))"),
            "==" | "!=" | "<" | ">" | ">=" | "<=" | "-" => format!("({r} {name} {a})"),
            "+" => format!("H.add({r}, {a})"),
            "is_a?" => match a {
                "Array" => format!("is_list({r})"),
                "String" => format!("is_binary({r})"),
                "Hash" => format!("is_map({r})"),
                _ => return Err(format!("unknown type {a}")),
            },
            "match?" => format!("Regex.match?({r}, {a})"),
            "length" => format!("H.size({r})"),
            "empty?" => format!("({r} in [nil, [], %{{}}, \"\"])"),
            "include?" => format!("H.contains({r}, {a})"),
            "key?" => format!("Map.has_key?({r}, {a})"),
            "merge" => format!("Map.merge({r}, {a})"),
            "join" => format!("Enum.join({r}{tail})"),
            "split" if b == "-1" => format!("String.split({r}, {a})"),
            "split" => format!("String.split({r}, {a}, parts: {b})"),
            "gsub" => format!("String.replace({r}{tail})"),
            "strip" => format!("String.trim({r})"),
            "upcase" => format!("String.upcase({r})"),
            "start_with?" => format!("String.starts_with?({r}{tail})"),
            "end_with?" => format!("String.ends_with?({r}{tail})"),
            "[]" if xs.len() == 2 => format!("String.slice({r}{tail})"),
            "[]" => format!("H.at({r}{tail})"),
            "[]=" => Self::update(&r, &format!("Map.put({r}{tail})"))?,
            "<<" | "push" => Self::update(&r, &format!("({r} ++ [{}])", xs.join(", ")))?,
            "quote_column_name"
            | "escape_value"
            | "select_integer_rows"
            | "select_rows"
            | "execute_ddl"
            | "changes" => format!("H.{name}({})", xs.join(", ")),
            "ids"
            | "primary_key"
            | "table_name"
            | "schema_columns"
            | "_table_sql"
            | "_columns_sql"
            | "_hydrate_all"
            | "_join_tail"
            | "decode_plucked"
            | "_lock_column"
            | "_lock_bump_sql"
            | "_written_sql"
            | "preload_associations" => format!("H.{name}({r}{tail})"),
            "build" => format!("H.build(s.record{tail})"),
            "persist" => Self::update(a, &format!("H.persist({r}{tail})"))?,
            _ => return Err(format!("unlinked method {name}")),
        })
    }
}
