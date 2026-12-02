// SPDX-License-Identifier: MPL-2.0
//! The cocos2d-x Lua binding (tolua++ in 0.8–2.x, tolua in 3.x) over
//! `crysirror-lua`.
//!
//! Class tables come from the selected API profile: every class the
//! release registers gets its table under its script name (`cc.Sprite`,
//! `CCSprite`, `ccui.Button`), whose metatable is its first parent's
//! table, and one host function per method or static the release defines.
//! A name the profile defines but this runtime does not implement fails
//! visibly when called. An engine object is a userdata whose id is the
//! runtime object id (one identity per object, as tolua's ubox); its
//! metatable is its class table, and fields scripts store on it go to the
//! peer table (`tolua.setpeer`). `require` resolves through `FileUtils`
//! and `package.path` like `cocos2dx_lua_loader`, accepting source, luac
//! and LuaJIT bytecode, and XXTEA-signed chunks when a key is configured.
//!
//! Errors inside script callbacks are reported through
//! `__G__TRACKBACK__` and logged, and the engine continues, as
//! `LuaStack::executeFunction` does.
pub(crate) mod methods;
pub mod xxtea;

use crate::profile::Profile;
use crate::rt::{Arg, ObjId, Runtime, Script};
use anyhow::{Result, bail};
use crysirror_lua::{Host, Lua, TableRef, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

pub fn intern(s: &str) -> &'static str {
    static SET: OnceLock<Mutex<std::collections::BTreeSet<&'static str>>> = OnceLock::new();
    let mut set = SET.get_or_init(Default::default).lock().expect("intern lock");
    if let Some(v) = set.get(s) {
        return v;
    }
    let v: &'static str = Box::leak(s.to_owned().into_boxed_str());
    set.insert(v);
    v
}

/// Binding-neutral class names: `cc.Sprite` and `CCSprite` are `Sprite`;
/// `ccui.Button` is `ui.Button`, `ccs.Armature` is `cs.Armature`.
pub fn canonical(script: &str) -> &'static str {
    let c = if let Some(r) = script.strip_prefix("cc.") {
        r.to_owned()
    } else if let Some(r) = script.strip_prefix("ccui.") {
        format!("ui.{r}")
    } else if let Some(r) = script.strip_prefix("ccs.") {
        format!("cs.{r}")
    } else if script.len() > 2 && script.starts_with("CC") && script.as_bytes()[2].is_ascii_uppercase() {
        script[2..].to_owned()
    } else {
        script.to_owned()
    };
    intern(&c)
}

#[derive(Clone, Copy, Debug)]
enum Func {
    Method { class: &'static str, name: &'static str },
    Static { class: &'static str, name: &'static str },
    Index,
    NewIndex,
    Tolua(&'static str),
    Global(&'static str),
    /// The scoped `io` library and file methods.
    Io(&'static str),
    /// LuaFileSystem (`lfs`) over the game files and the writable path.
    Lfs(&'static str),
    /// A function of a foreign script runtime (`Foreign`), handed to the
    /// method layer as a callback; the runtime calls it, never Lua.
    Foreign(u32),
    /// tolua++ `class_call_event`: `CCPoint(x, y)` runs the class's `.call`
    /// (its `new_local` constructor).
    ClassCall,
}

pub struct Binding {
    pub tag: String,
    pub version: Vec<u16>,
    /// 0.x–2.x naming (`CCNode`, global classes).
    pub legacy: bool,
    funcs: Vec<Func>,
    tables: HashMap<&'static str, TableRef>,
    script_names: HashMap<&'static str, &'static str>,
    parents: HashMap<&'static str, Vec<&'static str>>,
    handlers: TableRef,
    next_handler: u64,
    peers: TableRef,
    index: Value,
    newindex: Value,
    pub xxtea: Option<(Vec<u8>, Vec<u8>)>,
    pub errors: u32,
    /// quick-cocos2d-x native extensions (`Node:setTouchEnabled`, ...).
    pub quick: bool,
    /// The native function registered for (class, name), for
    /// `tolua.getcfunction` after scripts override the table entry.
    natives: HashMap<(&'static str, &'static str), Value>,
}

/// The Lua host: the runtime and the binding. `ext` is the script
/// runtime driving the shared method layer when it is not this Lua state
/// (the JS bindings, `crate::js`): runtime callbacks go there.
pub struct Hosted<'a> {
    pub rt: &'a mut Runtime,
    pub b: &'a mut Binding,
    pub ext: Option<&'a mut dyn Foreign>,
}

/// A script runtime other than Lua that calls the method layer with this
/// binding and Lua state as its value arena (see `crate::js`).
pub trait Foreign {
    fn call(&mut self, rt: &mut Runtime, b: &mut Binding, lua: &mut Lua, handler: u64, args: Vec<Arg>) -> Result<Vec<Arg>>;
    fn node_event(&mut self, rt: &mut Runtime, b: &mut Binding, lua: &mut Lua, node: ObjId, event: &str) -> Result<()>;
    fn call_method(&mut self, rt: &mut Runtime, b: &mut Binding, lua: &mut Lua, object: ObjId, method: &str, args: Vec<Arg>) -> Result<Vec<Arg>>;
    fn lifecycle(&mut self, rt: &mut Runtime, b: &mut Binding, lua: &mut Lua, node: ObjId, method: &str) -> Result<bool>;
    fn released(&mut self, object: ObjId);
}

/// The script the runtime calls back during a method: the foreign
/// runtime when there is one, else this Lua state.
pub struct ScriptOf<'a> {
    pub ext: Option<&'a mut dyn Foreign>,
    pub cx: Cx<'a>,
}

impl Script for ScriptOf<'_> {
    fn call(&mut self, rt: &mut Runtime, handler: u64, args: Vec<Arg>) -> Result<Vec<Arg>> {
        match &mut self.ext {
            Some(f) => f.call(rt, self.cx.b, self.cx.lua, handler, args),
            None => self.cx.call(rt, handler, args),
        }
    }
    fn node_event(&mut self, rt: &mut Runtime, node: ObjId, event: &str) -> Result<()> {
        match &mut self.ext {
            Some(f) => f.node_event(rt, self.cx.b, self.cx.lua, node, event),
            None => self.cx.node_event(rt, node, event),
        }
    }
    fn release_handler(&mut self, handler: u64) {
        self.cx.release_handler(handler)
    }
    fn released(&mut self, object: ObjId) {
        if let Some(f) = &mut self.ext {
            f.released(object);
        }
        self.cx.released(object)
    }
    fn call_method(&mut self, rt: &mut Runtime, object: ObjId, method: &str, args: Vec<Arg>) -> Result<Vec<Arg>> {
        match &mut self.ext {
            Some(f) => f.call_method(rt, self.cx.b, self.cx.lua, object, method, args),
            None => self.cx.call_method(rt, object, method, args),
        }
    }
    fn lifecycle(&mut self, rt: &mut Runtime, node: ObjId, method: &str) -> Result<bool> {
        match &mut self.ext {
            Some(f) => f.lifecycle(rt, self.cx.b, self.cx.lua, node, method),
            None => Ok(false),
        }
    }
}

/// The runtime's view of the script engine during a host call.
pub struct Cx<'a> {
    pub lua: &'a mut Lua,
    pub b: &'a mut Binding,
}

impl Binding {
    pub fn new(lua: &mut Lua, profile: &Profile, legacy: bool) -> Result<Self> {
        let handlers = lua.new_table();
        let peers = lua.new_table();
        lua.registry.push(Value::Table(handlers));
        lua.registry.push(Value::Table(peers));
        let mut b = Binding {
            tag: profile.info.tag.clone(),
            version: profile.info.version.clone(),
            legacy,
            funcs: Vec::new(),
            tables: HashMap::new(),
            script_names: HashMap::new(),
            parents: HashMap::new(),
            handlers,
            next_handler: 0,
            peers,
            index: Value::Nil,
            newindex: Value::Nil,
            xxtea: None,
            errors: 0,
            quick: false,
            natives: HashMap::new(),
        };
        b.index = b.func(lua, Func::Index);
        b.newindex = b.func(lua, Func::NewIndex);
        b.install_classes(lua, profile)?;
        b.install_tolua(lua)?;
        if legacy {
            for c in ["Point", "Size", "Rect"] {
                if let Some(t) = b.tables.get(c) {
                    let v = Value::Table(*t);
                    methods::LEGACY_STRUCTS.with(|m| m.borrow_mut().insert(c.to_owned(), v));
                }
            }
        }
        Ok(b)
    }

    /// An empty binding on `lua` (a placeholder while a script call holds
    /// the real one, see `crate::js`).
    pub fn spare(lua: &mut Lua) -> Self {
        let handlers = lua.new_table();
        let peers = lua.new_table();
        Binding {
            tag: String::new(),
            version: Vec::new(),
            legacy: false,
            funcs: Vec::new(),
            tables: HashMap::new(),
            script_names: HashMap::new(),
            parents: HashMap::new(),
            handlers,
            next_handler: 0,
            peers,
            index: Value::Nil,
            newindex: Value::Nil,
            xxtea: None,
            errors: 0,
            quick: false,
            natives: HashMap::new(),
        }
    }

    fn func(&mut self, lua: &mut Lua, f: Func) -> Value {
        self.funcs.push(f);
        lua.host_function(self.funcs.len() as u32 - 1)
    }

    /// `module.sub.Name` tables, creating each level.
    fn module_table(lua: &mut Lua, path: &[&str]) -> Result<TableRef> {
        let mut t = lua.globals;
        for part in path {
            let v = lua.get_field(t, part)?;
            t = match v {
                Value::Table(x) => x,
                _ => {
                    let x = lua.new_table();
                    lua.set_field(t, part, Value::Table(x))?;
                    x
                }
            };
        }
        Ok(t)
    }

    fn install_classes(&mut self, lua: &mut Lua, profile: &Profile) -> Result<()> {
        let classes = profile.classes();
        for (name, def) in &classes {
            let canon = canonical(name);
            let parts: Vec<&str> = name.split('.').collect();
            let (path, leaf) = parts.split_at(parts.len() - 1);
            let module = Self::module_table(lua, path)?;
            let table = match lua.get_field(module, leaf[0])? {
                Value::Table(t) => t,
                _ => {
                    let t = lua.new_table();
                    lua.set_field(module, leaf[0], Value::Table(t))?;
                    t
                }
            };
            lua.set_field(table, "__index", self.index.clone())?;
            lua.set_field(table, "__newindex", self.newindex.clone())?;
            lua.set_field(table, ".classname", Value::str(name))?;
            for m in &def.methods {
                let f = self.func(lua, Func::Method { class: canon, name: intern(m) });
                self.natives.insert((canon, intern(m)), f.clone());
                lua.set_field(table, m, f)?;
            }
            for m in &def.statics {
                let f = self.func(lua, Func::Static { class: canon, name: intern(m) });
                self.natives.insert((canon, intern(m)), f.clone());
                lua.set_field(table, m, f)?;
            }
            self.tables.insert(canon, table);
            self.script_names.insert(canon, intern(name));
            self.parents.insert(canon, def.parents.iter().map(|p| canonical(p)).collect());
        }
        // tolua++ (0.x–2.x) gives every class metatable `__call`; a root
        // class gets one through a shared metatable.
        let call = if self.legacy { Some(self.func(lua, Func::ClassCall)) } else { None };
        let root_meta = match &call {
            Some(f) => {
                let m = lua.new_table();
                lua.set_field(m, "__call", f.clone())?;
                Some(m)
            }
            None => None,
        };
        for (name, def) in &classes {
            let canon = canonical(name);
            let t = self.tables[canon];
            if let Some(f) = &call {
                lua.set_field(t, "__call", f.clone())?;
            }
            if let Some(p) = def.parents.first().and_then(|p| self.tables.get(canonical(p))) {
                lua.table_mut(t)?.meta = Some(*p);
            } else if let Some(m) = root_meta {
                lua.table_mut(t)?.meta = Some(m);
            }
        }
        Ok(())
    }

    fn install_tolua(&mut self, lua: &mut Lua) -> Result<()> {
        let t = lua.new_table();
        for name in ["cast", "isnull", "type", "getpeer", "setpeer", "iskindof", "takeownership", "releaseownership", "inherit", "tolua_tostring", "setfield", "getfield", "getcfunction"] {
            let f = self.func(lua, Func::Tolua(intern(name)));
            lua.set_field(t, name, f)?;
        }
        lua.set_global("tolua", Value::Table(t))?;
        // `io` over the game files (read) and the writable path (write).
        let io = lua.new_table();
        for name in ["open", "close", "lines", "read", "write", "type", "output", "input"] {
            let f = self.func(lua, Func::Io(intern(name)));
            lua.set_field(io, name, f)?;
        }
        let file_meta = lua.new_table();
        let methods = lua.new_table();
        for name in ["read", "write", "lines", "close", "seek", "flush", "setvbuf"] {
            let f = self.func(lua, Func::Io(intern(&format!("file:{name}"))));
            lua.set_field(methods, name, f)?;
        }
        lua.set_field(file_meta, "__index", Value::Table(methods))?;
        lua.set_field(io, ".file", Value::Table(file_meta))?;
        lua.set_global("io", Value::Table(io))?;
        if let Value::Table(os) = lua.global("os") {
            for name in ["remove", "rename"] {
                let f = self.func(lua, Func::Io(intern(&format!("os.{name}"))));
                lua.set_field(os, name, f)?;
            }
        }
        let globals: &[&str] = if self.legacy {
            &["CCLuaLog", "CCLuaLoadChunksFromZIP", "ccp", "CCPointMake", "CCSizeMake", "CCRectMake", "ccc3", "ccc4", "ccc4f", "ccBLEND_SRC", "cclog"]
        } else {
            &["release_print"]
        };
        for name in globals {
            if !matches!(lua.global(name), Value::Nil) && *name == "cclog" {
                continue;
            }
            let f = self.func(lua, Func::Global(intern(name)));
            lua.set_global(name, f)?;
        }
        Ok(())
    }

    /// The class table for a runtime class, through its ancestors.
    pub fn class_table(&self, canon: &str, rt_parents: &dyn Fn(&str) -> Option<&'static str>) -> Option<TableRef> {
        let mut c = canon;
        for _ in 0..32 {
            if let Some(t) = self.tables.get(c) {
                return Some(*t);
            }
            c = rt_parents(c)?;
        }
        None
    }

    pub fn is_class_table(&self, t: TableRef) -> bool {
        self.tables.values().any(|x| *x == t)
    }

    pub fn has_class(&self, canon: &str) -> bool {
        self.tables.contains_key(canon)
    }
    pub fn script_name<'a>(&'a self, canon: &'a str) -> &'a str {
        self.script_names.get(canon).copied().unwrap_or(canon)
    }

    /// Whether `class` is `ancestor` or derives from it in this profile.
    pub fn derives(&self, class: &str, ancestor: &str) -> bool {
        let mut stack = vec![class];
        let mut seen = 0;
        while let Some(c) = stack.pop() {
            seen += 1;
            if c == ancestor {
                return true;
            }
            if seen > 256 {
                break;
            }
            if let Some(p) = self.parents.get(c) {
                stack.extend(p.iter().copied());
            }
        }
        false
    }

    pub fn new_handler(&mut self, lua: &mut Lua, f: Value) -> Result<u64> {
        if !matches!(f, Value::Function(_)) {
            bail!("a script handler must be a function, got {}", f.type_name());
        }
        self.next_handler += 1;
        let id = self.next_handler;
        lua.table_mut(self.handlers)?.set(&Value::Int(id as i64), f)?;
        Ok(id)
    }
    /// A Lua stand-in for foreign function `n` (see `Func::Foreign`).
    pub fn foreign_function(&mut self, lua: &mut Lua, n: u32) -> Value {
        self.func(lua, Func::Foreign(n))
    }

    /// The foreign function a handler stands for.
    pub fn foreign_handler(&self, lua: &Lua, id: u64) -> Option<u32> {
        let v = self.handler(lua, id);
        match self.funcs.get(lua.host_id(&v)? as usize)? {
            Func::Foreign(n) => Some(*n),
            _ => None,
        }
    }

    pub fn handler(&self, lua: &Lua, id: u64) -> Value {
        lua.table(self.handlers).map_or(Value::Nil, |t| t.get(&Value::Int(id as i64)))
    }
    pub fn drop_handler(&mut self, lua: &mut Lua, id: u64) {
        if let Ok(t) = lua.table_mut(self.handlers) {
            let _ = t.set(&Value::Int(id as i64), Value::Nil);
        }
    }

    fn peer(&self, lua: &Lua, obj: u32) -> Value {
        lua.table(self.peers).map_or(Value::Nil, |t| t.get(&Value::UserData(obj)))
    }
}

/// Runtime parent links of internal classes without a profile entry.
pub(crate) fn runtime_parent(c: &str) -> Option<&'static str> {
    Some(match c {
        "Scene" | "Layer" | "Sprite" | "Menu" | "MenuItem" | "Label" | "LabelTTF" | "LabelBMFont" | "LabelAtlas" | "TMXTiledMap" | "TMXLayer" | "ParticleSystem" | "SpriteBatchNode" | "DrawNode" | "ClippingNode" | "ProgressTimer" | "ParallaxNode" | "TransitionScene" => "Node",
        "LayerColor" | "LayerGradient" => "Layer",
        "MenuItemSprite" | "MenuItemLabel" | "MenuItemToggle" => "MenuItem",
        "MenuItemImage" => "MenuItemSprite",
        "MenuItemFont" => "MenuItemLabel",
        "ParticleSystemQuad" => "ParticleSystem",
        c if c.starts_with("Transition") => "TransitionScene",
        c if c.starts_with("EventListener") && c != "EventListener" => "EventListener",
        c if c.starts_with("Event") && c != "Event" => "Event",
        "Node" | "Action" | "Texture2D" | "SpriteFrame" | "Animation" | "EventListener" | "Event" | "Touch" | "Scheduler" | "EventDispatcher" | "ActionManager" => "Ref",
        "Ref" => "Object",
        _ => return None,
    })
}

impl Hosted<'_> {
    /// The script value of an object (its userdata with the class table).
    pub fn push(&mut self, lua: &mut Lua, id: ObjId) -> Value {
        if id == 0 || !self.rt.alive(id) {
            return Value::Nil;
        }
        if !lua.userdata_meta.contains_key(&id) {
            let class = self.rt.class_of(id);
            let parents = |c: &str| runtime_parent(c);
            let t = self.b.class_table(class, &parents).or_else(|| self.b.tables.get("Ref").copied()).or_else(|| self.b.tables.get("Object").copied());
            lua.set_userdata_meta(id, t);
        }
        Value::UserData(id)
    }

    pub fn to_value(&mut self, lua: &mut Lua, a: Arg) -> Result<Value> {
        Ok(match a {
            Arg::Nil => Value::Nil,
            Arg::Bool(b) => Value::Bool(b),
            Arg::Int(i) => Value::Int(i),
            Arg::Num(n) => Value::Num(n),
            Arg::Str(s) => Value::str(&s),
            Arg::Obj(o) => self.push(lua, o),
            Arg::Point(p) => methods::point_value(lua, p)?,
            Arg::Map(m) => {
                let t = lua.new_table();
                for (k, v) in m {
                    let v = self.to_value(lua, v)?;
                    lua.set_field(t, &k, v)?;
                }
                Value::Table(t)
            }
            Arg::List(l) => {
                let t = lua.new_table();
                for (i, v) in l.into_iter().enumerate() {
                    let v = self.to_value(lua, v)?;
                    lua.table_mut(t)?.set(&Value::Int(i as i64 + 1), v)?;
                }
                Value::Table(t)
            }
        })
    }
}

fn from_value(v: &Value) -> Arg {
    match v {
        Value::Nil => Arg::Nil,
        Value::Bool(b) => Arg::Bool(*b),
        Value::Int(i) => Arg::Int(*i),
        Value::Num(n) => Arg::Num(*n),
        Value::Str(s) => Arg::Str(String::from_utf8_lossy(s).into_owned()),
        Value::UserData(u) => Arg::Obj(*u),
        _ => Arg::Bool(true),
    }
}

impl Script for Cx<'_> {
    fn call(&mut self, rt: &mut Runtime, handler: u64, args: Vec<Arg>) -> Result<Vec<Arg>> {
        let f = self.b.handler(self.lua, handler);
        if matches!(f, Value::Nil) {
            return Ok(Vec::new());
        }
        let mut h = Hosted { rt, b: self.b, ext: None };
        let mut vals = Vec::with_capacity(args.len());
        for a in args {
            vals.push(h.to_value(self.lua, a)?);
        }
        match self.lua.call(&f, vals, &mut h) {
            Ok(r) => Ok(r.iter().map(from_value).collect()),
            Err(e) => {
                report(self.lua, &mut h, &e);
                Ok(Vec::new())
            }
        }
    }

    fn node_event(&mut self, rt: &mut Runtime, node: ObjId, event: &str) -> Result<()> {
        let Ok(n) = rt.node_of(node) else { return Ok(()) };
        let Some(h) = rt.ext(n)?.handler else { return Ok(()) };
        self.call(rt, h, vec![Arg::Str(event.to_owned())])?;
        Ok(())
    }

    fn call_method(&mut self, rt: &mut Runtime, object: ObjId, method: &str, args: Vec<Arg>) -> Result<Vec<Arg>> {
        let mut h = Hosted { rt, b: self.b, ext: None };
        let this = h.push(self.lua, object);
        if this.is_nil() {
            return Ok(Vec::new());
        }
        let f = match self.lua.index(&this, &Value::str(method), &mut h) {
            Ok(f @ Value::Function(_)) => f,
            Ok(_) => return Ok(Vec::new()),
            Err(e) => {
                report(self.lua, &mut h, &e);
                return Ok(Vec::new());
            }
        };
        let mut vals = vec![this];
        for a in args {
            vals.push(h.to_value(self.lua, a)?);
        }
        match self.lua.call(&f, vals, &mut h) {
            Ok(r) => Ok(r.iter().map(from_value).collect()),
            Err(e) => {
                report(self.lua, &mut h, &e);
                Ok(Vec::new())
            }
        }
    }

    fn release_handler(&mut self, handler: u64) {
        self.b.drop_handler(self.lua, handler);
    }

    fn released(&mut self, object: ObjId) {
        if let Ok(t) = self.lua.table_mut(self.b.peers) {
            let _ = t.set(&Value::UserData(object), Value::Nil);
        }
        self.lua.set_userdata_meta(object, None);
    }
}

/// `__G__TRACKBACK__(msg)` then the log, as `LuaStack::executeFunction`.
pub fn report(lua: &mut Lua, h: &mut Hosted, e: &anyhow::Error) {
    h.b.errors += 1;
    let value = crysirror_lua::error_value(e);
    let tb = lua.global("__G__TRACKBACK__");
    let text = match &value {
        Value::Str(s) => String::from_utf8_lossy(s).into_owned(),
        _ => format!("{e:#}"),
    };
    if matches!(tb, Value::Function(_)) && lua.is_idle() {
        let _ = lua.call(&tb, vec![value], h);
    }
    h.rt.note(format!("LUA ERROR: {text}"));
}

impl Host for Hosted<'_> {
    fn call(&mut self, lua: &mut Lua, id: u32, args: Vec<Value>) -> Result<Vec<Value>> {
        let f = *self.b.funcs.get(id as usize).ok_or_else(|| anyhow::anyhow!("unknown cocos2d host function {id}"))?;
        match f {
            Func::Index => self.index_event(lua, &args),
            Func::NewIndex => self.newindex_event(lua, &args),
            Func::Tolua(name) => self.tolua(lua, name, &args),
            Func::Global(name) => methods::global(self, lua, name, args),
            Func::Io(name) => self.io(lua, name, args),
            Func::Lfs(name) => self.lfs(lua, name, args),
            Func::Foreign(n) => bail!("foreign script function {n} called from Lua"),
            Func::ClassCall => {
                let class = match args.first() {
                    Some(Value::Table(t)) => self.b.tables.iter().find(|(_, x)| **x == *t).map(|(c, _)| *c),
                    _ => None,
                };
                let Some(class) = class else { bail!("attempt to call a table value") };
                methods::call(self, lua, class, "new", args[1..].to_vec(), true)
            }
            // LDoc-generated profiles (3.0–3.6) do not mark statics; a
            // call on the class table is a static call.
            Func::Method { class, name } if matches!(args.first(), Some(Value::Table(t)) if self.b.is_class_table(*t)) => methods::call(self, lua, class, name, args[1..].to_vec(), true),
            Func::Method { class, name } => methods::call(self, lua, class, name, args, false),
            Func::Static { class, name } => {
                // tolua statics are called with the class table first.
                let args = match args.first() {
                    Some(Value::Table(_)) => args[1..].to_vec(),
                    _ => args,
                };
                methods::call(self, lua, class, name, args, true)
            }
        }
    }

    fn index(&mut self, _lua: &mut Lua, object: u32, key: &Value) -> Result<Value> {
        bail!("cocos2d object {object} has no class table for {}", String::from_utf8_lossy(&key.display()))
    }

    fn print(&mut self, text: &[u8]) {
        let s = String::from_utf8_lossy(text).into_owned();
        self.rt.note(s);
    }

    fn require(&mut self, lua: &mut Lua, name: &str) -> Result<Option<Value>> {
        // cocos2dx_lua_loader: drop a .lua/.luac suffix, then dots are
        // directory separators.
        let base = name.strip_suffix(".luac").or_else(|| name.strip_suffix(".lua")).unwrap_or(name);
        let file = base.replace('.', "/");
        let path = match lua.get_field(lua.loaded, "package") {
            _ => {
                let pkg = lua.global("package");
                match pkg {
                    Value::Table(t) => lua.get_field(t, "path").ok().and_then(|v| v.as_bytes().map(|b| String::from_utf8_lossy(b).into_owned())),
                    _ => None,
                }
            }
        };
        let mut prefixes: Vec<String> = vec![String::new()];
        for p in path.unwrap_or_default().split(';') {
            let p = p.strip_prefix("./").unwrap_or(p);
            if p.is_empty() {
                continue;
            }
            // An entry without "?.lua" is used whole as a prefix.
            let pre = match p.find("?.lua") {
                Some(pos) => p[..pos].to_owned(),
                None => p.to_owned(),
            };
            if !prefixes.contains(&pre) && !pre.contains(':') && !pre.starts_with('/') && !pre.contains('?') {
                prefixes.push(pre);
            }
        }
        for pre in prefixes {
            for ext in [".luac", ".lua"] {
                let candidate = format!("{pre}{file}{ext}");
                if let Some(rel) = self.rt.files.resolve(&candidate) {
                    let bytes = self.rt.files.read_rel(&rel)?;
                    let chunk = self.load_chunk(lua, &bytes, &rel)?;
                    return Ok(Some(chunk));
                }
            }
        }
        Ok(None)
    }
}

/// The game-relative file of an `io` path: full paths from
/// `fullPathForFilename` start with '/', the writable path with
/// "/writable/".
fn io_path(rt: &mut Runtime, path: &str) -> Option<String> {
    if path.starts_with("/writable/") {
        return None;
    }
    let p = crate::files::normalize(path.trim_start_matches('/'));
    if rt.files.is_file(&p) { Some(p) } else { rt.files.resolve(path) }
}

/// A script path as a scoped location: `Ok(rel)` under the writable path,
/// `Err(rel)` in the game tree ("/" or relative paths are game paths).
fn scoped_path(path: &str) -> std::result::Result<String, String> {
    let norm = |p: &str| crate::files::normalize(p.trim_matches('/'));
    match path.strip_prefix("/writable") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => Ok(norm(rest)),
        _ => Err(norm(path)),
    }
}

impl Hosted<'_> {
    fn writable_dir_exists(&self, rel: &str) -> bool {
        let prefix = format!("{rel}/");
        rel.is_empty() || self.rt.writable_dirs.contains(rel) || self.rt.writable.keys().any(|k| k.starts_with(&prefix))
    }

    /// LuaFileSystem 1.6 (`lfs.c`, MIT) as quick-cocos2d-x registers it.
    /// The current directory is a script-side value starting at the game
    /// root; `mkdir`/`rmdir`/`touch` change only the writable path.
    fn lfs(&mut self, lua: &mut Lua, name: &str, args: Vec<Value>) -> Result<Vec<Value>> {
        let arg = |i: usize| args.get(i).and_then(Value::as_bytes).map(|b| String::from_utf8_lossy(b).into_owned());
        let fail = |msg: String| Ok(vec![Value::Nil, Value::str(&msg)]);
        let Value::Table(lfs) = lua.global("lfs") else { bail!("lfs is not a table") };
        let cwd = lua.get_field(lfs, ".cwd")?.as_bytes().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_else(|| "/".into());
        let full = |p: &str| if p.starts_with('/') { p.to_owned() } else { format!("{}/{p}", cwd.trim_end_matches('/')) };
        let kind = |h: &Hosted, p: &str| -> Option<&'static str> {
            match scoped_path(p) {
                Ok(rel) if h.rt.writable.contains_key(&rel) => Some("file"),
                Ok(rel) if h.writable_dir_exists(&rel) => Some("directory"),
                Ok(_) => None,
                Err(rel) if h.rt.files.is_file(&rel) => Some("file"),
                Err(rel) if h.rt.files.is_dir(&rel) => Some("directory"),
                Err(_) => None,
            }
        };
        match name {
            "currentdir" => Ok(vec![Value::str(&cwd)]),
            "chdir" => {
                let p = full(&arg(0).unwrap_or_default());
                if kind(self, &p) == Some("directory") {
                    lua.set_field(lfs, ".cwd", Value::str(&p))?;
                    Ok(vec![Value::Bool(true)])
                } else {
                    fail(format!("Unable to change working directory to '{p}'\nNo such file or directory\n"))
                }
            }
            "mkdir" => {
                let p = full(&arg(0).unwrap_or_default());
                match scoped_path(&p) {
                    _ if kind(self, &p).is_some() => fail("File exists".into()),
                    Ok(rel) => {
                        let parent = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
                        if !self.writable_dir_exists(&parent) {
                            return fail("No such file or directory".into());
                        }
                        self.rt.writable_dirs.insert(rel);
                        self.rt.writable_index();
                        Ok(vec![Value::Bool(true)])
                    }
                    Err(_) => fail("Permission denied".into()),
                }
            }
            "rmdir" => {
                let p = full(&arg(0).unwrap_or_default());
                match scoped_path(&p) {
                    Ok(rel) if self.rt.writable_dirs.contains(&rel) => {
                        let prefix = format!("{rel}/");
                        if self.rt.writable.keys().chain(self.rt.writable_dirs.iter()).any(|k| k.starts_with(&prefix)) {
                            return fail("Directory not empty".into());
                        }
                        self.rt.writable_remove(&rel);
                        Ok(vec![Value::Bool(true)])
                    }
                    Ok(_) => fail("No such file or directory".into()),
                    Err(_) => fail("Permission denied".into()),
                }
            }
            "attributes" | "symlinkattributes" => {
                let p = full(&arg(0).unwrap_or_default());
                let Some(mode) = kind(self, &p) else {
                    return fail(format!("cannot obtain information from file '{p}'"));
                };
                let size = match scoped_path(&p) {
                    Ok(rel) => self.rt.writable.get(&rel).map_or(0, Vec::len),
                    Err(rel) if mode == "file" => self.rt.files.read_rel(&rel).map(|b| b.len()).unwrap_or(0),
                    Err(_) => 0,
                };
                let t = lua.new_table();
                lua.set_field(t, "mode", Value::str(mode))?;
                lua.set_field(t, "size", Value::Int(size as i64))?;
                for k in ["modification", "access", "change"] {
                    lua.set_field(t, k, Value::Int(0))?;
                }
                lua.set_field(t, "permissions", Value::str(if mode == "directory" { "rwxr-xr-x" } else { "rw-r--r--" }))?;
                match arg(1) {
                    Some(field) => Ok(vec![lua.get_field(t, &field)?]),
                    None => Ok(vec![Value::Table(t)]),
                }
            }
            "touch" => {
                let p = full(&arg(0).unwrap_or_default());
                match scoped_path(&p) {
                    Ok(rel) => {
                        if !self.rt.writable.contains_key(&rel) {
                            self.rt.writable_put(&rel, Vec::new());
                        }
                        Ok(vec![Value::Bool(true)])
                    }
                    Err(_) => fail("Permission denied".into()),
                }
            }
            // `for name in lfs.dir(path)`: the iterator and its state.
            "dir" => {
                let p = full(&arg(0).unwrap_or_default());
                let mut names = vec![".".to_owned(), "..".to_owned()];
                match (scoped_path(&p), kind(self, &p)) {
                    (Ok(rel), Some("directory")) => {
                        let prefix = if rel.is_empty() { String::new() } else { format!("{rel}/") };
                        let mut found: Vec<String> = self.rt.writable.keys().chain(self.rt.writable_dirs.iter())
                            .filter_map(|k| k.strip_prefix(&prefix).map(|n| n.split('/').next().unwrap_or("").to_owned()))
                            .filter(|n| !n.is_empty())
                            .collect();
                        found.dedup();
                        names.extend(found);
                    }
                    (Err(rel), Some("directory")) => names.extend(self.rt.files.children(&rel)),
                    _ => bail!("cannot open {p}: No such file or directory"),
                }
                let state = lua.new_table();
                for (i, n) in names.iter().enumerate() {
                    lua.table_mut(state)?.set(&Value::Int(i as i64 + 1), Value::str(n))?;
                }
                lua.set_field(state, ".i", Value::Int(0))?;
                let next = self.b.func(lua, Func::Lfs("dir_next"));
                Ok(vec![next, Value::Table(state)])
            }
            "dir_next" => {
                let Some(Value::Table(state)) = args.first() else { bail!("lfs.dir iterator without state") };
                let i = lua.get_field(*state, ".i")?.as_i64().unwrap_or(0) + 1;
                lua.set_field(*state, ".i", Value::Int(i))?;
                Ok(vec![lua.table(*state)?.get_int(i)])
            }
            "lock" | "unlock" | "setmode" | "lock_dir" | "link" => Ok(vec![Value::Bool(true)]),
            other => bail!("lfs.{other} is not available to cocos2d scripts"),
        }
    }

    fn io(&mut self, lua: &mut Lua, name: &str, args: Vec<Value>) -> Result<Vec<Value>> {
        let s = |v: Option<&Value>| v.and_then(Value::as_bytes).map(|b| String::from_utf8_lossy(b).into_owned());
        let file_meta = match lua.global("io") {
            Value::Table(t) => lua.get_field(t, ".file")?,
            _ => Value::Nil,
        };
        let new_file = |lua: &mut Lua, path: &str, data: Vec<u8>, write: bool| -> Result<Value> {
            let t = lua.new_table();
            lua.set_field(t, ".path", Value::str(path))?;
            lua.set_field(t, ".data", Value::bytes(&data))?;
            lua.set_field(t, ".pos", Value::Int(0))?;
            lua.set_field(t, ".write", Value::Bool(write))?;
            if let Value::Table(m) = file_meta {
                lua.table_mut(t)?.meta = Some(m);
            }
            Ok(Value::Table(t))
        };
        match name {
            "open" => {
                let path = s(args.first()).unwrap_or_default();
                let mode = s(args.get(1)).unwrap_or_else(|| "r".into());
                if mode.contains('w') || mode.contains('a') {
                    let Some(rel) = path.strip_prefix("/writable/") else {
                        return Ok(vec![Value::Nil, Value::str(&format!("{path}: only the writable path is writable"))]);
                    };
                    let existing = if mode.contains('a') { self.rt.writable.get(rel).cloned().unwrap_or_default() } else { Vec::new() };
                    return Ok(vec![new_file(lua, &path, existing, true)?]);
                }
                if let Some(rel) = path.strip_prefix("/writable/") {
                    return Ok(match self.rt.writable.get(rel).cloned() {
                        Some(d) => vec![new_file(lua, &path, d, false)?],
                        None => vec![Value::Nil, Value::str(&format!("{path}: No such file or directory"))],
                    });
                }
                match io_path(self.rt, &path) {
                    Some(rel) => {
                        let data = self.rt.files.read_rel(&rel)?;
                        Ok(vec![new_file(lua, &path, data, false)?])
                    }
                    None => Ok(vec![Value::Nil, Value::str(&format!("{path}: No such file or directory"))]),
                }
            }
            "close" | "file:close" => {
                if let Some(Value::Table(t)) = args.first() {
                    let write = lua.get_field(*t, ".write")?.truthy();
                    let path = s(Some(&lua.get_field(*t, ".path")?)).unwrap_or_default();
                    if write && let Some(rel) = path.strip_prefix("/writable/") {
                        let data = lua.get_field(*t, ".data")?.as_bytes().map(<[u8]>::to_vec).unwrap_or_default();
                        self.rt.writable_put(rel, data);
                    }
                }
                Ok(vec![Value::Bool(true)])
            }
            // `os.remove`/`os.rename`: only the writable path changes.
            "os.remove" => {
                let path = s(args.first()).unwrap_or_default();
                match scoped_path(&path) {
                    Ok(rel) if self.rt.writable_remove(&rel) => Ok(vec![Value::Bool(true)]),
                    Ok(_) => Ok(vec![Value::Nil, Value::str(&format!("{path}: No such file or directory"))]),
                    Err(_) => Ok(vec![Value::Nil, Value::str(&format!("{path}: Permission denied"))]),
                }
            }
            "os.rename" => {
                let (from, to) = (s(args.first()).unwrap_or_default(), s(args.get(1)).unwrap_or_default());
                match (scoped_path(&from), scoped_path(&to)) {
                    (Ok(a), Ok(b)) if self.rt.writable.contains_key(&a) => {
                        let data = self.rt.writable.get(&a).cloned().unwrap_or_default();
                        self.rt.writable_remove(&a);
                        self.rt.writable_put(&b, data);
                        Ok(vec![Value::Bool(true)])
                    }
                    (Ok(_), Ok(_)) => Ok(vec![Value::Nil, Value::str(&format!("{from}: No such file or directory"))]),
                    _ => Ok(vec![Value::Nil, Value::str(&format!("{from}: Permission denied"))]),
                }
            }
            // The standard streams: output goes to the log, input is empty.
            "output" | "input" => {
                let key = if name == "output" { ".stdout" } else { ".stdin" };
                let Value::Table(io) = lua.global("io") else { bail!("io is not a table") };
                match lua.get_field(io, key)? {
                    Value::Nil => {
                        let f = new_file(lua, if name == "output" { "<stdout>" } else { "<stdin>" }, Vec::new(), name == "output")?;
                        if let Value::Table(t) = f {
                            lua.set_field(t, ".console", Value::Bool(true))?;
                        }
                        lua.set_field(io, key, f.clone())?;
                        Ok(vec![f])
                    }
                    f => Ok(vec![f]),
                }
            }
            "write" => {
                let out = self.io(lua, "output", Vec::new())?.remove(0);
                self.io(lua, "file:write", std::iter::once(out).chain(args).collect())
            }
            "read" => {
                let input = self.io(lua, "input", Vec::new())?.remove(0);
                self.io(lua, "file:read", std::iter::once(input).chain(args).collect())
            }
            // `io.lines(path)`: the file's line iterator.
            "lines" => {
                let mut opened = self.io(lua, "open", args.into_iter().take(1).collect())?;
                match opened.first() {
                    Some(Value::Table(_)) => self.io(lua, "file:lines", vec![opened.remove(0)]),
                    _ => bail!("io.lines: {}", opened.get(1).map(|v| String::from_utf8_lossy(&v.display()).into_owned()).unwrap_or_default()),
                }
            }
            "type" => Ok(vec![match args.first() {
                Some(Value::Table(t)) if !lua.get_field(*t, ".path")?.is_nil() => Value::str("file"),
                _ => Value::Nil,
            }]),
            "file:write" => {
                let Some(Value::Table(t)) = args.first() else { bail!("file:write on a non-file") };
                if lua.get_field(*t, ".console")?.truthy() {
                    let text: Vec<u8> = args[1..].iter().flat_map(Value::display).collect();
                    let text = String::from_utf8_lossy(&text);
                    let text = text.trim_end_matches('\n');
                    if !text.is_empty() {
                        self.rt.note(text.to_owned());
                    }
                    return Ok(vec![args[0].clone()]);
                }
                let mut data = lua.get_field(*t, ".data")?.as_bytes().map(<[u8]>::to_vec).unwrap_or_default();
                for v in &args[1..] {
                    data.extend(v.display());
                }
                lua.set_field(*t, ".data", Value::bytes(&data))?;
                Ok(vec![args[0].clone()])
            }
            "file:read" | "file:lines" | "file:nextline" => {
                let Some(Value::Table(t)) = args.first() else { bail!("file:read on a non-file") };
                let data = lua.get_field(*t, ".data")?.as_bytes().map(<[u8]>::to_vec).unwrap_or_default();
                let pos = lua.get_field(*t, ".pos")?.as_i64().unwrap_or(0) as usize;
                // `for l in f:lines()`: file:read is the iterator and the
                // file its state, so each step reads one line.
                if name == "file:lines" {
                    let next = self.b.func(lua, Func::Io("file:nextline"));
                    return Ok(vec![next, args[0].clone()]);
                }
                // The line iterator ignores the generic-for control value.
                let fmt = if name == "file:nextline" { "*l".into() } else { s(args.get(1)).unwrap_or_else(|| "*l".into()) };
                let rest = &data[pos.min(data.len())..];
                let (out, used) = if fmt.starts_with("*a") || fmt.starts_with('a') {
                    (Value::bytes(rest), rest.len())
                } else if let Some(n) = args.get(1).filter(|_| name != "file:nextline").and_then(Value::as_i64) {
                    let n = (n.max(0) as usize).min(rest.len());
                    (if rest.is_empty() { Value::Nil } else { Value::bytes(&rest[..n]) }, n)
                } else {
                    match rest.iter().position(|b| *b == b'\n') {
                        Some(i) => (Value::bytes(&rest[..i]), i + 1),
                        None if rest.is_empty() => (Value::Nil, 0),
                        None => (Value::bytes(rest), rest.len()),
                    }
                };
                lua.set_field(*t, ".pos", Value::Int((pos + used) as i64))?;
                Ok(vec![out])
            }
            "file:seek" | "file:flush" | "file:setvbuf" => Ok(vec![Value::Int(0)]),
            other => bail!("io.{other} is not available to cocos2d scripts"),
        }
    }

    /// `LuaStack::luaLoadBuffer`: BOM, XXTEA sign, then any chunk format.
    pub fn load_chunk(&mut self, lua: &mut Lua, bytes: &[u8], name: &str) -> Result<Value> {
        let mut data = bytes;
        let decrypted;
        if let Some((key, sign)) = &self.b.xxtea
            && !sign.is_empty()
            && data.starts_with(sign)
        {
            decrypted = xxtea::decrypt(&data[sign.len()..], key).ok_or_else(|| anyhow::anyhow!("{name}: XXTEA decryption failed"))?;
            data = &decrypted;
        }
        if data.starts_with(&[0xef, 0xbb, 0xbf]) {
            data = &data[3..];
        }
        lua.load_any(data, &format!("@{name}"))
    }

    fn index_event(&mut self, lua: &mut Lua, args: &[Value]) -> Result<Vec<Value>> {
        let (obj, key) = (args.first().cloned().unwrap_or(Value::Nil), args.get(1).cloned().unwrap_or(Value::Nil));
        let mut class = match &obj {
            Value::UserData(u) => {
                if !self.rt.alive(*u) {
                    // tolua keeps the ubox: method lookups still resolve and
                    // fail on the released object when called.
                }
                // tolua++ `class_index_event`: `lua_gettable` on the peer,
                // so the peer's own metatable (script classes) applies.
                let peer = self.b.peer(lua, *u);
                if let Value::Table(p) = peer {
                    let v = if lua.table(p)?.meta.is_some() { lua.index(&Value::Table(p), &key, self)? } else { lua.table(p)?.get(&key) };
                    if !v.is_nil() {
                        return Ok(vec![v]);
                    }
                }
                lua.userdata_meta.get(u).copied()
            }
            Value::Table(t) => lua.table(*t)?.meta,
            _ => None,
        };
        let mut depth = 0;
        while let Some(c) = class {
            let v = lua.table(c)?.get(&key);
            if !v.is_nil() {
                return Ok(vec![v]);
            }
            class = lua.table(c)?.meta;
            depth += 1;
            if depth > 64 {
                break;
            }
        }
        Ok(vec![Value::Nil])
    }

    fn newindex_event(&mut self, lua: &mut Lua, args: &[Value]) -> Result<Vec<Value>> {
        let obj = args.first().cloned().unwrap_or(Value::Nil);
        let key = args.get(1).cloned().unwrap_or(Value::Nil);
        let value = args.get(2).cloned().unwrap_or(Value::Nil);
        match obj {
            Value::UserData(u) => {
                let peer = match self.b.peer(lua, u) {
                    Value::Table(p) => p,
                    _ => {
                        let p = lua.new_table();
                        lua.table_mut(self.b.peers)?.set(&Value::UserData(u), Value::Table(p))?;
                        p
                    }
                };
                lua.table_mut(peer)?.set(&key, value)?;
            }
            Value::Table(t) => lua.table_mut(t)?.set(&key, value)?,
            other => bail!("cannot assign a field of a {}", other.type_name()),
        }
        Ok(Vec::new())
    }

    fn tolua(&mut self, lua: &mut Lua, name: &str, args: &[Value]) -> Result<Vec<Value>> {
        let a0 = args.first().cloned().unwrap_or(Value::Nil);
        Ok(match name {
            "isnull" => vec![Value::Bool(match a0 {
                Value::UserData(u) => !self.rt.alive(u),
                Value::Nil => true,
                _ => false,
            })],
            "type" => vec![Value::str(&match &a0 {
                Value::UserData(u) => {
                    let c = self.rt.class_of(*u);
                    let parents = |c: &str| runtime_parent(c);
                    let mut name = c.to_owned();
                    let mut cur = c;
                    for _ in 0..32 {
                        if self.b.has_class(cur) {
                            name = self.b.script_name(cur).to_owned();
                            break;
                        }
                        match parents(cur) {
                            Some(p) => cur = p,
                            None => break,
                        }
                    }
                    name
                }
                Value::Table(_) => "table".into(),
                other => other.type_name().into(),
            })],
            "cast" => {
                if let (Value::UserData(u), Some(Value::Str(t))) = (&a0, args.get(1)) {
                    let canon = canonical(&String::from_utf8_lossy(t));
                    if let Some(table) = self.b.tables.get(canon).copied() {
                        let current = self.rt.class_of(*u);
                        if self.b.derives(canon, current) || self.b.derives(current, canon) || !self.b.has_class(current) {
                            lua.set_userdata_meta(*u, Some(table));
                        }
                    }
                }
                vec![a0]
            }
            "iskindof" => {
                let Value::UserData(u) = a0 else { return Ok(vec![Value::Bool(false)]) };
                let want = args.get(1).and_then(Value::as_bytes).map(|b| canonical(&String::from_utf8_lossy(b))).unwrap_or("");
                let mut c = self.rt.class_of(u);
                let mut ok = false;
                for _ in 0..32 {
                    if c == want || self.b.derives(c, want) {
                        ok = true;
                        break;
                    }
                    match runtime_parent(c) {
                        Some(p) => c = p,
                        None => break,
                    }
                }
                vec![Value::Bool(ok)]
            }
            "getpeer" => match a0 {
                Value::UserData(u) => vec![self.b.peer(lua, u)],
                _ => vec![Value::Nil],
            },
            "setpeer" => {
                if let Value::UserData(u) = a0 {
                    let v = args.get(1).cloned().unwrap_or(Value::Nil);
                    lua.table_mut(self.b.peers)?.set(&Value::UserData(u), v)?;
                }
                Vec::new()
            }
            "getcfunction" => {
                // The native function under any script override, from the
                // object's (or class table's) class up its ancestors.
                let name = args.get(1).and_then(Value::as_bytes).map(|b| String::from_utf8_lossy(b).into_owned()).ok_or_else(|| anyhow::anyhow!("Invalid argument #2 to getcfunction: string expected."))?;
                let start: &'static str = match &a0 {
                    Value::UserData(u) => self.rt.class_of(*u),
                    Value::Table(t) => self.b.tables.iter().find(|(_, x)| *x == t).map(|(c, _)| *c).ok_or_else(|| anyhow::anyhow!("Invalid argument #1 to getcfunction: class or object expected."))?,
                    _ => bail!("Invalid argument #1 to getcfunction: class or object expected."),
                };
                let mut stack = vec![start];
                let mut found = Value::Nil;
                let mut seen = 0;
                while let Some(c) = stack.pop() {
                    seen += 1;
                    if seen > 256 {
                        break;
                    }
                    if let Some(f) = self.b.natives.get(&(c, intern(&name))) {
                        found = f.clone();
                        break;
                    }
                    if let Some(p) = self.b.parents.get(c) {
                        stack.extend(p.iter().rev().copied());
                    } else if let Some(p) = runtime_parent(c) {
                        stack.push(p);
                    }
                }
                vec![found]
            }
            "takeownership" | "releaseownership" | "inherit" => Vec::new(),
            "tolua_tostring" => vec![Value::str(&String::from_utf8_lossy(&a0.display()))],
            "setfield" | "getfield" => bail!("tolua.{name} is not implemented"),
            other => bail!("tolua.{other} is not implemented"),
        })
    }
}

/// A Lua runtime with the binding installed and its main script run.
pub struct LuaEngine {
    pub lua: Lua,
    pub binding: Binding,
}

impl LuaEngine {
    pub fn new(profile: &Profile, rt: &mut Runtime) -> Result<Self> {
        let mut lua = Lua::with_dialect(crysirror_lua::Dialect::LuaJit);
        let legacy = profile.info.version.first().copied().unwrap_or(0) < 3;
        let binding = Binding::new(&mut lua, profile, legacy)?;
        let mut e = LuaEngine { lua, binding };
        e.install_constants(profile, rt)?;
        Ok(e)
    }

    fn install_constants(&mut self, profile: &Profile, _rt: &mut Runtime) -> Result<()> {
        // Constants the native binding registers (tolua `cc.X` numbers);
        // script-side constant files overwrite them with the same values.
        let all: HashMap<&str, &str> = profile.constants().into_iter().collect();
        for (name, value) in profile.constants() {
            // `#define ENTER_SCENE_EVENT kCCNodeOnEnter`: follow aliases.
            let mut value = value.trim();
            for _ in 0..8 {
                match all.get(value) {
                    Some(v) => value = v.trim(),
                    None => break,
                }
            }
            let Some(v) = crysirror_lua::value::parse_number(value) else { continue };
            let parts: Vec<&str> = name.split('.').collect();
            if parts.len() < 2 {
                if !self.binding.legacy {
                    continue;
                }
                if matches!(self.lua.global(name), Value::Nil) {
                    self.lua.set_global(name, v)?;
                }
                continue;
            }
            let (path, leaf) = parts.split_at(parts.len() - 1);
            let t = Binding::module_table(&mut self.lua, path)?;
            if matches!(self.lua.get_field(t, leaf[0])?, Value::Nil) {
                self.lua.set_field(t, leaf[0], v)?;
            }
        }
        Ok(())
    }

    /// The quick-cocos2d-x community `extendNode` functions on `cc.Node`
    /// and `cc.LuaLoadChunksFromZIP`.
    pub fn enable_quick(&mut self) -> Result<()> {
        self.binding.quick = true;
        let Some(node) = self.binding.tables.get("Node").copied() else { return Ok(()) };
        for name in ["isTouchEnabled", "setTouchEnabled", "isTouchSwallowEnabled", "setTouchSwallowEnabled", "isTouchCaptureEnabled", "setTouchCaptureEnabled", "setTouchMode", "getTouchMode", "removeTouchEvent", "getCascadeBoundingBox"] {
            let f = self.binding.func(&mut self.lua, Func::Method { class: "Node", name: intern(name) });
            self.binding.natives.insert(("Node", intern(name)), f.clone());
            self.lua.set_field(node, name, f)?;
        }
        if let Some(cc) = match self.lua.global("cc") { Value::Table(t) => Some(t), _ => None } {
            let f = self.binding.func(&mut self.lua, Func::Global("LuaLoadChunksFromZIP"));
            self.lua.set_field(cc, "LuaLoadChunksFromZIP", f)?;
        }
        // `luaopen_lua_extensions`: quick registers lua-cjson's safe variant
        // as "cjson".
        if let Value::Table(pkg) = self.lua.global("package")
            && let Value::Table(loaded) = self.lua.get_field(pkg, "loaded")?
        {
            let cjson = crysirror_lua::cjson::module(&mut self.lua, true)?;
            self.lua.set_field(loaded, "cjson", cjson)?;
            let lfs = self.lua.new_table();
            for name in ["currentdir", "chdir", "mkdir", "rmdir", "attributes", "symlinkattributes", "touch", "dir", "lock", "unlock", "setmode", "lock_dir", "link"] {
                let f = self.binding.func(&mut self.lua, Func::Lfs(intern(name)));
                self.lua.set_field(lfs, name, f)?;
            }
            self.lua.set_field(lfs, "_VERSION", Value::str("LuaFileSystem 1.6.2"))?;
            // luaopen_lfs also sets the global.
            self.lua.set_global("lfs", Value::Table(lfs))?;
            self.lua.set_field(loaded, "lfs", Value::Table(lfs))?;
        }
        Ok(())
    }

    /// `LuaEngine::init`: 3.0–3.2 run the deprecation shims (and through
    /// them `Cocos2dConstants.lua`) before any game script.
    pub fn init_scripts(&mut self, rt: &mut Runtime) -> Result<()> {
        let v = &self.binding.version;
        let (major, minor) = (v.first().copied().unwrap_or(0), v.get(1).copied().unwrap_or(0));
        if major == 3 && minor < 3 {
            for f in ["DeprecatedEnum.lua", "DeprecatedClass.lua", "Deprecated.lua"] {
                if rt.files.resolve(f).is_some() {
                    self.run_file(rt, f)?;
                } else {
                    rt.note(format!("LuaEngine::init: {f} is not in the game's search paths"));
                }
            }
        }
        Ok(())
    }

    /// `LuaStack::addSearchPath`: `"<path>/?.lua;"` in front of `package.path`.
    pub fn add_search_path(&mut self, path: &str) -> Result<()> {
        let Value::Table(pkg) = self.lua.global("package") else { anyhow::bail!("package is not a table") };
        let cur = self.lua.get_field(pkg, "path")?.as_bytes().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        self.lua.set_field(pkg, "path", Value::str(&format!("{path}/?.lua;{cur}")))
    }

    /// `LuaEngine::executeScriptFile`.
    pub fn run_file(&mut self, rt: &mut Runtime, path: &str) -> Result<()> {
        let rel = rt.files.resolve(path).ok_or_else(|| anyhow::anyhow!("cocos2d entry script not found: {path}"))?;
        let bytes = rt.files.read_rel(&rel)?;
        let mut h = Hosted { rt, b: &mut self.binding, ext: None };
        let chunk = h.load_chunk(&mut self.lua, &bytes, &rel)?;
        if let Err(e) = self.lua.call(&chunk, Vec::new(), &mut h) {
            report(&mut self.lua, &mut h, &e);
        }
        Ok(())
    }

    pub fn cx(&mut self) -> Cx<'_> {
        Cx { lua: &mut self.lua, b: &mut self.binding }
    }

    /// Lua collection when enough was allocated since the last one.
    pub fn maybe_collect(&mut self) {
        if self.lua.allocations() > 200_000 && self.lua.is_idle() {
            self.lua.collect(&[]);
        }
    }
}

pub type Strings = BTreeMap<String, String>;
