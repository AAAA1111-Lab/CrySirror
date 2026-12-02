// SPDX-License-Identifier: MPL-2.0
//! The interpreter. Every front end (Lua 5.3 chunks, Lua 5.1 chunks,
//! LuaJIT bytecode and source) produces Lua 5.3 instruction words, which
//! this loop executes. Lua-to-Lua calls use an explicit frame stack;
//! built-in, host and metamethod calls run to completion and may re-enter
//! `call` (a "C boundary").
//!
//! Metatables follow the reference manual of the VM's `Dialect`: index and
//! newindex chains, arithmetic, concatenation, comparison, length (tables
//! only from 5.2), `__call` and `__tostring`. Coroutines own separate
//! stacks; a coroutine runs nested inside `resume` and may yield from its
//! own Lua frames, not across a C boundary (as in Lua 5.1).
use crate::chunk::{Constant, Op, Proto};
use crate::stdlib::{self, Builtin};
use crate::value::{Arena, Cell, Dialect, FuncRef, Function, MAIN_THREAD, Table, TableRef, Value};
use anyhow::{Context, Result, bail, ensure};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Host bindings: functions created with `Lua::host_function` and userdata
/// values without a metatable are dispatched here.
pub trait Host {
    fn call(&mut self, lua: &mut Lua, id: u32, args: Vec<Value>) -> Result<Vec<Value>>;
    fn index(&mut self, lua: &mut Lua, object: u32, key: &Value) -> Result<Value> {
        let _ = (lua, key);
        bail!("userdata {object} is not indexable")
    }
    fn new_index(&mut self, lua: &mut Lua, object: u32, key: &Value, value: Value) -> Result<()> {
        let _ = (lua, key, value);
        bail!("userdata {object} is not assignable")
    }
    /// Sink for `print`.
    fn print(&mut self, text: &[u8]) {
        let _ = text;
    }
    /// `require` of a module not in `package.loaded`/`package.preload`:
    /// return the chunk to run (`Lua::compile`/`chunk::load`), if any.
    fn require(&mut self, lua: &mut Lua, name: &str) -> Result<Option<Value>> {
        let _ = (lua, name);
        Ok(None)
    }
}

/// A Lua error value raised by `error` or a runtime error.
#[derive(Clone, Debug)]
pub struct LuaError(pub Value);

impl std::fmt::Display for LuaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Value::Str(s) => write!(f, "{}", String::from_utf8_lossy(s)),
            Value::Nil => write!(f, "nil"),
            other => write!(f, "(error object is a {} value)", other.type_name()),
        }
    }
}
impl std::error::Error for LuaError {}

/// The Lua value of an error.
pub fn error_value(error: &anyhow::Error) -> Value {
    match error.downcast_ref::<LuaError>() {
        Some(LuaError(v)) => v.clone(),
        None => Value::str(&format!("{error:#}")),
    }
}

#[derive(Clone)]
struct Frame {
    func: FuncRef,
    proto: Arc<Proto>,
    upvalues: Vec<u32>,
    base: usize,
    pc: usize,
    varargs: Vec<Value>,
    /// Absolute stack slot receiving results and the wanted count (-1 = all).
    dest: usize,
    wanted: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoStatus {
    Suspended,
    Running,
    Normal,
    Dead,
}

/// Where a suspended coroutine's `yield` returns its resume arguments.
#[derive(Clone, Copy, Debug)]
enum Pending {
    Start,
    Call(usize, i32),
    /// `return coroutine.yield(...)` from the body: resume values return.
    Return,
}

#[derive(Default)]
struct Stack {
    values: Vec<Value>,
    top: usize,
    frames: Vec<Frame>,
    open: BTreeMap<usize, u32>,
}

pub struct Thread {
    func: Value,
    state: Stack,
    pub status: CoStatus,
    pending: Pending,
}

const MAX_FRAMES: usize = 220;
const MAX_STACK: usize = 1 << 20;
const MAX_META_CHAIN: usize = 100;

pub struct Lua {
    pub tables: Arena<Table>,
    pub funcs: Arena<Function>,
    pub cells: Arena<Cell>,
    pub threads: Arena<Thread>,
    stack: Vec<Value>,
    top: usize,
    frames: Vec<Frame>,
    open: BTreeMap<usize, u32>,
    /// The running thread and the suspended resumers below it.
    current: u32,
    resumers: Vec<(u32, Stack)>,
    co_depth: usize,
    yielding: Option<Vec<Value>>,
    pending_call: Option<(usize, i32)>,
    pub globals: TableRef,
    pub string_lib: TableRef,
    string_meta: TableRef,
    /// Metatables of host userdata (tolua class tables).
    pub userdata_meta: HashMap<u32, TableRef>,
    /// `package.loaded` once `require` is opened.
    pub loaded: TableRef,
    /// Values the host keeps alive across collections.
    pub registry: Vec<Value>,
    /// Instruction budget per outermost `call`.
    pub budget: u64,
    pub dialect: Dialect,
    steps: u64,
    allocations: usize,
    pub random: u64,
    depth: usize,
    /// Native frames between Lua frames: (Lua frame count when called, args).
    natives: Vec<(usize, Vec<Value>)>,
}

impl Default for Lua {
    fn default() -> Self {
        Self::new()
    }
}

/// Metamethod events of binary operators by opcode.
fn arith_event(code: u8) -> &'static str {
    match code {
        13 => "__add",
        14 => "__sub",
        15 => "__mul",
        16 => "__mod",
        17 => "__pow",
        18 => "__div",
        19 => "__idiv",
        20 => "__band",
        21 => "__bor",
        22 => "__bxor",
        23 => "__shl",
        _ => "__shr",
    }
}

impl Lua {
    pub fn new() -> Self {
        Self::with_dialect(Dialect::Lua53)
    }

    pub fn with_dialect(dialect: Dialect) -> Self {
        let mut tables = Arena::default();
        let globals = TableRef(tables.insert(Table::default()));
        let string_lib = TableRef(tables.insert(Table::default()));
        let string_meta = TableRef(tables.insert(Table::default()));
        let loaded = TableRef(tables.insert(Table::default()));
        let mut lua = Lua {
            tables,
            funcs: Arena::default(),
            cells: Arena::default(),
            threads: Arena::default(),
            stack: Vec::new(),
            top: 0,
            frames: Vec::new(),
            open: BTreeMap::new(),
            current: MAIN_THREAD,
            resumers: Vec::new(),
            co_depth: usize::MAX,
            yielding: None,
            pending_call: None,
            globals,
            string_lib,
            string_meta,
            userdata_meta: HashMap::new(),
            loaded,
            registry: Vec::new(),
            budget: 200_000_000,
            dialect,
            steps: 0,
            allocations: 0,
            random: 0x2545_f491_4f6c_dd1d,
            depth: 0,
            natives: Vec::new(),
        };
        let _ = lua.table_mut(string_meta).map(|t| t.set(&Value::str("__index"), Value::Table(string_lib)));
        stdlib::open(&mut lua);
        lua
    }

    pub fn new_table(&mut self) -> TableRef {
        self.allocations += 1;
        TableRef(self.tables.insert(Table::default()))
    }
    pub fn table(&self, t: TableRef) -> Result<&Table> {
        self.tables.get(t.0).context("collected Lua table")
    }
    pub fn table_mut(&mut self, t: TableRef) -> Result<&mut Table> {
        self.tables.get_mut(t.0).context("collected Lua table")
    }
    /// The host id of a function made by `host_function`.
    pub fn host_id(&self, v: &Value) -> Option<u32> {
        match v {
            Value::Function(FuncRef(f)) => match self.funcs.get(*f) {
                Some(Function::Host(id)) => Some(*id),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn host_function(&mut self, id: u32) -> Value {
        self.allocations += 1;
        Value::Function(FuncRef(self.funcs.insert(Function::Host(id))))
    }
    pub fn builtin(&mut self, id: Builtin, state: Vec<Value>) -> Value {
        self.allocations += 1;
        Value::Function(FuncRef(self.funcs.insert(Function::Builtin { id, state })))
    }
    pub fn global(&self, name: &str) -> Value {
        self.tables.get(self.globals.0).map_or(Value::Nil, |t| t.get_str(name))
    }
    pub fn set_global(&mut self, name: &str, value: Value) -> Result<()> {
        let g = self.globals;
        self.table_mut(g)?.set(&Value::str(name), value)
    }
    /// `t[name] = value` on a table value.
    pub fn set_field(&mut self, table: TableRef, name: &str, value: Value) -> Result<()> {
        self.table_mut(table)?.set(&Value::str(name), value)
    }
    pub fn get_field(&self, table: TableRef, name: &str) -> Result<Value> {
        Ok(self.table(table)?.get_str(name))
    }

    /// Instantiate a chunk's main function with `_ENV` = globals.
    pub fn load(&mut self, proto: Arc<Proto>) -> Result<Value> {
        let env = Value::Table(self.globals);
        self.load_with_env(proto, env)
    }

    /// Instantiate a chunk whose first upvalue (`_ENV`) is `env`.
    pub fn load_with_env(&mut self, proto: Arc<Proto>, env: Value) -> Result<Value> {
        ensure!(proto.upvalues.len() <= 1, "Lua main chunk upvalues");
        let env = self.cells.insert(Cell::Closed(env));
        let upvalues = if proto.upvalues.is_empty() { vec![] } else { vec![env] };
        self.allocations += 1;
        Ok(Value::Function(FuncRef(self.funcs.insert(Function::Lua { proto, upvalues }))))
    }

    /// Compile source text in this VM's dialect and instantiate it.
    pub fn compile(&mut self, source: &[u8], chunkname: &str) -> Result<Value> {
        let proto = crate::compile::compile(source, chunkname, self.dialect)?;
        self.load(proto)
    }

    /// Load source or any supported binary chunk (Lua 5.1/5.3, LuaJIT).
    pub fn load_any(&mut self, bytes: &[u8], chunkname: &str) -> Result<Value> {
        let proto = crate::loader::load_any(bytes, chunkname, self.dialect)?;
        self.load(proto)
    }

    pub fn is_idle(&self) -> bool {
        self.frames.is_empty() && self.depth == 0
    }

    // ---- metatables -------------------------------------------------------

    pub fn metatable(&self, value: &Value) -> Option<TableRef> {
        match value {
            Value::Table(t) => self.tables.get(t.0).and_then(|t| t.meta),
            Value::Str(_) => Some(self.string_meta),
            Value::UserData(u) => self.userdata_meta.get(u).copied(),
            _ => None,
        }
    }
    pub fn set_userdata_meta(&mut self, object: u32, meta: Option<TableRef>) {
        match meta {
            Some(m) => {
                self.userdata_meta.insert(object, m);
            }
            None => {
                self.userdata_meta.remove(&object);
            }
        }
    }
    pub fn meta_field(&self, value: &Value, event: &str) -> Value {
        self.metatable(value).and_then(|m| self.tables.get(m.0)).map_or(Value::Nil, |m| m.get_str(event))
    }

    /// Call any callable value and run it to completion.
    pub fn call(&mut self, func: &Value, args: Vec<Value>, host: &mut dyn Host) -> Result<Vec<Value>> {
        let outermost = self.depth == 0 && self.current == MAIN_THREAD;
        if outermost {
            self.steps = 0;
        }
        ensure!(self.depth < 180, "Lua host re-entry depth (C stack overflow)");
        self.depth += 1;
        let result = self.call_inner(func, args, host);
        self.depth -= 1;
        if outermost {
            // A failed outermost call leaves no live frames behind.
            self.close(0);
            self.frames.clear();
            self.stack.clear();
            self.top = 0;
        }
        result
    }

    fn call_inner(&mut self, func: &Value, mut args: Vec<Value>, host: &mut dyn Host) -> Result<Vec<Value>> {
        let f = match func {
            Value::Function(f) => *f,
            other => {
                let handler = self.meta_field(other, "__call");
                ensure!(matches!(handler, Value::Function(_)), "attempt to call a {} value", other.type_name());
                args.insert(0, other.clone());
                return self.call_inner(&handler, args, host);
            }
        };
        let function = self.funcs.get(f.0).context("collected Lua function")?.clone();
        match function {
            Function::Lua { proto, upvalues } => {
                let base = self.top.max(self.frames.last().map_or(0, |fr| fr.base + usize::from(fr.proto.stack) + 1));
                let entry = self.frames.len();
                self.ensure_stack(base + 1 + args.len())?;
                self.top = base + 1 + args.len();
                for (n, arg) in args.into_iter().enumerate() {
                    self.stack[base + 1 + n] = arg;
                }
                self.enter(f, proto, upvalues, base + 1, base, -1)?;
                self.execute(entry, host)
            }
            Function::Builtin { id, state } => stdlib::call(self, host, f, id, &state, args),
            Function::Host(id) => host.call(self, id, args),
        }
    }

    fn ensure_stack(&mut self, len: usize) -> Result<()> {
        ensure!(len <= MAX_STACK, "Lua stack overflow");
        if self.stack.len() < len {
            self.stack.resize(len, Value::Nil);
        }
        Ok(())
    }

    /// Push a Lua frame whose arguments are at `base..self.top`.
    fn enter(&mut self, func: FuncRef, proto: Arc<Proto>, upvalues: Vec<u32>, base: usize, dest: usize, wanted: i32) -> Result<()> {
        ensure!(self.frames.len() < MAX_FRAMES, "stack overflow");
        let params = usize::from(proto.params);
        let size = usize::from(proto.stack).max(params) + 1;
        let supplied = self.top.saturating_sub(base);
        let mut varargs = Vec::new();
        if proto.vararg && supplied > params {
            varargs = self.stack[base + params..base + supplied].to_vec();
        }
        self.ensure_stack(base + size)?;
        for slot in &mut self.stack[base + params.min(supplied)..base + size] {
            *slot = Value::Nil;
        }
        // Lua 5.1 vararg functions see their extra arguments as `arg`.
        if proto.vararg && proto.compat_arg {
            let t = self.new_table();
            for (n, v) in varargs.iter().enumerate() {
                self.table_mut(t)?.set(&Value::Int(n as i64 + 1), v.clone())?;
            }
            self.table_mut(t)?.set(&Value::str("n"), Value::Int(varargs.len() as i64))?;
            self.stack[base + params] = Value::Table(t);
        }
        self.top = base + size;
        self.frames.push(Frame { func, proto, upvalues, base, pc: 0, varargs, dest, wanted });
        Ok(())
    }

    fn constant(proto: &Proto, index: u32) -> Value {
        match &proto.constants[index as usize] {
            Constant::Nil => Value::Nil,
            Constant::Bool(v) => Value::Bool(*v),
            Constant::Int(v) => Value::Int(*v),
            Constant::Num(v) => Value::Num(*v),
            Constant::Str(s) => Value::Str(s.clone()),
        }
    }

    fn saved_stack(&self, thread: u32) -> Option<&Vec<Value>> {
        if let Some((_, s)) = self.resumers.iter().find(|(t, _)| *t == thread) {
            return Some(&s.values);
        }
        self.threads.get(thread).map(|t| &t.state.values)
    }

    pub fn cell_get(&self, cell: u32) -> Value {
        match self.cells.get(cell) {
            Some(Cell::Open(thread, slot)) if *thread == self.current => self.stack[*slot].clone(),
            Some(Cell::Open(thread, slot)) => self.saved_stack(*thread).and_then(|s| s.get(*slot)).cloned().unwrap_or_default(),
            Some(Cell::Closed(v)) => v.clone(),
            None => Value::Nil,
        }
    }
    pub fn cell_set(&mut self, cell: u32, value: Value) {
        match self.cells.get_mut(cell) {
            Some(Cell::Open(thread, slot)) => {
                let (thread, slot) = (*thread, *slot);
                if thread == self.current {
                    self.stack[slot] = value;
                } else if let Some((_, s)) = self.resumers.iter_mut().find(|(t, _)| *t == thread) {
                    s.values[slot] = value;
                } else if let Some(t) = self.threads.get_mut(thread) {
                    t.state.values[slot] = value;
                }
            }
            Some(Cell::Closed(v)) => *v = value,
            None => {}
        }
    }
    fn close(&mut self, level: usize) {
        let closing: Vec<(usize, u32)> = self.open.range(level..).map(|(k, v)| (*k, *v)).collect();
        for (slot, cell) in closing {
            let value = self.stack.get(slot).cloned().unwrap_or_default();
            if let Some(c) = self.cells.get_mut(cell) {
                *c = Cell::Closed(value);
            }
            self.open.remove(&slot);
        }
    }

    /// The function's `_ENV`/environment table (upvalue 0 of a main chunk;
    /// `getfenv`/`setfenv`).
    pub fn function_env(&self, f: FuncRef) -> Option<u32> {
        match self.funcs.get(f.0) {
            Some(Function::Lua { proto, upvalues }) => proto.env_upvalue.and_then(|i| upvalues.get(usize::from(i)).copied()),
            _ => None,
        }
    }

    // ---- indexing ---------------------------------------------------------

    /// `object[key]` with `__index`.
    pub fn index(&mut self, object: &Value, key: &Value, host: &mut dyn Host) -> Result<Value> {
        let mut object = object.clone();
        for _ in 0..MAX_META_CHAIN {
            let handler = match &object {
                Value::Table(t) => {
                    let table = self.table(*t)?;
                    let v = table.get(key);
                    if !v.is_nil() {
                        return Ok(v);
                    }
                    match table.meta {
                        None => return Ok(Value::Nil),
                        Some(m) => self.table(m)?.get_str("__index"),
                    }
                }
                Value::UserData(u) if !self.userdata_meta.contains_key(u) => return host.index(self, *u, key),
                other => {
                    let h = self.meta_field(other, "__index");
                    if h.is_nil() {
                        bail!("attempt to index a {} value{}", other.type_name(), describe_key(key));
                    }
                    h
                }
            };
            match handler {
                Value::Nil => return Ok(Value::Nil),
                Value::Function(_) => return Ok(self.call(&handler, vec![object, key.clone()], host)?.into_iter().next().unwrap_or_default()),
                next => object = next,
            }
        }
        bail!("'__index' chain too long; possible loop")
    }

    /// `object[key] = value` with `__newindex`.
    pub fn new_index(&mut self, object: &Value, key: &Value, value: Value, host: &mut dyn Host) -> Result<()> {
        let mut object = object.clone();
        for _ in 0..MAX_META_CHAIN {
            let handler = match &object {
                Value::Table(t) => {
                    let table = self.table(*t)?;
                    let present = !table.get(key).is_nil();
                    let handler = match table.meta {
                        Some(m) if !present => self.table(m)?.get_str("__newindex"),
                        _ => Value::Nil,
                    };
                    if handler.is_nil() {
                        if let Value::Num(n) = key {
                            ensure!(!n.is_nan(), "table index is NaN");
                        }
                        return self.table_mut(*t)?.set(key, value);
                    }
                    handler
                }
                Value::UserData(u) if !self.userdata_meta.contains_key(u) => return host.new_index(self, *u, key, value),
                other => {
                    let h = self.meta_field(other, "__newindex");
                    if h.is_nil() {
                        bail!("attempt to index a {} value{}", other.type_name(), describe_key(key));
                    }
                    h
                }
            };
            match handler {
                Value::Function(_) => {
                    self.call(&handler, vec![object, key.clone(), value], host)?;
                    return Ok(());
                }
                next => object = next,
            }
        }
        bail!("'__newindex' chain too long; possible loop")
    }

    // ---- operators --------------------------------------------------------

    fn meta_binary(&mut self, event: &str, x: &Value, y: &Value, host: &mut dyn Host) -> Result<Option<Value>> {
        let mut h = self.meta_field(x, event);
        if h.is_nil() {
            h = self.meta_field(y, event);
        }
        if h.is_nil() {
            return Ok(None);
        }
        Ok(Some(self.call(&h, vec![x.clone(), y.clone()], host)?.into_iter().next().unwrap_or_default()))
    }

    pub fn arith_meta(&mut self, code: u8, x: &Value, y: &Value, host: &mut dyn Host) -> Result<Value> {
        let numeric = x.to_number().is_some() && y.to_number().is_some();
        if numeric {
            return arith(code, x, y);
        }
        match self.meta_binary(arith_event(code), x, y, host)? {
            Some(v) => Ok(v),
            None => arith(code, x, y),
        }
    }

    pub fn unm(&mut self, x: &Value, host: &mut dyn Host) -> Result<Value> {
        match x.to_number() {
            Some(Value::Int(v)) => Ok(Value::Int(v.wrapping_neg())),
            Some(Value::Num(v)) => Ok(Value::Num(-v)),
            _ => match self.meta_binary("__unm", x, x, host)? {
                Some(v) => Ok(v),
                None => bail!("attempt to perform arithmetic on a {} value", x.type_name()),
            },
        }
    }

    pub fn len(&mut self, x: &Value, host: &mut dyn Host) -> Result<Value> {
        match x {
            Value::Str(s) => Ok(Value::Int(s.len() as i64)),
            Value::Table(t) => {
                // Lua 5.1 ignores __len on tables.
                if self.dialect == Dialect::Lua53 {
                    let h = self.meta_field(x, "__len");
                    if !h.is_nil() {
                        return Ok(self.call(&h, vec![x.clone()], host)?.into_iter().next().unwrap_or_default());
                    }
                }
                Ok(Value::Int(self.table(*t)?.len()))
            }
            other => {
                let h = self.meta_field(other, "__len");
                ensure!(!h.is_nil(), "attempt to get length of a {} value", other.type_name());
                Ok(self.call(&h, vec![x.clone()], host)?.into_iter().next().unwrap_or_default())
            }
        }
    }

    pub fn concat(&mut self, x: &Value, y: &Value, host: &mut dyn Host) -> Result<Value> {
        let text = |v: &Value, d: Dialect| match v {
            Value::Str(s) => Some(s.to_vec()),
            Value::Int(_) | Value::Num(_) => Some(v.display_in(d)),
            _ => None,
        };
        if let (Some(mut a), Some(b)) = (text(x, self.dialect), text(y, self.dialect)) {
            a.extend(b);
            return Ok(Value::bytes(&a));
        }
        match self.meta_binary("__concat", x, y, host)? {
            Some(v) => Ok(v),
            None => {
                let bad = if text(x, self.dialect).is_none() { x } else { y };
                bail!("attempt to concatenate a {} value", bad.type_name())
            }
        }
    }

    pub fn equals(&mut self, x: &Value, y: &Value, host: &mut dyn Host) -> Result<bool> {
        if x.raw_eq(y) {
            return Ok(true);
        }
        let same_kind = matches!((x, y), (Value::Table(_), Value::Table(_)) | (Value::UserData(_), Value::UserData(_)));
        if !same_kind {
            return Ok(false);
        }
        let hx = self.meta_field(x, "__eq");
        if hx.is_nil() {
            return Ok(false);
        }
        if self.dialect != Dialect::Lua53 && !self.meta_field(y, "__eq").raw_eq(&hx) {
            // Lua 5.1 requires the same __eq metamethod on both operands.
            return Ok(false);
        }
        Ok(self.call(&hx, vec![x.clone(), y.clone()], host)?.first().is_some_and(Value::truthy))
    }

    pub fn less_meta(&mut self, x: &Value, y: &Value, or_equal: bool, host: &mut dyn Host) -> Result<bool> {
        let comparable = matches!((x, y), (Value::Int(_) | Value::Num(_), Value::Int(_) | Value::Num(_)) | (Value::Str(_), Value::Str(_)));
        if comparable {
            return less(x, y, or_equal);
        }
        let event = if or_equal { "__le" } else { "__lt" };
        if let Some(v) = self.meta_binary(event, x, y, host)? {
            return Ok(v.truthy());
        }
        if or_equal && let Some(v) = self.meta_binary("__lt", y, x, host)? {
            // a <= b as not (b < a)
            return Ok(!v.truthy());
        }
        less(x, y, or_equal)
    }

    /// `tostring` with `__tostring`.
    pub fn tostring(&mut self, value: &Value, host: &mut dyn Host) -> Result<Vec<u8>> {
        let h = self.meta_field(value, "__tostring");
        if !h.is_nil() {
            let v = self.call(&h, vec![value.clone()], host)?.into_iter().next().unwrap_or_default();
            ensure!(matches!(v, Value::Str(_) | Value::Int(_) | Value::Num(_)), "'__tostring' must return a string");
            return Ok(v.display_in(self.dialect));
        }
        Ok(value.display_in(self.dialect))
    }

    // ---- execution ---------------------------------------------------------

    /// `chunkname:line:` of the Lua frame `level` levels up (1 = innermost).
    /// `call` from a native function that stays on the call stack (its
    /// arguments are visible to `debug.getlocal`).
    pub fn call_native(&mut self, func: &Value, args: Vec<Value>, native_args: Vec<Value>, host: &mut dyn Host) -> Result<Vec<Value>> {
        self.natives.push((self.frames.len(), native_args));
        let r = self.call(func, args, host);
        self.natives.pop();
        r
    }

    pub fn location(&self, level: usize) -> Option<String> {
        let frame = self.frames.len().checked_sub(level).and_then(|i| self.frames.get(i))?;
        let line = frame.proto.lines.get(frame.pc.saturating_sub(1)).copied().unwrap_or(frame.proto.line);
        Some(format!("{}:{line}:", short_source(frame.proto.source.as_deref())))
    }

    /// Slot `n` (1-based) of the Lua frame `level` levels up, or its
    /// vararg `-n`, as `debug.getlocal` reads it.
    pub fn frame_local(&self, level: usize, n: i64) -> Option<Value> {
        // Levels count Lua frames and the native frames (`require`) that
        // called back into Lua, innermost first.
        let mut remaining = level;
        let mut lua_index = self.frames.len();
        let mut natives = self.natives.iter().rev().peekable();
        loop {
            if let Some((at, args)) = natives.peek()
                && *at == lua_index
            {
                if remaining == 1 {
                    return usize::try_from(n).ok().filter(|n| *n >= 1).and_then(|n| args.get(n - 1).cloned());
                }
                remaining -= 1;
                natives.next();
                continue;
            }
            if lua_index == 0 {
                return None;
            }
            if remaining == 1 {
                break;
            }
            remaining -= 1;
            lua_index -= 1;
        }
        let frame = self.frames.get(lua_index - 1)?;
        if n < 0 {
            return frame.varargs.get((-n - 1) as usize).cloned();
        }
        let n = usize::try_from(n).ok().filter(|n| *n >= 1 && *n <= usize::from(frame.proto.stack))?;
        self.stack.get(frame.base + n - 1).cloned()
    }

    /// `debug.traceback`-style list of the live Lua frames.
    pub fn traceback(&self) -> String {
        let mut out = String::from("stack traceback:");
        for frame in self.frames.iter().rev() {
            let line = frame.proto.lines.get(frame.pc.saturating_sub(1)).copied().unwrap_or(frame.proto.line);
            out.push_str(&format!("\n\t{}:{line}: in function <{}:{}>", short_source(frame.proto.source.as_deref()),
                short_source(frame.proto.source.as_deref()), frame.proto.line));
        }
        out
    }

    fn execute(&mut self, entry: usize, host: &mut dyn Host) -> Result<Vec<Value>> {
        let result = self.run(entry, host);
        if self.yielding.is_some() && result.is_ok() {
            // The frames stay for the next resume.
            return result;
        }
        if let Err(error) = result {
            // A runtime error becomes a string with the failing position.
            let error = if error.downcast_ref::<LuaError>().is_some() {
                error
            } else {
                let at = self.location(1).unwrap_or_default();
                anyhow::Error::new(LuaError(Value::str(&format!("{at} {error:#}").trim_start().to_string())))
            };
            if let Some(frame) = self.frames.get(entry) {
                let base = frame.base;
                self.close(base);
            }
            self.frames.truncate(entry);
            return Err(error);
        }
        result
    }

    fn jump(&mut self, word: u32) {
        let frame = self.frames.last_mut().unwrap();
        frame.pc = (frame.pc as i64 + i64::from(Op::sbx(word))) as usize;
    }

    fn run(&mut self, entry: usize, host: &mut dyn Host) -> Result<Vec<Value>> {
        loop {
            self.steps += 1;
            ensure!(self.steps <= self.budget, "Lua instruction budget exhausted (infinite loop?)");
            let frame = self.frames.last_mut().context("Lua frame")?;
            let word = *frame.proto.code.get(frame.pc).context("Lua pc outside code")?;
            frame.pc += 1;
            let base = frame.base;
            let op = Op::decode(word);
            let a = base + op.a as usize;
            macro_rules! proto {
                () => {
                    self.frames.last().unwrap().proto
                };
            }
            macro_rules! rk {
                ($v:expr) => {{
                    let v = $v;
                    if v & 256 != 0 { Self::constant(&proto!(), v & 255) } else { self.stack[base + v as usize].clone() }
                }};
            }
            match op.code {
                0 => self.stack[a] = self.stack[base + op.b as usize].clone(),
                1 => self.stack[a] = Self::constant(&proto!(), Op::bx(word)),
                2 => {
                    let frame = self.frames.last_mut().unwrap();
                    let extra = frame.proto.code[frame.pc];
                    frame.pc += 1;
                    self.stack[a] = Self::constant(&proto!(), Op::ax(extra));
                }
                3 => {
                    self.stack[a] = Value::Bool(op.b != 0);
                    if op.c != 0 {
                        self.frames.last_mut().unwrap().pc += 1;
                    }
                }
                4 => {
                    for slot in &mut self.stack[a..=a + op.b as usize] {
                        *slot = Value::Nil;
                    }
                }
                5 => {
                    let cell = self.frames.last().unwrap().upvalues[op.b as usize];
                    self.stack[a] = self.cell_get(cell);
                }
                6 => {
                    let cell = self.frames.last().unwrap().upvalues[op.b as usize];
                    let table = self.cell_get(cell);
                    let key = rk!(op.c);
                    let v = self.index(&table, &key, host)?;
                    self.stack[a] = v;
                }
                7 => {
                    let table = self.stack[base + op.b as usize].clone();
                    let key = rk!(op.c);
                    let v = self.index(&table, &key, host)?;
                    self.stack[a] = v;
                }
                8 => {
                    let cell = self.frames.last().unwrap().upvalues[op.a as usize];
                    let table = self.cell_get(cell);
                    let (key, value) = (rk!(op.b), rk!(op.c));
                    self.new_index(&table, &key, value, host)?;
                }
                9 => {
                    let cell = self.frames.last().unwrap().upvalues[op.b as usize];
                    let value = self.stack[a].clone();
                    self.cell_set(cell, value);
                }
                10 => {
                    let table = self.stack[a].clone();
                    let (key, value) = (rk!(op.b), rk!(op.c));
                    self.new_index(&table, &key, value, host)?;
                }
                11 => {
                    let t = self.new_table();
                    self.stack[a] = Value::Table(t);
                }
                12 => {
                    let object = self.stack[base + op.b as usize].clone();
                    let key = rk!(op.c);
                    self.stack[a + 1] = object.clone();
                    let v = self.index(&object, &key, host)?;
                    self.stack[a] = v;
                }
                13..=24 => {
                    let (x, y) = (rk!(op.b), rk!(op.c));
                    let v = self.arith_meta(op.code, &x, &y, host)?;
                    self.stack[a] = v;
                }
                25 => {
                    let x = self.stack[base + op.b as usize].clone();
                    let v = self.unm(&x, host)?;
                    self.stack[a] = v;
                }
                26 => {
                    let x = self.stack[base + op.b as usize].clone();
                    let v = match to_bits(&x) {
                        Ok(bits) => Value::Int(!bits),
                        Err(e) => match self.meta_binary("__bnot", &x, &x, host)? {
                            Some(v) => v,
                            None => return Err(e),
                        },
                    };
                    self.stack[a] = v;
                }
                27 => self.stack[a] = Value::Bool(!self.stack[base + op.b as usize].truthy()),
                28 => {
                    let x = self.stack[base + op.b as usize].clone();
                    let v = self.len(&x, host)?;
                    self.stack[a] = v;
                }
                29 => {
                    // Right to left, as lua_concat does.
                    let mut acc = self.stack[base + op.c as usize].clone();
                    for slot in (base + op.b as usize..base + op.c as usize).rev() {
                        let left = self.stack[slot].clone();
                        acc = self.concat(&left, &acc, host)?;
                    }
                    self.stack[a] = acc;
                }
                30 => {
                    if op.a != 0 {
                        self.close(base + op.a as usize - 1);
                    }
                    self.jump(word);
                }
                31..=33 => {
                    let (x, y) = (rk!(op.b), rk!(op.c));
                    let truth = match op.code {
                        31 => self.equals(&x, &y, host)?,
                        32 => self.less_meta(&x, &y, false, host)?,
                        _ => self.less_meta(&x, &y, true, host)?,
                    };
                    if truth != (op.a != 0) {
                        self.frames.last_mut().unwrap().pc += 1;
                    }
                }
                34 => {
                    if self.stack[a].truthy() != (op.c != 0) {
                        self.frames.last_mut().unwrap().pc += 1;
                    }
                }
                35 => {
                    let value = self.stack[base + op.b as usize].clone();
                    if value.truthy() == (op.c != 0) {
                        self.stack[a] = value;
                    } else {
                        self.frames.last_mut().unwrap().pc += 1;
                    }
                }
                36 | 47 => {
                    if op.code == 47 {
                        self.shift_fr2_args(a, op.b)?;
                    }
                    let nargs = if op.b == 0 { self.top - (a + 1) } else { op.b as usize - 1 };
                    let func = self.stack[a].clone();
                    self.invoke(func, a, nargs, op.c as i32 - 1, host)?;
                    if self.yielding.is_some() {
                        return Ok(Vec::new());
                    }
                }
                37 | 48 => {
                    if op.code == 48 {
                        self.shift_fr2_args(a, op.b)?;
                    }
                    let nargs = if op.b == 0 { self.top - (a + 1) } else { op.b as usize - 1 };
                    let mut func = self.stack[a].clone();
                    let mut nargs = nargs;
                    if !matches!(func, Value::Function(_)) {
                        // __call: the object becomes the first argument.
                        let handler = self.meta_field(&func, "__call");
                        if !matches!(handler, Value::Function(_)) {
                            bail!("{}", self.call_error(&func, a));
                        }
                        self.ensure_stack(a + nargs + 2)?;
                        for n in (1..=nargs).rev() {
                            self.stack[a + n + 1] = self.stack[a + n].clone();
                        }
                        self.stack[a + 1] = func;
                        self.stack[a] = handler.clone();
                        func = handler;
                        nargs += 1;
                    }
                    self.close(base);
                    let frame = self.frames.pop().unwrap();
                    let (dest, wanted) = (frame.dest, frame.wanted);
                    for n in 0..=nargs {
                        self.stack[dest + n] = self.stack[a + n].clone();
                    }
                    let lua = matches!(&func, Value::Function(f) if matches!(self.funcs.get(f.0), Some(Function::Lua { .. })));
                    if !lua && self.frames.len() == entry {
                        let args = self.stack[dest + 1..dest + 1 + nargs].to_vec();
                        self.top = dest;
                        let results = self.call_inner(&func, args, host)?;
                        if self.yielding.is_some() {
                            // `return coroutine.yield(...)` from the body.
                            return Ok(Vec::new());
                        }
                        return Ok(results);
                    }
                    self.invoke(func, dest, nargs, wanted, host)?;
                    if self.yielding.is_some() {
                        return Ok(Vec::new());
                    }
                    if !lua && wanted >= 0 {
                        let caller = self.frames.last().unwrap();
                        self.top = caller.base + usize::from(caller.proto.stack);
                    }
                }
                38 => {
                    let count = if op.b == 0 { self.top - a } else { op.b as usize - 1 };
                    self.close(base);
                    if let Some(done) = self.finish_return(a, count, entry)? {
                        return Ok(done);
                    }
                }
                39 => {
                    let step = self.stack[a + 2].clone();
                    match (&self.stack[a], &step) {
                        (Value::Int(i), Value::Int(s)) => {
                            let limit = match &self.stack[a + 1] {
                                Value::Int(l) => *l,
                                _ => bail!("'for' limit"),
                            };
                            if let Some(next) = i.checked_add(*s)
                                && (if *s > 0 { next <= limit } else { next >= limit })
                            {
                                self.stack[a] = Value::Int(next);
                                self.stack[a + 3] = Value::Int(next);
                                self.jump(word);
                            }
                        }
                        _ => {
                            let i = self.stack[a].as_f64().context("'for' value")?;
                            let s = step.as_f64().context("'for' step")?;
                            let limit = self.stack[a + 1].as_f64().context("'for' limit")?;
                            let next = i + s;
                            if if s > 0. { next <= limit } else { next >= limit } {
                                self.stack[a] = Value::Num(next);
                                self.stack[a + 3] = Value::Num(next);
                                self.jump(word);
                            }
                        }
                    }
                }
                40 => {
                    let init = self.stack[a].to_number().context("'for' initial value must be a number")?;
                    let limit = self.stack[a + 1].to_number().context("'for' limit must be a number")?;
                    let step = self.stack[a + 2].to_number().context("'for' step must be a number")?;
                    match (&init, &step) {
                        (Value::Int(i), Value::Int(s)) if self.dialect == Dialect::Lua53 || matches!(limit, Value::Int(_)) => {
                            if self.dialect == Dialect::Lua53 {
                                ensure!(*s != 0, "'for' step is zero");
                            }
                            // Float limits clip to the integer range of the loop.
                            let limit = match limit {
                                Value::Int(l) => l,
                                Value::Num(l) => {
                                    if *s > 0 { l.floor().clamp(i64::MIN as f64, i64::MAX as f64) as i64 } else { l.ceil().clamp(i64::MIN as f64, i64::MAX as f64) as i64 }
                                }
                                _ => unreachable!(),
                            };
                            self.stack[a + 1] = Value::Int(limit);
                            self.stack[a] = Value::Int(i.wrapping_sub(*s));
                        }
                        _ => {
                            let s = step.as_f64().unwrap();
                            if self.dialect == Dialect::Lua53 {
                                ensure!(s != 0., "'for' step is zero");
                            }
                            self.stack[a] = Value::Num(init.as_f64().unwrap() - s);
                            self.stack[a + 1] = Value::Num(limit.as_f64().unwrap());
                            self.stack[a + 2] = Value::Num(s);
                        }
                    }
                    self.jump(word);
                }
                41 => {
                    let func = self.stack[a].clone();
                    self.ensure_stack(a + 6)?;
                    self.stack[a + 3] = func.clone();
                    self.stack[a + 4] = self.stack[a + 1].clone();
                    self.stack[a + 5] = self.stack[a + 2].clone();
                    self.invoke(func, a + 3, 2, op.c as i32, host)?;
                    if self.yielding.is_some() {
                        return Ok(Vec::new());
                    }
                }
                42 => {
                    if !self.stack[a + 1].is_nil() {
                        self.stack[a] = self.stack[a + 1].clone();
                        self.jump(word);
                    }
                }
                43 => {
                    let count = if op.b == 0 { self.top - a - 1 } else { op.b as usize };
                    let block = if op.c == 0 {
                        let frame = self.frames.last_mut().unwrap();
                        let extra = frame.proto.code[frame.pc];
                        frame.pc += 1;
                        Op::ax(extra) as i64
                    } else {
                        i64::from(op.c)
                    };
                    let Value::Table(t) = self.stack[a].clone() else { bail!("SETLIST target") };
                    let first = (block - 1) * 50;
                    for n in 1..=count {
                        let value = self.stack[a + n].clone();
                        self.table_mut(t)?.set(&Value::Int(first + n as i64), value)?;
                    }
                    self.top = base + usize::from(proto!().stack);
                }
                44 => {
                    let (proto, current) = {
                        let frame = self.frames.last().unwrap();
                        (frame.proto.protos[Op::bx(word) as usize].clone(), frame.upvalues.clone())
                    };
                    let mut upvalues = Vec::with_capacity(proto.upvalues.len());
                    for (instack, index) in &proto.upvalues {
                        if *instack {
                            let slot = base + usize::from(*index);
                            let cell = match self.open.get(&slot) {
                                Some(cell) => *cell,
                                None => {
                                    let cell = self.cells.insert(Cell::Open(self.current, slot));
                                    self.open.insert(slot, cell);
                                    cell
                                }
                            };
                            upvalues.push(cell);
                        } else {
                            upvalues.push(current[usize::from(*index)]);
                        }
                    }
                    self.allocations += 1;
                    self.stack[a] = Value::Function(FuncRef(self.funcs.insert(Function::Lua { proto, upvalues })));
                }
                45 => {
                    let varargs = self.frames.last().unwrap().varargs.clone();
                    let count = if op.b == 0 { varargs.len() } else { op.b as usize - 1 };
                    self.ensure_stack(a + count)?;
                    for n in 0..count {
                        self.stack[a + n] = varargs.get(n).cloned().unwrap_or_default();
                    }
                    if op.b == 0 {
                        self.top = a + count;
                    }
                }
                49 => {
                    // LuaJIT FORI: coerce, then skip the loop if it never runs.
                    let num = |v: &Value, what: &str| v.to_number().and_then(|n| n.as_f64()).with_context(|| format!("'for' {what} must be a number"));
                    let (i, l, st) = (num(&self.stack[a], "initial value")?, num(&self.stack[a + 1], "limit")?, num(&self.stack[a + 2], "step")?);
                    self.stack[a] = Value::Num(i);
                    self.stack[a + 1] = Value::Num(l);
                    self.stack[a + 2] = Value::Num(st);
                    if if st >= 0. { i <= l } else { i >= l } {
                        self.stack[a + 3] = Value::Num(i);
                    } else {
                        self.jump(word);
                    }
                }
                50 => {
                    // LuaJIT FORL: step, then loop back while in range.
                    let (i, l, st) = (self.stack[a].as_f64().unwrap_or(0.), self.stack[a + 1].as_f64().unwrap_or(0.), self.stack[a + 2].as_f64().unwrap_or(0.));
                    let next = i + st;
                    if if st >= 0. { next <= l } else { next >= l } {
                        self.stack[a] = Value::Num(next);
                        self.stack[a + 3] = Value::Num(next);
                        self.jump(word);
                    }
                }
                51 => {
                    // LuaJIT TSETM: R(A-1)[k + i] = R(A + i) up to top.
                    let start = Self::constant(&proto!(), Op::bx(word)).as_i64().context("TSETM index")?;
                    let table = self.stack[a - 1].clone();
                    let Value::Table(t) = table else { bail!("TSETM target is not a table") };
                    for (n, slot) in (a..self.top).enumerate() {
                        let value = self.stack[slot].clone();
                        self.table_mut(t)?.set(&Value::Int(start + n as i64), value)?;
                    }
                    self.top = base + usize::from(proto!().stack);
                }
                other => bail!("Lua opcode {other} is not valid here"),
            }
        }
    }

    /// LuaJIT GC64 two-slot frames: move the arguments of a call at `a`
    /// from `a+2..` to `a+1..` (B = args + 1, or 0 for up to `top`).
    fn shift_fr2_args(&mut self, a: usize, b: u32) -> Result<()> {
        let n = if b == 0 { self.top.saturating_sub(a + 2) } else { b as usize - 1 };
        self.ensure_stack(a + 2 + n)?;
        for k in 0..n {
            self.stack[a + 1 + k] = self.stack[a + 2 + k].clone();
        }
        if b == 0 {
            self.top = a + 1 + n;
        }
        Ok(())
    }

    /// Call `func` whose arguments are at `slot+1..slot+1+nargs`; results go
    /// to `slot..` (`wanted` < 0: all, setting `top`).
    fn invoke(&mut self, func: Value, slot: usize, nargs: usize, wanted: i32, host: &mut dyn Host) -> Result<()> {
        let f = match &func {
            Value::Function(f) => *f,
            other => {
                let handler = self.meta_field(other, "__call");
                if !matches!(handler, Value::Function(_)) {
                    bail!("{}", self.call_error(other, slot));
                }
                self.ensure_stack(slot + nargs + 2)?;
                for n in (1..=nargs).rev() {
                    self.stack[slot + n + 1] = self.stack[slot + n].clone();
                }
                self.stack[slot + 1] = func.clone();
                self.stack[slot] = handler.clone();
                return self.invoke(handler, slot, nargs + 1, wanted, host);
            }
        };
        let function = self.funcs.get(f.0).context("collected Lua function")?.clone();
        match function {
            Function::Lua { proto, upvalues } => {
                self.top = slot + 1 + nargs;
                self.enter(f, proto, upvalues, slot + 1, slot, wanted)
            }
            Function::Builtin { id, state } => {
                let args = self.stack[slot + 1..slot + 1 + nargs].to_vec();
                let saved = self.top;
                self.top = slot + 1 + nargs;
                let results = stdlib::call(self, host, f, id, &state, args);
                self.top = saved;
                let results = results?;
                if self.yielding.is_some() {
                    self.pending_call = Some((slot, wanted));
                    return Ok(());
                }
                self.place(slot, results, wanted)
            }
            Function::Host(id) => {
                let args = self.stack[slot + 1..slot + 1 + nargs].to_vec();
                let saved = self.top;
                self.top = slot + 1 + nargs;
                let results = host.call(self, id, args);
                self.top = saved;
                self.place(slot, results?, wanted)
            }
        }
    }

    fn place(&mut self, slot: usize, results: Vec<Value>, wanted: i32) -> Result<()> {
        let count = if wanted < 0 { results.len() } else { wanted as usize };
        self.ensure_stack(slot + count.max(1))?;
        let mut results = results.into_iter();
        for n in 0..count {
            self.stack[slot + n] = results.next().unwrap_or_default();
        }
        if wanted < 0 {
            self.top = slot + count;
        }
        Ok(())
    }

    /// Pop the current frame returning `count` values from `from`.
    fn finish_return(&mut self, from: usize, count: usize, entry: usize) -> Result<Option<Vec<Value>>> {
        let frame = self.frames.pop().context("return without frame")?;
        let values: Vec<Value> = self.stack[from..from + count].to_vec();
        if self.frames.len() == entry {
            self.top = frame.dest;
            return Ok(Some(values));
        }
        let caller = self.frames.last().unwrap();
        let caller_top = caller.base + usize::from(caller.proto.stack);
        self.place(frame.dest, values, frame.wanted)?;
        if frame.wanted >= 0 {
            self.top = caller_top;
        }
        Ok(None)
    }

    // ---- coroutines --------------------------------------------------------

    pub fn create_thread(&mut self, func: Value) -> Value {
        self.allocations += 1;
        Value::Thread(self.threads.insert(Thread { func, state: Stack::default(), status: CoStatus::Suspended, pending: Pending::Start }))
    }

    pub fn running_thread(&self) -> Option<u32> {
        (self.current != MAIN_THREAD).then_some(self.current)
    }

    pub fn thread_status(&self, id: u32) -> CoStatus {
        if id == self.current {
            return CoStatus::Running;
        }
        if self.resumers.iter().any(|(t, _)| *t == id) {
            return CoStatus::Normal;
        }
        self.threads.get(id).map_or(CoStatus::Dead, |t| t.status)
    }

    /// Whether `coroutine.yield` may suspend here (inside a coroutine and
    /// not across a host or built-in call).
    pub fn yieldable(&self) -> bool {
        self.current != MAIN_THREAD && self.depth == self.co_depth
    }

    /// `coroutine.yield`: called by the built-in; the run loop suspends.
    pub fn request_yield(&mut self, values: Vec<Value>) -> Result<()> {
        ensure!(self.current != MAIN_THREAD, "attempt to yield from outside a coroutine");
        ensure!(self.depth == self.co_depth, "attempt to yield across a C-call boundary");
        self.yielding = Some(values);
        Ok(())
    }

    fn swap_in(&mut self, id: u32) -> Result<()> {
        let thread = self.threads.get_mut(id).context("collected coroutine")?;
        let incoming = std::mem::take(&mut thread.state);
        let outgoing = Stack {
            values: std::mem::replace(&mut self.stack, incoming.values),
            top: std::mem::replace(&mut self.top, incoming.top),
            frames: std::mem::replace(&mut self.frames, incoming.frames),
            open: std::mem::replace(&mut self.open, incoming.open),
        };
        self.resumers.push((self.current, outgoing));
        self.current = id;
        Ok(())
    }

    fn swap_out(&mut self) {
        let id = self.current;
        let (back, outer) = self.resumers.pop().expect("resumer");
        let state = Stack {
            values: std::mem::replace(&mut self.stack, outer.values),
            top: std::mem::replace(&mut self.top, outer.top),
            frames: std::mem::replace(&mut self.frames, outer.frames),
            open: std::mem::replace(&mut self.open, outer.open),
        };
        if let Some(t) = self.threads.get_mut(id) {
            t.state = state;
        }
        self.current = back;
    }

    /// `coroutine.resume`: Ok(values) on yield or return, Err(value) on error.
    pub fn resume(&mut self, id: u32, args: Vec<Value>, host: &mut dyn Host) -> Result<std::result::Result<Vec<Value>, Value>> {
        match self.thread_status(id) {
            CoStatus::Suspended => {}
            CoStatus::Dead => return Ok(Err(Value::str("cannot resume dead coroutine"))),
            _ => return Ok(Err(Value::str("cannot resume non-suspended coroutine"))),
        }
        let (func, pending) = {
            let t = self.threads.get(id).context("collected coroutine")?;
            (t.func.clone(), t.pending)
        };
        self.swap_in(id)?;
        let saved_depth = std::mem::replace(&mut self.co_depth, self.depth);
        if let Some(t) = self.threads.get_mut(id) {
            t.status = CoStatus::Running;
        }
        let result = match pending {
            Pending::Start => self.call_inner(&func, args, host),
            Pending::Return => Ok(args),
            Pending::Call(slot, wanted) => {
                let resumed = self.place(slot, args, wanted).and_then(|_| {
                    if wanted >= 0
                        && let Some(f) = self.frames.last()
                    {
                        self.top = f.base + usize::from(f.proto.stack);
                    }
                    self.execute(0, host)
                });
                resumed
            }
        };
        self.co_depth = saved_depth;
        let outcome = match result {
            Ok(values) => match self.yielding.take() {
                Some(yielded) => {
                    let pending = match self.pending_call.take() {
                        Some((slot, wanted)) if !self.frames.is_empty() => Pending::Call(slot, wanted),
                        _ => Pending::Return,
                    };
                    if let Some(t) = self.threads.get_mut(id) {
                        t.status = CoStatus::Suspended;
                        t.pending = pending;
                    }
                    Ok(yielded)
                }
                None => {
                    self.close(0);
                    if let Some(t) = self.threads.get_mut(id) {
                        t.status = CoStatus::Dead;
                    }
                    Ok(values)
                }
            },
            Err(error) => {
                self.yielding = None;
                self.pending_call = None;
                self.close(0);
                if let Some(t) = self.threads.get_mut(id) {
                    t.status = CoStatus::Dead;
                }
                Err(error_value(&error))
            }
        };
        self.swap_out();
        Ok(outcome)
    }

    // ---- collection --------------------------------------------------------

    /// Mark-sweep from globals, libraries, `registry`, every thread and
    /// `roots`. Returns the number of freed objects.
    pub fn collect(&mut self, roots: &[Value]) -> usize {
        let mut tables = vec![false; self.tables.slots.len()];
        let mut funcs = vec![false; self.funcs.slots.len()];
        let mut cells = vec![false; self.cells.slots.len()];
        let mut threads = vec![false; self.threads.slots.len()];
        let mut work: Vec<Value> = vec![Value::Table(self.globals), Value::Table(self.string_lib), Value::Table(self.string_meta), Value::Table(self.loaded)];
        work.extend(self.registry.iter().cloned());
        work.extend(roots.iter().cloned());
        work.extend(self.userdata_meta.values().map(|t| Value::Table(*t)));
        let mut stacks: Vec<&Stack> = self.resumers.iter().map(|(_, s)| s).collect();
        let current = Stack { values: Vec::new(), top: 0, frames: Vec::new(), open: BTreeMap::new() };
        stacks.push(&current);
        work.extend(self.stack.iter().cloned());
        for frame in &self.frames {
            work.push(Value::Function(frame.func));
            work.extend(frame.varargs.iter().cloned());
        }
        for cell in self.open.values() {
            if let Some(m) = cells.get_mut(*cell as usize) {
                *m = true;
            }
        }
        for s in stacks {
            work.extend(s.values.iter().cloned());
            for frame in &s.frames {
                work.push(Value::Function(frame.func));
                work.extend(frame.varargs.iter().cloned());
            }
            for cell in s.open.values() {
                if let Some(m) = cells.get_mut(*cell as usize) {
                    *m = true;
                }
            }
        }
        if self.current != MAIN_THREAD {
            work.push(Value::Thread(self.current));
        }
        for (t, _) in &self.resumers {
            if *t != MAIN_THREAD {
                work.push(Value::Thread(*t));
            }
        }
        while let Some(value) = work.pop() {
            match value {
                Value::Table(t) => {
                    let n = t.0 as usize;
                    if n >= tables.len() || tables[n] {
                        continue;
                    }
                    tables[n] = true;
                    if let Some(table) = self.tables.get(t.0) {
                        if let Some(m) = table.meta {
                            work.push(Value::Table(m));
                        }
                        for (k, v) in table.values() {
                            work.push(k);
                            work.push(v.clone());
                        }
                    }
                }
                Value::Function(f) => {
                    let n = f.0 as usize;
                    if n >= funcs.len() || funcs[n] {
                        continue;
                    }
                    funcs[n] = true;
                    match self.funcs.get(f.0) {
                        Some(Function::Lua { upvalues, .. }) => {
                            for cell in upvalues {
                                let c = *cell as usize;
                                if c < cells.len() && !cells[c] {
                                    cells[c] = true;
                                    if let Some(Cell::Closed(v)) = self.cells.get(*cell) {
                                        work.push(v.clone());
                                    }
                                }
                            }
                        }
                        Some(Function::Builtin { state, .. }) => work.extend(state.iter().cloned()),
                        _ => {}
                    }
                }
                Value::Thread(t) => {
                    let n = t as usize;
                    if n >= threads.len() || threads[n] {
                        continue;
                    }
                    threads[n] = true;
                    if let Some(thread) = self.threads.get(t) {
                        work.push(thread.func.clone());
                        work.extend(thread.state.values.iter().cloned());
                        for frame in &thread.state.frames {
                            work.push(Value::Function(frame.func));
                            work.extend(frame.varargs.iter().cloned());
                        }
                        for cell in thread.state.open.values() {
                            if let Some(m) = cells.get_mut(*cell as usize) {
                                *m = true;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.allocations = 0;
        self.tables.retain(&tables) + self.funcs.retain(&funcs) + self.cells.retain(&cells) + self.threads.retain(&threads)
    }
    /// Objects allocated since the last collection.
    pub fn allocations(&self) -> usize {
        self.allocations
    }
    pub fn next_random(&mut self) -> u64 {
        // xorshift64*: deterministic per VM, seeded by `math.randomseed`.
        let mut x = self.random;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.random = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

/// `luaO_chunkid`: `@file` names the file, `=name` is literal, and other
/// sources are shown as `[string "first line..."]`.
impl Lua {
    /// "attempt to call ..." naming what the calling instruction's register
    /// was loaded from (Lua's `getobjname`, LuaJIT's `lj_debug_slotname`):
    /// works on stripped chunks, since it reads only the code and constants.
    fn call_error(&self, value: &Value, slot: usize) -> String {
        let what = self.frames.last().and_then(|f| {
            let reg = u32::try_from(slot.checked_sub(f.base)?).ok()?;
            let code = &f.proto.code;
            let k = |rk: u32| match (rk & 256 != 0).then(|| f.proto.constants.get((rk & 255) as usize)).flatten() {
                Some(crate::chunk::Constant::Str(s)) => Some(String::from_utf8_lossy(s).into_owned()),
                _ => None,
            };
            let call_pc = f.pc.checked_sub(1)?;
            for pc in (call_pc.saturating_sub(64)..call_pc).rev() {
                let op = Op::decode(code[pc]);
                if op.a != reg || matches!(op.code, 8 | 9 | 10 | 30..=34 | 38 | 43) {
                    continue;
                }
                return match op.code {
                    6 if f.proto.env_upvalue.is_none_or(|e| u32::from(e) == op.b) => k(op.c).map(|n| format!("global '{n}'")),
                    // LuaJIT `obj:m()` is MOV self-slot then TGETS: a method.
                    7 if pc > 0 && {
                        let prev = Op::decode(code[pc - 1]);
                        prev.code == 0 && prev.b == op.b && (prev.a == reg + 1 || prev.a == reg + 2)
                    } =>
                    {
                        k(op.c).map(|n| format!("method '{n}'"))
                    }
                    6 | 7 => k(op.c).map(|n| format!("field '{n}'")),
                    12 => k(op.c).map(|n| format!("method '{n}'")),
                    5 => Some("upvalue".into()),
                    _ => None,
                };
            }
            None
        });
        match what {
            Some(w) if self.dialect == Dialect::Lua53 => format!("attempt to call a {} value ({w})", value.type_name()),
            Some(w) => format!("attempt to call {w} (a {} value)", value.type_name()),
            None => format!("attempt to call a {} value", value.type_name()),
        }
    }
}

pub fn short_source(source: Option<&[u8]>) -> String {
    let Some(source) = source else { return "?".into() };
    let text = String::from_utf8_lossy(source);
    if let Some(rest) = text.strip_prefix('@').or_else(|| text.strip_prefix('=')) {
        return rest.to_string();
    }
    let line = text.lines().next().unwrap_or("");
    let short: String = line.chars().take(40).collect();
    if short.len() < text.len() { format!("[string \"{short}...\"]") } else { format!("[string \"{short}\"]") }
}

fn describe_key(key: &Value) -> String {
    match key {
        Value::Str(s) => format!(" (field '{}')", String::from_utf8_lossy(s)),
        _ => String::new(),
    }
}

pub fn to_bits(v: &Value) -> Result<i64> {
    match v.to_number() {
        Some(Value::Int(i)) => Ok(i),
        Some(Value::Num(f)) if f.fract() == 0. && (-9.223_372_036_854_775_8e18..9.223_372_036_854_775_8e18).contains(&f) => Ok(f as i64),
        Some(_) => bail!("number has no integer representation"),
        None => bail!("attempt to perform bitwise operation on a {} value", v.type_name()),
    }
}

pub fn arith(code: u8, x: &Value, y: &Value) -> Result<Value> {
    if (20..=24).contains(&code) {
        let (a, b) = (to_bits(x)?, to_bits(y)?);
        return Ok(Value::Int(match code {
            20 => a & b,
            21 => a | b,
            22 => a ^ b,
            23 => shift_left(a, b),
            _ => shift_left(a, b.wrapping_neg()),
        }));
    }
    let (Some(a), Some(b)) = (x.to_number(), y.to_number()) else {
        let bad = if x.to_number().is_none() { x } else { y };
        bail!("attempt to perform arithmetic on a {} value", bad.type_name())
    };
    if let (Value::Int(a), Value::Int(b)) = (&a, &b) {
        let (a, b) = (*a, *b);
        match code {
            13 => return Ok(Value::Int(a.wrapping_add(b))),
            14 => return Ok(Value::Int(a.wrapping_sub(b))),
            15 => return Ok(Value::Int(a.wrapping_mul(b))),
            16 => {
                ensure!(b != 0, "attempt to perform 'n%%0'");
                let r = a.wrapping_rem(b);
                return Ok(Value::Int(if r != 0 && (r ^ b) < 0 { r + b } else { r }));
            }
            19 => {
                ensure!(b != 0, "attempt to perform 'n//0'");
                let q = a.wrapping_div(b);
                return Ok(Value::Int(if (a % b != 0) && ((a ^ b) < 0) { q - 1 } else { q }));
            }
            _ => {}
        }
    }
    let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
    Ok(Value::Num(match code {
        13 => a + b,
        14 => a - b,
        15 => a * b,
        16 => {
            // Lua 5.1: a - floor(a/b)*b; 5.3 fmod with sign fix. Equal for finite b.
            let r = a % b;
            if r != 0. && (r < 0.) != (b < 0.) { r + b } else { r }
        }
        17 => a.powf(b),
        18 => a / b,
        19 => (a / b).floor(),
        _ => bail!("arithmetic opcode {code}"),
    }))
}

fn shift_left(a: i64, b: i64) -> i64 {
    if b <= -64 || b >= 64 {
        0
    } else if b >= 0 {
        ((a as u64) << b) as i64
    } else {
        ((a as u64) >> (-b)) as i64
    }
}

pub fn less(x: &Value, y: &Value, or_equal: bool) -> Result<bool> {
    match (x, y) {
        (Value::Int(a), Value::Int(b)) => Ok(if or_equal { a <= b } else { a < b }),
        (Value::Int(_) | Value::Num(_), Value::Int(_) | Value::Num(_)) => {
            let (a, b) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            Ok(if or_equal { a <= b } else { a < b })
        }
        (Value::Str(a), Value::Str(b)) => Ok(if or_equal { a <= b } else { a < b }),
        _ => bail!("attempt to compare {} with {}", x.type_name(), y.type_name()),
    }
}
