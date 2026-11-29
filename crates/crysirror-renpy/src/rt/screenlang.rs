// SPDX-License-Identifier: MPL-2.0
//! `renpy.screenlang` (Ren'Py 6.11 through 8.x, MIT): `ScreenLangScreen`
//! over a parsed or unpickled [`crate::sl1::Screen`].
//!
//! The screen's Python module is compiled on first use, as upstream
//! compiles its `PyCode` when bytecode is updated: plain `compile()` of the
//! tree, without the list/dict wrapping `py_compile` applies to source, and
//! with true division only where `renpy/python.py` imports it (7.4+).
use super::{params, py};
use crate::sl1::Screen;
use crysirror_python::{
    ObjRef, PyResult, Value, Vm, builtins::Kw, code::Code, compile, ops, Dialect,
};
use std::{cell::RefCell, rc::Rc};

const MODULE: &str = "renpy.screenlang";

struct ScreenRef {
    screen: Rc<Screen>,
    code: RefCell<Option<Rc<Code>>>,
}

fn release(vm: &Vm) -> (u32, u32) {
    super::state::try_rt(vm).map_or((8, 0), |r| (r.profile.version[0], r.profile.version[1]))
}

fn class(vm: &mut Vm) -> PyResult<ObjRef> {
    let c = py::import_attr(vm, MODULE, "ScreenLangScreen")?;
    c.obj()
        .cloned()
        .ok_or_else(|| vm.type_error("ScreenLangScreen"))
}

fn this(vm: &mut Vm, v: &Value) -> PyResult<(Rc<Screen>, Option<Rc<Code>>)> {
    py::native::<ScreenRef, _>(v, |s| (s.screen.clone(), s.code.borrow().clone()))
        .ok_or_else(|| vm.type_error("ScreenLangScreen expected"))
}

/// A `ScreenLangScreen` instance for `screen`.
pub fn screen_value(vm: &mut Vm, screen: Rc<Screen>) -> PyResult<Value> {
    let c = class(vm)?;
    let rv = vm.types.new_native(
        &c,
        Box::new(ScreenRef {
            screen: screen.clone(),
            code: RefCell::new(None),
        }),
    );
    let name = py::s(vm, &screen.name);
    py::set(vm, &rv, "name", name)?;
    for (n, v) in [
        ("modal", &screen.modal),
        ("zorder", &screen.zorder),
        ("variant", &screen.variant),
        ("predict", &screen.predict),
    ] {
        let v = py::s(vm, v);
        py::set(vm, &rv, n, v)?;
    }
    let tag = screen
        .tag
        .as_ref()
        .map(|t| py::s(vm, t))
        .unwrap_or(Value::None);
    py::set(vm, &rv, "tag", tag)?;
    let params = match &screen.parameters {
        Some(p) => super::atlrt::signature_value(vm, p.clone())?,
        None => Value::None,
    };
    py::set(vm, &rv, "parameters", params)?;
    let f = vm.types.new_str(&screen.location.0);
    let loc = vm.types.new_tuple(vec![f, Value::Int(screen.location.1 as i64)]);
    py::set(vm, &rv, "location", loc)?;
    Ok(rv)
}

fn code(vm: &mut Vm, v: &Value) -> PyResult<Rc<Code>> {
    let (screen, code) = this(vm, v)?;
    if let Some(c) = code {
        return Ok(c);
    }
    let rel = release(vm);
    let dialect = if screen.py3 { Dialect::Py3 } else { Dialect::Py2 };
    let opts = compile::CompileOptions {
        dialect,
        classic_division: dialect == Dialect::Py2 && rel < (7, 4),
        filename: screen.location.0.clone(),
        line_offset: 0,
    };
    let c = compile::compile_module(&vm.types, &screen.body, opts).map_err(|e| {
        vm.syntax_error(crysirror_python::Error::Runtime(format!(
            "{} ({}, line {})",
            e.msg, screen.location.0, e.line
        )))
    })?;
    py::native::<ScreenRef, _>(v, |s| *s.code.borrow_mut() = Some(c.clone()));
    Ok(c)
}

/// `scope.get(k)` (None when absent or when `scope` is not a dict).
fn dget(vm: &mut Vm, d: &Value, k: &str) -> PyResult<Value> {
    let k = py::s(vm, k);
    match d.obj() {
        Some(o) if matches!(o.payload, crysirror_python::Payload::Dict(_)) => {
            Ok(ops::dict_get(vm, o, &k)?.unwrap_or(Value::None))
        }
        _ => Ok(Value::None),
    }
}

/// `ScreenLangScreen.__call__(*args, **kwargs)`.
fn s_call(vm: &mut Vm, args: &[Value], kw: Kw) -> PyResult<Value> {
    let this_v = &args[0];
    let (screen, _) = this(vm, this_v)?;
    let scope = match py::kw(kw, "_scope") {
        Some(s) => s.clone(),
        // 6.11–6.14 take `_scope=None`; later releases index kwargs.
        None if release(vm) < (6, 15) => Value::None,
        None => return Err(vm.exc_msg("KeyError", "_scope")),
    };
    if let Some(sig) = &screen.parameters {
        let a = dget(vm, &scope, "_args")?;
        let k = dget(vm, &scope, "_kwargs")?;
        let (a, k) = params::split(vm, &a, &k)?;
        let values = params::apply_arguments(vm, Some(sig), &screen.location, &a, &k, false)?;
        vm.call_method(&scope, "update", vec![values])?;
    }
    let c = code(vm, this_v)?;
    super::python::exec_bytecode(vm, c, false, &Value::None, &scope, "store")?;
    Ok(Value::None)
}

/// `ScreenLangScreen.define([location])`: the keywords of each release's
/// `define_screen` call.
fn s_define(vm: &mut Vm, args: &[Value], kw: Kw) -> PyResult<Value> {
    let this_v = &args[0];
    let (s, _) = this(vm, this_v)?;
    let rel = release(vm);
    let mut k: Vec<(Rc<str>, Value)> = vec![
        ("modal".into(), py::s(vm, &s.modal)),
        ("zorder".into(), py::s(vm, &s.zorder)),
        (
            "tag".into(),
            s.tag.as_ref().map(|t| py::s(vm, t)).unwrap_or(Value::None),
        ),
    ];
    if rel >= (6, 12) {
        let py_eval = py::import_attr(vm, "renpy.python", "py_eval")?;
        let variant = vm.call(&py_eval, vec![py::s(vm, &s.variant)], Vec::new())?;
        let predict = vm.call(&py_eval, vec![py::s(vm, &s.predict)], Vec::new())?;
        k.push(("variant".into(), variant));
        k.push(("predict".into(), predict));
    }
    if rel >= (6, 15) {
        let p = py::get_or_none(vm, this_v, "parameters")?;
        k.push(("parameters".into(), p));
    }
    if rel >= (6, 18) {
        let loc = py::get_or_none(vm, this_v, "location")?;
        k.push(("location".into(), loc));
    }
    let f = py::import_attr(vm, "renpy.display.screen", "define_screen")?;
    let name = py::s(vm, &s.name);
    vm.call(&f, vec![name, this_v.clone()], k)?;
    Ok(Value::None)
}

fn s_repr(vm: &mut Vm, args: &[Value], _: Kw) -> PyResult<Value> {
    let (s, _) = this(vm, &args[0])?;
    Ok(py::s(vm, &format!("<ScreenLangScreen {}>", s.name)))
}

fn no_new(vm: &mut Vm, _: &[Value], _: Kw) -> PyResult<Value> {
    Err(vm.exc_msg(
        "Exception",
        "Creating a new ScreenLangScreen is no longer supported.",
    ))
}

fn init_module(vm: &mut Vm) -> PyResult<ObjRef> {
    let m = crysirror_python::modules::module_with(vm, MODULE, &[]);
    let c = vm.types.new_builtin_type(
        "ScreenLangScreen",
        &vm.types.object.clone(),
        crysirror_python::object::BaseKind::Native,
        true,
    );
    let n = vm.types.new_builtin("__new__", no_new);
    let n = py::staticmethod(vm, n);
    vm.types.set_attr(&c, "__new__", n);
    for (n, f) in [
        ("__call__", s_call as crysirror_python::object::NativeFn),
        ("define", s_define),
        ("__repr__", s_repr),
    ] {
        vm.types.add_method(&c, n, f);
    }
    let mn = vm.types.new_str(MODULE);
    vm.types.set_attr(&c, "__module__", mn);
    for (n, v) in [("variant", "None"), ("predict", "False")] {
        let v = vm.types.new_str(v);
        vm.types.set_attr(&c, n, v);
    }
    vm.types.set_attr(&c, "parameters", Value::None);
    vm.types.set_attr(&c, "location", Value::None);
    vm.types.set_attr(&c, "__version__", Value::Int(1));
    crysirror_python::modules::set(vm, &m, "ScreenLangScreen", Value::Obj(c));
    Ok(m)
}

pub fn install(vm: &mut Vm) {
    vm.register_native_module(MODULE, init_module);
}
