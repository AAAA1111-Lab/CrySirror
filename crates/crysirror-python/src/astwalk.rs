// SPDX-License-Identifier: MPL-2.0
//! Pre-order traversal of node locations (`ast.walk` with a `lineno`
//! visitor). Statements, expressions and exception handlers carry a
//! location, as they do in CPython's `ast`; each node is visited before its
//! fields, and fields in their `_fields` order.

use crate::ast::*;

pub fn stmts_locs_mut(body: &mut [Stmt], f: &mut dyn FnMut(&mut Loc)) {
    for s in body {
        stmt_locs_mut(s, f);
    }
}

fn opt(e: &mut Option<Expr>, f: &mut dyn FnMut(&mut Loc)) {
    if let Some(e) = e {
        expr_locs_mut(e, f);
    }
}

fn opt_box(e: &mut Option<Box<Expr>>, f: &mut dyn FnMut(&mut Loc)) {
    if let Some(e) = e {
        expr_locs_mut(e, f);
    }
}

fn exprs(v: &mut [Expr], f: &mut dyn FnMut(&mut Loc)) {
    for e in v {
        expr_locs_mut(e, f);
    }
}

fn keywords(v: &mut [Keyword], f: &mut dyn FnMut(&mut Loc)) {
    for k in v {
        expr_locs_mut(&mut k.value, f);
    }
}

fn arguments(a: &mut Arguments, f: &mut dyn FnMut(&mut Loc)) {
    for arg in a.posonly.iter_mut().chain(a.args.iter_mut()).chain(a.vararg.iter_mut()) {
        opt_box(&mut arg.annotation, f);
        opt_box(&mut arg.unpack, f);
    }
    for arg in a.kwonly.iter_mut() {
        opt_box(&mut arg.annotation, f);
    }
    for d in a.kw_defaults.iter_mut() {
        opt(d, f);
    }
    if let Some(arg) = &mut a.kwarg {
        opt_box(&mut arg.annotation, f);
    }
    exprs(&mut a.defaults, f);
}

fn comprehensions(v: &mut [Comprehension], f: &mut dyn FnMut(&mut Loc)) {
    for c in v {
        expr_locs_mut(&mut c.target, f);
        expr_locs_mut(&mut c.iter, f);
        exprs(&mut c.ifs, f);
    }
}

fn fparts(v: &mut [FPart], f: &mut dyn FnMut(&mut Loc)) {
    for p in v {
        if let FPart::Field { value, spec, .. } = p {
            expr_locs_mut(value, f);
            if let Some(s) = spec {
                fparts(s, f);
            }
        }
    }
}

fn pattern(p: &mut Pattern, f: &mut dyn FnMut(&mut Loc)) {
    match p {
        Pattern::Value(e) => expr_locs_mut(e, f),
        Pattern::Singleton(_) | Pattern::Star(_) => {}
        Pattern::Sequence(v) | Pattern::Or(v) => v.iter_mut().for_each(|p| pattern(p, f)),
        Pattern::Mapping { keys, patterns, .. } => {
            exprs(keys, f);
            patterns.iter_mut().for_each(|p| pattern(p, f));
        }
        Pattern::Class { cls, patterns, kwd_patterns, .. } => {
            expr_locs_mut(cls, f);
            patterns.iter_mut().for_each(|p| pattern(p, f));
            kwd_patterns.iter_mut().for_each(|p| pattern(p, f));
        }
        Pattern::As { pattern: p, .. } => {
            if let Some(p) = p {
                pattern(p, f);
            }
        }
    }
}

pub fn stmt_locs_mut(s: &mut Stmt, f: &mut dyn FnMut(&mut Loc)) {
    f(&mut s.loc);
    match &mut s.kind {
        StmtKind::FunctionDef { args, body, decorators, returns, .. } => {
            arguments(args, f);
            stmts_locs_mut(body, f);
            exprs(decorators, f);
            opt_box(returns, f);
        }
        StmtKind::ClassDef { bases, keywords: kw, body, decorators, .. } => {
            exprs(bases, f);
            keywords(kw, f);
            stmts_locs_mut(body, f);
            exprs(decorators, f);
        }
        StmtKind::Return(v) => opt(v, f),
        StmtKind::Delete(v) => exprs(v, f),
        StmtKind::Assign { targets, value } => {
            exprs(targets, f);
            expr_locs_mut(value, f);
        }
        StmtKind::AugAssign { target, value, .. } => {
            expr_locs_mut(target, f);
            expr_locs_mut(value, f);
        }
        StmtKind::AnnAssign { target, annotation, value, .. } => {
            expr_locs_mut(target, f);
            expr_locs_mut(annotation, f);
            opt(value, f);
        }
        StmtKind::For { target, iter, body, orelse, .. } => {
            expr_locs_mut(target, f);
            expr_locs_mut(iter, f);
            stmts_locs_mut(body, f);
            stmts_locs_mut(orelse, f);
        }
        StmtKind::While { test, body, orelse } | StmtKind::If { test, body, orelse } => {
            expr_locs_mut(test, f);
            stmts_locs_mut(body, f);
            stmts_locs_mut(orelse, f);
        }
        StmtKind::With { items, body, .. } => {
            for i in items {
                expr_locs_mut(&mut i.context, f);
                opt(&mut i.vars, f);
            }
            stmts_locs_mut(body, f);
        }
        StmtKind::Match { subject, cases } => {
            expr_locs_mut(subject, f);
            for c in cases {
                pattern(&mut c.pattern, f);
                opt(&mut c.guard, f);
                stmts_locs_mut(&mut c.body, f);
            }
        }
        StmtKind::Raise { exc, cause, py2_value, py2_tb } => {
            opt(exc, f);
            opt(py2_value, f);
            opt(py2_tb, f);
            opt(cause, f);
        }
        StmtKind::Try { body, handlers, orelse, finalbody } => {
            stmts_locs_mut(body, f);
            for h in handlers {
                f(&mut h.loc);
                opt(&mut h.typ, f);
                opt(&mut h.name, f);
                stmts_locs_mut(&mut h.body, f);
            }
            stmts_locs_mut(orelse, f);
            stmts_locs_mut(finalbody, f);
        }
        StmtKind::Assert { test, msg } => {
            expr_locs_mut(test, f);
            opt(msg, f);
        }
        StmtKind::Expr(e) => expr_locs_mut(e, f),
        StmtKind::Print { dest, values, .. } => {
            opt(dest, f);
            exprs(values, f);
        }
        StmtKind::Exec { body, globals, locals } => {
            expr_locs_mut(body, f);
            opt(globals, f);
            opt(locals, f);
        }
        StmtKind::Import(_)
        | StmtKind::ImportFrom { .. }
        | StmtKind::Global(_)
        | StmtKind::Nonlocal(_)
        | StmtKind::Pass
        | StmtKind::Break
        | StmtKind::Continue => {}
    }
}

pub fn expr_locs_mut(e: &mut Expr, f: &mut dyn FnMut(&mut Loc)) {
    f(&mut e.loc);
    match &mut e.kind {
        ExprKind::BoolOp { values, .. } => exprs(values, f),
        ExprKind::NamedExpr { target, value } => {
            expr_locs_mut(target, f);
            expr_locs_mut(value, f);
        }
        ExprKind::BinOp { left, right, .. } => {
            expr_locs_mut(left, f);
            expr_locs_mut(right, f);
        }
        ExprKind::UnaryOp { operand, .. } => expr_locs_mut(operand, f),
        ExprKind::Lambda { args, body } => {
            arguments(args, f);
            expr_locs_mut(body, f);
        }
        ExprKind::IfExp { test, body, orelse } => {
            expr_locs_mut(test, f);
            expr_locs_mut(body, f);
            expr_locs_mut(orelse, f);
        }
        ExprKind::Dict { keys, values } => {
            for k in keys.iter_mut() {
                opt(k, f);
            }
            exprs(values, f);
        }
        ExprKind::Set(v) => exprs(v, f),
        ExprKind::Comp { elt, generators, .. } => {
            expr_locs_mut(elt, f);
            comprehensions(generators, f);
        }
        ExprKind::DictComp { key, value, generators } => {
            expr_locs_mut(key, f);
            expr_locs_mut(value, f);
            comprehensions(generators, f);
        }
        ExprKind::Await(v) | ExprKind::YieldFrom(v) | ExprKind::Repr(v) => expr_locs_mut(v, f),
        ExprKind::Yield(v) => opt_box(v, f),
        ExprKind::Compare { left, comparators, .. } => {
            expr_locs_mut(left, f);
            exprs(comparators, f);
        }
        ExprKind::Call { func, args, keywords: kw } => {
            expr_locs_mut(func, f);
            exprs(args, f);
            keywords(kw, f);
        }
        ExprKind::FString(parts) => fparts(parts, f),
        ExprKind::Constant(_) | ExprKind::Name { .. } => {}
        ExprKind::Attribute { value, .. } | ExprKind::Starred { value, .. } => expr_locs_mut(value, f),
        ExprKind::Subscript { value, slice, .. } => {
            expr_locs_mut(value, f);
            expr_locs_mut(slice, f);
        }
        ExprKind::List { elts, .. } | ExprKind::Tuple { elts, .. } => exprs(elts, f),
        ExprKind::Slice { lower, upper, step } => {
            opt_box(lower, f);
            opt_box(upper, f);
            opt_box(step, f);
        }
    }
}

/// `ast.increment_lineno`.
pub fn increment_lines(body: &mut [Stmt], amount: u32) {
    stmts_locs_mut(body, &mut |l| l.line += amount);
}
