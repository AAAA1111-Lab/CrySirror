// SPDX-License-Identifier: MPL-2.0
//! Pickled Python syntax trees (`_ast`/`ast` node objects) to the
//! interpreter's syntax tree. Screen language 1 screens in compiled
//! scripts carry their code as the `ast.Module` upstream built at parse
//! time: Python 2.7 node classes for 6.11–7.x, Python 3.9 classes for 8.0.
//! Pickled nodes arrive as shell objects whose `__dict__` holds the node
//! fields.

use crysirror_python::ast::*;
use crysirror_python::{Payload, Value, Vm, ops};

pub struct Conv<'a> {
    pub vm: &'a mut Vm,
    /// Python 2 trees (`Name('None')` is the constant).
    pub py2: bool,
}

type R<T> = Result<T, String>;

fn loc(line: u32) -> Loc {
    Loc { line, col: 0 }
}

impl Conv<'_> {
    fn cls(&self, v: &Value) -> String {
        let t = ops::type_of(self.vm, v);
        t.dict_get_str_raw("_shell_name")
            .and_then(|x| x.as_str().map(str::to_owned))
            .unwrap_or_else(|| ops::type_name(self.vm, v))
    }

    /// A field; Python `None` and missing fields are `None`.
    fn f(&self, v: &Value, name: &str) -> Option<Value> {
        let v = match v {
            Value::Obj(o) => ops::get_raw_attr(o, name),
            _ => None,
        }?;
        if v.is_none() { None } else { Some(v) }
    }

    fn req(&self, v: &Value, name: &str) -> R<Value> {
        self.f(v, name)
            .ok_or_else(|| format!("{} node without {name}", self.cls(v)))
    }

    fn list(&mut self, v: &Value, name: &str) -> R<Vec<Value>> {
        match self.f(v, name) {
            Some(l) => ops::collect(self.vm, &l).map_err(|_| format!("{name} is not a list")),
            None => Ok(Vec::new()),
        }
    }

    fn string(&mut self, v: &Value) -> String {
        match v.as_str() {
            Some(s) => s.to_owned(),
            None => match ops::bytes_of(v) {
                Some(b) => String::from_utf8_lossy(&b).into_owned(),
                None => ops::str(self.vm, v).unwrap_or_default(),
            },
        }
    }

    fn str_field(&mut self, v: &Value, name: &str) -> Option<String> {
        let x = self.f(v, name)?;
        Some(self.string(&x))
    }

    fn line(&self, v: &Value, parent: u32) -> u32 {
        match self.f(v, "lineno") {
            Some(Value::Int(i)) if i > 0 => i as u32,
            _ => parent,
        }
    }

    pub fn module(&mut self, v: &Value) -> R<Vec<Stmt>> {
        self.stmts(v, "body", 1)
    }

    fn stmts(&mut self, v: &Value, name: &str, parent: u32) -> R<Vec<Stmt>> {
        let mut rv = Vec::new();
        for s in self.list(v, name)? {
            rv.push(self.stmt(&s, parent)?);
        }
        Ok(rv)
    }

    fn exprs(&mut self, v: &Value, name: &str, line: u32) -> R<Vec<Expr>> {
        let mut rv = Vec::new();
        for e in self.list(v, name)? {
            rv.push(self.expr(&e, line)?);
        }
        Ok(rv)
    }

    fn expr_field(&mut self, v: &Value, name: &str, line: u32) -> R<Expr> {
        let e = self.req(v, name)?;
        self.expr(&e, line)
    }

    fn opt_expr(&mut self, v: &Value, name: &str, line: u32) -> R<Option<Expr>> {
        match self.f(v, name) {
            Some(e) => Ok(Some(self.expr(&e, line)?)),
            None => Ok(None),
        }
    }

    fn opt_box(&mut self, v: &Value, name: &str, line: u32) -> R<Option<Box<Expr>>> {
        Ok(self.opt_expr(v, name, line)?.map(Box::new))
    }

    fn boxed(&mut self, v: &Value, name: &str, line: u32) -> R<Box<Expr>> {
        Ok(Box::new(self.expr_field(v, name, line)?))
    }

    fn stmt(&mut self, v: &Value, parent: u32) -> R<Stmt> {
        let line = self.line(v, parent);
        let cls = self.cls(v);
        let kind = match cls.as_str() {
            "FunctionDef" | "AsyncFunctionDef" => StmtKind::FunctionDef {
                name: self.str_field(v, "name").unwrap_or_default(),
                args: Box::new(self.arguments(v, line)?),
                body: self.stmts(v, "body", line)?,
                decorators: self.exprs(v, "decorator_list", line)?,
                returns: self.opt_box(v, "returns", line)?,
                is_async: cls == "AsyncFunctionDef",
            },
            "ClassDef" => {
                let mut keywords = self.keywords(v, line)?;
                let mut bases = self.exprs(v, "bases", line)?;
                self.star_args(v, line, &mut bases, &mut keywords)?;
                StmtKind::ClassDef {
                    name: self.str_field(v, "name").unwrap_or_default(),
                    bases,
                    keywords,
                    body: self.stmts(v, "body", line)?,
                    decorators: self.exprs(v, "decorator_list", line)?,
                }
            }
            "Return" => StmtKind::Return(self.opt_expr(v, "value", line)?),
            "Delete" => StmtKind::Delete(self.exprs(v, "targets", line)?),
            "Assign" => StmtKind::Assign {
                targets: self.exprs(v, "targets", line)?,
                value: self.expr_field(v, "value", line)?,
            },
            "AugAssign" => StmtKind::AugAssign {
                target: self.expr_field(v, "target", line)?,
                op: self.binop(v)?,
                value: self.expr_field(v, "value", line)?,
            },
            "AnnAssign" => StmtKind::AnnAssign {
                target: self.expr_field(v, "target", line)?,
                annotation: self.expr_field(v, "annotation", line)?,
                value: self.opt_expr(v, "value", line)?,
                simple: self.f(v, "simple").is_some_and(|s| ops::truthy(self.vm, &s).unwrap_or(false)),
            },
            "Print" => StmtKind::Print {
                dest: self.opt_expr(v, "dest", line)?,
                values: self.exprs(v, "values", line)?,
                nl: self.f(v, "nl").is_some_and(|s| ops::truthy(self.vm, &s).unwrap_or(true)),
            },
            "For" | "AsyncFor" => StmtKind::For {
                target: self.expr_field(v, "target", line)?,
                iter: self.expr_field(v, "iter", line)?,
                body: self.stmts(v, "body", line)?,
                orelse: self.stmts(v, "orelse", line)?,
                is_async: cls == "AsyncFor",
            },
            "While" => StmtKind::While {
                test: self.expr_field(v, "test", line)?,
                body: self.stmts(v, "body", line)?,
                orelse: self.stmts(v, "orelse", line)?,
            },
            "If" => StmtKind::If {
                test: self.expr_field(v, "test", line)?,
                body: self.stmts(v, "body", line)?,
                orelse: self.stmts(v, "orelse", line)?,
            },
            "With" | "AsyncWith" => {
                let items = if self.f(v, "items").is_some() {
                    let mut items = Vec::new();
                    for i in self.list(v, "items")? {
                        items.push(WithItem {
                            context: self.expr_field(&i, "context_expr", line)?,
                            vars: self.opt_expr(&i, "optional_vars", line)?,
                        });
                    }
                    items
                } else {
                    vec![WithItem {
                        context: self.expr_field(v, "context_expr", line)?,
                        vars: self.opt_expr(v, "optional_vars", line)?,
                    }]
                };
                StmtKind::With {
                    items,
                    body: self.stmts(v, "body", line)?,
                    is_async: cls == "AsyncWith",
                }
            }
            "Raise" => {
                if self.py2 {
                    StmtKind::Raise {
                        exc: self.opt_expr(v, "type", line)?,
                        cause: None,
                        py2_value: self.opt_expr(v, "inst", line)?,
                        py2_tb: self.opt_expr(v, "tback", line)?,
                    }
                } else {
                    StmtKind::Raise {
                        exc: self.opt_expr(v, "exc", line)?,
                        cause: self.opt_expr(v, "cause", line)?,
                        py2_value: None,
                        py2_tb: None,
                    }
                }
            }
            "TryExcept" | "Try" => StmtKind::Try {
                body: self.stmts(v, "body", line)?,
                handlers: self.handlers(v, line)?,
                orelse: self.stmts(v, "orelse", line)?,
                finalbody: self.stmts(v, "finalbody", line)?,
            },
            "TryFinally" => StmtKind::Try {
                body: self.stmts(v, "body", line)?,
                handlers: Vec::new(),
                orelse: Vec::new(),
                finalbody: self.stmts(v, "finalbody", line)?,
            },
            "Assert" => StmtKind::Assert {
                test: self.expr_field(v, "test", line)?,
                msg: self.opt_expr(v, "msg", line)?,
            },
            "Import" => StmtKind::Import(self.aliases(v)?),
            "ImportFrom" => StmtKind::ImportFrom {
                module: self.str_field(v, "module"),
                names: self.aliases(v)?,
                level: match self.f(v, "level") {
                    Some(Value::Int(i)) => i.max(0) as u32,
                    _ => 0,
                },
            },
            "Exec" => StmtKind::Exec {
                body: self.expr_field(v, "body", line)?,
                globals: self.opt_expr(v, "globals", line)?,
                locals: self.opt_expr(v, "locals", line)?,
            },
            "Global" | "Nonlocal" => {
                let mut names = Vec::new();
                for n in self.list(v, "names")? {
                    names.push(self.string(&n));
                }
                if cls == "Global" { StmtKind::Global(names) } else { StmtKind::Nonlocal(names) }
            }
            "Expr" => StmtKind::Expr(self.expr_field(v, "value", line)?),
            "Pass" => StmtKind::Pass,
            "Break" => StmtKind::Break,
            "Continue" => StmtKind::Continue,
            other => return Err(format!("unsupported Python statement node {other}")),
        };
        Ok(Stmt { loc: loc(line), kind })
    }

    fn handlers(&mut self, v: &Value, line: u32) -> R<Vec<Handler>> {
        let mut rv = Vec::new();
        for h in self.list(v, "handlers")? {
            let hl = self.line(&h, line);
            let name = match self.f(&h, "name") {
                None => None,
                Some(n) if n.as_str().is_some() => Some(Expr::new(
                    loc(hl),
                    ExprKind::Name { id: self.string(&n), ctx: Ctx::Store },
                )),
                Some(n) => Some(self.expr(&n, hl)?),
            };
            rv.push(Handler {
                loc: loc(hl),
                typ: self.opt_expr(&h, "type", hl)?,
                name,
                body: self.stmts(&h, "body", hl)?,
            });
        }
        Ok(rv)
    }

    fn aliases(&mut self, v: &Value) -> R<Vec<Alias>> {
        let mut rv = Vec::new();
        for a in self.list(v, "names")? {
            rv.push(Alias {
                name: self.str_field(&a, "name").unwrap_or_default(),
                asname: self.str_field(&a, "asname"),
            });
        }
        Ok(rv)
    }

    fn keywords(&mut self, v: &Value, line: u32) -> R<Vec<Keyword>> {
        let mut rv = Vec::new();
        for k in self.list(v, "keywords")? {
            rv.push(Keyword {
                arg: self.str_field(&k, "arg"),
                value: self.expr_field(&k, "value", line)?,
            });
        }
        Ok(rv)
    }

    /// Python 2 / 3.4 `starargs` and `kwargs` call fields.
    fn star_args(&mut self, v: &Value, line: u32, args: &mut Vec<Expr>, kw: &mut Vec<Keyword>) -> R<()> {
        if let Some(s) = self.opt_expr(v, "starargs", line)? {
            args.push(Expr::new(loc(line), ExprKind::Starred { value: Box::new(s), ctx: Ctx::Load }));
        }
        if let Some(k) = self.opt_expr(v, "kwargs", line)? {
            kw.push(Keyword { arg: None, value: k });
        }
        Ok(())
    }

    fn arg(&mut self, a: &Value, line: u32, index: usize) -> R<Arg> {
        // Python 3 `arg` nodes.
        if self.cls(a) == "arg" {
            return Ok(Arg {
                name: self.str_field(a, "arg").unwrap_or_default(),
                annotation: self.opt_box(a, "annotation", line)?,
                unpack: None,
            });
        }
        // Python 2: a Name, or a Tuple of a tuple parameter.
        let e = self.expr(a, line)?;
        Ok(match e.kind {
            ExprKind::Name { id, .. } => Arg { name: id, annotation: None, unpack: None },
            _ => Arg {
                name: format!(".{index}"),
                annotation: None,
                unpack: Some(Box::new(e.with_ctx(Ctx::Store))),
            },
        })
    }

    fn name_arg(&mut self, v: &Value, name: &str, line: u32) -> R<Option<Arg>> {
        match self.f(v, name) {
            None => Ok(None),
            Some(a) if a.as_str().is_some() || ops::bytes_of(&a).is_some() => Ok(Some(Arg {
                name: self.string(&a),
                annotation: None,
                unpack: None,
            })),
            Some(a) => Ok(Some(self.arg(&a, line, 0)?)),
        }
    }

    fn arguments(&mut self, owner: &Value, line: u32) -> R<Arguments> {
        let v = self.req(owner, "args")?;
        let mut a = Arguments::default();
        for (i, p) in self.list(&v, "posonlyargs")?.iter().enumerate() {
            a.posonly.push(self.arg(p, line, i)?);
        }
        let base = a.posonly.len();
        for (i, p) in self.list(&v, "args")?.iter().enumerate() {
            a.args.push(self.arg(p, line, base + i)?);
        }
        a.vararg = self.name_arg(&v, "vararg", line)?;
        for p in self.list(&v, "kwonlyargs")? {
            a.kwonly.push(self.arg(&p, line, 0)?);
        }
        for d in self.list(&v, "kw_defaults")? {
            a.kw_defaults.push(if d.is_none() { None } else { Some(self.expr(&d, line)?) });
        }
        a.kwarg = self.name_arg(&v, "kwarg", line)?;
        a.defaults = self.exprs(&v, "defaults", line)?;
        Ok(a)
    }

    fn comprehensions(&mut self, v: &Value, line: u32) -> R<Vec<Comprehension>> {
        let mut rv = Vec::new();
        for c in self.list(v, "generators")? {
            rv.push(Comprehension {
                target: self.expr_field(&c, "target", line)?,
                iter: self.expr_field(&c, "iter", line)?,
                ifs: self.exprs(&c, "ifs", line)?,
            });
        }
        Ok(rv)
    }

    fn ctx(&self, v: &Value) -> Ctx {
        match self.f(v, "ctx").map(|c| self.cls(&c)).as_deref() {
            Some("Store") | Some("AugStore") | Some("Param") => Ctx::Store,
            Some("Del") => Ctx::Del,
            _ => Ctx::Load,
        }
    }

    fn binop(&self, v: &Value) -> R<BinOp> {
        let op = self.f(v, "op").map(|o| self.cls(&o)).unwrap_or_default();
        Ok(match op.as_str() {
            "Add" => BinOp::Add,
            "Sub" => BinOp::Sub,
            "Mult" => BinOp::Mult,
            "MatMult" => BinOp::MatMult,
            "Div" => BinOp::Div,
            "Mod" => BinOp::Mod,
            "Pow" => BinOp::Pow,
            "LShift" => BinOp::LShift,
            "RShift" => BinOp::RShift,
            "BitOr" => BinOp::BitOr,
            "BitXor" => BinOp::BitXor,
            "BitAnd" => BinOp::BitAnd,
            "FloorDiv" => BinOp::FloorDiv,
            o => return Err(format!("unsupported operator {o}")),
        })
    }

    fn constant(&mut self, c: &Value) -> R<Constant> {
        Ok(match c {
            Value::None => Constant::None,
            Value::Bool(b) => Constant::Bool(*b),
            Value::Int(i) => Constant::Int((*i).into()),
            Value::Float(f) => Constant::Float(*f),
            Value::Obj(o) => match &o.payload {
                Payload::Int(i) => Constant::Int(i.clone()),
                Payload::Float(f) => Constant::Float(*f),
                Payload::Complex(r, i) => Constant::Complex(*r, *i),
                Payload::Str(s) => Constant::Str(s.as_str().to_owned()),
                // Python 2 byte strings are the dialect's `str`.
                Payload::Bytes(b) if self.py2 => Constant::Str(String::from_utf8_lossy(b).into_owned()),
                Payload::Bytes(b) => Constant::Bytes(b.to_vec()),
                _ if ops::type_name(self.vm, c) == "ellipsis" => Constant::Ellipsis,
                _ => return Err(format!("unsupported constant {}", ops::type_name(self.vm, c))),
            },
        })
    }

    fn fparts(&mut self, v: &Value, line: u32) -> R<Vec<FPart>> {
        let mut rv = Vec::new();
        for p in self.list(v, "values")? {
            match self.cls(&p).as_str() {
                "FormattedValue" => rv.push(self.fvalue(&p, line)?),
                _ => {
                    let value = self.f(&p, "value").or_else(|| self.f(&p, "s")).unwrap_or(Value::None);
                    rv.push(FPart::Lit(self.string(&value)));
                }
            }
        }
        Ok(rv)
    }

    fn fvalue(&mut self, p: &Value, line: u32) -> R<FPart> {
        let conversion = match self.f(p, "conversion") {
            Some(Value::Int(c)) if c >= 0 => char::from_u32(c as u32),
            _ => None,
        };
        let spec = match self.f(p, "format_spec") {
            Some(s) => Some(self.fparts(&s, line)?),
            None => None,
        };
        Ok(FPart::Field {
            value: self.boxed(p, "value", line)?,
            conversion,
            spec,
            debug_text: None,
        })
    }

    fn slice(&mut self, v: &Value, line: u32) -> R<Expr> {
        match self.cls(v).as_str() {
            "Index" => self.expr_field(v, "value", line),
            "Slice" => Ok(Expr::new(
                loc(line),
                ExprKind::Slice {
                    lower: self.opt_box(v, "lower", line)?,
                    upper: self.opt_box(v, "upper", line)?,
                    step: self.opt_box(v, "step", line)?,
                },
            )),
            "ExtSlice" => {
                let mut elts = Vec::new();
                for d in self.list(v, "dims")? {
                    elts.push(self.slice(&d, line)?);
                }
                Ok(Expr::new(loc(line), ExprKind::Tuple { elts, ctx: Ctx::Load }))
            }
            "Ellipsis" => Ok(Expr::new(loc(line), ExprKind::Constant(Constant::Ellipsis))),
            _ => self.expr(v, line),
        }
    }

    fn expr(&mut self, v: &Value, parent: u32) -> R<Expr> {
        let line = self.line(v, parent);
        let cls = self.cls(v);
        let kind = match cls.as_str() {
            "BoolOp" => {
                let op = match self.f(v, "op").map(|o| self.cls(&o)).as_deref() {
                    Some("And") => BoolOp::And,
                    _ => BoolOp::Or,
                };
                ExprKind::BoolOp { op, values: self.exprs(v, "values", line)? }
            }
            "NamedExpr" => ExprKind::NamedExpr {
                target: self.boxed(v, "target", line)?,
                value: self.boxed(v, "value", line)?,
            },
            "BinOp" => ExprKind::BinOp {
                left: self.boxed(v, "left", line)?,
                op: self.binop(v)?,
                right: self.boxed(v, "right", line)?,
            },
            "UnaryOp" => {
                let op = match self.f(v, "op").map(|o| self.cls(&o)).as_deref() {
                    Some("Invert") => UnaryOp::Invert,
                    Some("Not") => UnaryOp::Not,
                    Some("UAdd") => UnaryOp::UAdd,
                    _ => UnaryOp::USub,
                };
                ExprKind::UnaryOp { op, operand: self.boxed(v, "operand", line)? }
            }
            "Lambda" => ExprKind::Lambda {
                args: Box::new(self.arguments(v, line)?),
                body: self.boxed(v, "body", line)?,
            },
            "IfExp" => ExprKind::IfExp {
                test: self.boxed(v, "test", line)?,
                body: self.boxed(v, "body", line)?,
                orelse: self.boxed(v, "orelse", line)?,
            },
            "Dict" => {
                let mut keys = Vec::new();
                for k in self.list(v, "keys")? {
                    keys.push(if k.is_none() { None } else { Some(self.expr(&k, line)?) });
                }
                ExprKind::Dict { keys, values: self.exprs(v, "values", line)? }
            }
            "Set" => ExprKind::Set(self.exprs(v, "elts", line)?),
            "ListComp" | "SetComp" | "GeneratorExp" => ExprKind::Comp {
                kind: match cls.as_str() {
                    "ListComp" => CompKind::List,
                    "SetComp" => CompKind::Set,
                    _ => CompKind::Gen,
                },
                elt: self.boxed(v, "elt", line)?,
                generators: self.comprehensions(v, line)?,
            },
            "DictComp" => ExprKind::DictComp {
                key: self.boxed(v, "key", line)?,
                value: self.boxed(v, "value", line)?,
                generators: self.comprehensions(v, line)?,
            },
            "Await" => ExprKind::Await(self.boxed(v, "value", line)?),
            "Yield" => ExprKind::Yield(self.opt_box(v, "value", line)?),
            "YieldFrom" => ExprKind::YieldFrom(self.boxed(v, "value", line)?),
            "Compare" => {
                let mut ops_ = Vec::new();
                for o in self.list(v, "ops")? {
                    ops_.push(match self.cls(&o).as_str() {
                        "Eq" => CmpOp::Eq,
                        "NotEq" => CmpOp::NotEq,
                        "Lt" => CmpOp::Lt,
                        "LtE" => CmpOp::LtE,
                        "Gt" => CmpOp::Gt,
                        "GtE" => CmpOp::GtE,
                        "Is" => CmpOp::Is,
                        "IsNot" => CmpOp::IsNot,
                        "In" => CmpOp::In,
                        "NotIn" => CmpOp::NotIn,
                        o => return Err(format!("unsupported comparison {o}")),
                    });
                }
                ExprKind::Compare {
                    left: self.boxed(v, "left", line)?,
                    ops: ops_,
                    comparators: self.exprs(v, "comparators", line)?,
                }
            }
            "Call" => {
                let func = self.boxed(v, "func", line)?;
                let mut args = self.exprs(v, "args", line)?;
                let mut keywords = self.keywords(v, line)?;
                self.star_args(v, line, &mut args, &mut keywords)?;
                ExprKind::Call { func, args, keywords }
            }
            "Repr" => ExprKind::Repr(self.boxed(v, "value", line)?),
            "Num" => ExprKind::Constant(self.constant(&self.req(v, "n")?)?),
            "Str" | "Bytes" => {
                let s = self.f(v, "s").unwrap_or(Value::None);
                match (cls.as_str(), self.constant(&s)?) {
                    ("Bytes", Constant::Str(t)) => ExprKind::Constant(Constant::Bytes(t.into_bytes())),
                    (_, c) => ExprKind::Constant(c),
                }
            }
            "NameConstant" | "Constant" => {
                let c = match v {
                    Value::Obj(o) => ops::get_raw_attr(o, "value").unwrap_or(Value::None),
                    _ => Value::None,
                };
                ExprKind::Constant(self.constant(&c)?)
            }
            "Ellipsis" => ExprKind::Constant(Constant::Ellipsis),
            "JoinedStr" => ExprKind::FString(self.fparts(v, line)?),
            "FormattedValue" => ExprKind::FString(vec![self.fvalue(v, line)?]),
            "Attribute" => ExprKind::Attribute {
                value: self.boxed(v, "value", line)?,
                attr: self.str_field(v, "attr").unwrap_or_default(),
                ctx: self.ctx(v),
            },
            "Subscript" => {
                let s = self.req(v, "slice")?;
                ExprKind::Subscript {
                    value: self.boxed(v, "value", line)?,
                    slice: Box::new(self.slice(&s, line)?),
                    ctx: self.ctx(v),
                }
            }
            "Starred" => ExprKind::Starred { value: self.boxed(v, "value", line)?, ctx: self.ctx(v) },
            "Name" => {
                let id = self.str_field(v, "id").unwrap_or_default();
                let ctx = self.ctx(v);
                if self.py2 && id == "None" && ctx == Ctx::Load {
                    ExprKind::Constant(Constant::None)
                } else {
                    ExprKind::Name { id, ctx }
                }
            }
            "List" => ExprKind::List { elts: self.exprs(v, "elts", line)?, ctx: self.ctx(v) },
            "Tuple" => ExprKind::Tuple { elts: self.exprs(v, "elts", line)?, ctx: self.ctx(v) },
            other => return Err(format!("unsupported Python expression node {other}")),
        };
        Ok(Expr::new(loc(line), kind))
    }
}
