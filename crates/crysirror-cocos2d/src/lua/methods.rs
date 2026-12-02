// SPDX-License-Identifier: MPL-2.0
//! Lua method and static implementations: each converts the tolua
//! arguments of the upstream registration (overloads by count and type,
//! as the generated `lua_cocos2dx_*` functions check them) and calls the
//! runtime. Names are matched per binding-neutral class; 2.x names that
//! differ from 3.x map onto the same operation.
use super::{Cx, Hosted};
use crate::action::{Action, FadeMode, Kind};
use crate::math::{Rect, Size, Vec2};
use crate::node::{Color3B, NodeId};
use crate::rt::events::{self, ItemKind, Kind as LKind, MenuItem};
use crate::rt::label::{Label, Source};
use crate::rt::sprite::Sprite;
use crate::rt::transition::{self, Effect};
use crate::rt::{Arg, Content, Obj, ObjId, director};
use crate::tween::Ease;
use anyhow::{Context, Result, bail};
use crysirror_lua::{Lua, Value};

macro_rules! cx {
    ($h:ident, $lua:ident) => {
        &mut super::ScriptOf { ext: $h.ext.as_mut().map(|e| &mut **e as &mut dyn super::Foreign), cx: Cx { lua: $lua, b: &mut *$h.b } }
    };
}

pub struct A<'a>(pub &'a [Value]);

impl A<'_> {
    pub fn n(&self) -> usize {
        let mut n = self.0.len();
        while n > 0 && self.0[n - 1].is_nil() {
            n -= 1;
        }
        n
    }
    pub fn get(&self, i: usize) -> &Value {
        self.0.get(i).unwrap_or(&Value::Nil)
    }
    pub fn is_num(&self, i: usize) -> bool {
        matches!(self.get(i), Value::Int(_) | Value::Num(_))
    }
    pub fn is_str(&self, i: usize) -> bool {
        matches!(self.get(i), Value::Str(_))
    }
    pub fn is_table(&self, i: usize) -> bool {
        matches!(self.get(i), Value::Table(_))
    }
    pub fn is_obj(&self, i: usize) -> bool {
        matches!(self.get(i), Value::UserData(_))
    }
    pub fn is_fn(&self, i: usize) -> bool {
        matches!(self.get(i), Value::Function(_))
    }
    pub fn f64(&self, i: usize) -> Result<f64> {
        match self.get(i) {
            Value::Int(v) => Ok(*v as f64),
            Value::Num(v) => Ok(*v),
            Value::Str(s) => String::from_utf8_lossy(s).trim().parse().with_context(|| format!("argument #{} is not a number", i + 1)),
            other => bail!("argument #{} expected a number, got {}", i + 1, other.type_name()),
        }
    }
    pub fn f32(&self, i: usize) -> Result<f32> {
        Ok(self.f64(i)? as f32)
    }
    pub fn f32_or(&self, i: usize, d: f32) -> f32 {
        if self.get(i).is_nil() { d } else { self.f32(i).unwrap_or(d) }
    }
    pub fn i64(&self, i: usize) -> Result<i64> {
        Ok(self.f64(i)? as i64)
    }
    pub fn i64_or(&self, i: usize, d: i64) -> i64 {
        if self.get(i).is_nil() { d } else { self.i64(i).unwrap_or(d) }
    }
    pub fn bool_or(&self, i: usize, d: bool) -> bool {
        match self.get(i) {
            Value::Nil => d,
            Value::Bool(b) => *b,
            Value::Int(v) => *v != 0,
            Value::Num(v) => *v != 0.,
            _ => true,
        }
    }
    pub fn str(&self, i: usize) -> Result<String> {
        match self.get(i) {
            Value::Str(s) => Ok(String::from_utf8_lossy(s).into_owned()),
            Value::Int(v) => Ok(v.to_string()),
            Value::Num(v) => Ok(crysirror_lua::value::format_float_51(*v)),
            other => bail!("argument #{} expected a string, got {}", i + 1, other.type_name()),
        }
    }
    pub fn str_or(&self, i: usize, d: &str) -> String {
        if self.get(i).is_nil() { d.to_owned() } else { self.str(i).unwrap_or_else(|_| d.to_owned()) }
    }
    pub fn obj(&self, i: usize) -> Result<ObjId> {
        match self.get(i) {
            Value::UserData(u) => Ok(*u),
            other => bail!("argument #{} expected a cocos2d object, got {}", i + 1, other.type_name()),
        }
    }
}

fn field(lua: &Lua, v: &Value, k: &str) -> Value {
    match v {
        Value::Table(t) => lua.table(*t).map_or(Value::Nil, |t| t.get_str(k)),
        _ => Value::Nil,
    }
}
fn fnum(lua: &Lua, v: &Value, k: &str) -> f32 {
    field(lua, v, k).as_f64().unwrap_or(0.) as f32
}

pub fn point(lua: &Lua, v: &Value) -> Result<Vec2> {
    anyhow::ensure!(matches!(v, Value::Table(_)), "expected a point table, got {}", v.type_name());
    Ok(Vec2::new(fnum(lua, v, "x"), fnum(lua, v, "y")))
}
pub fn size(lua: &Lua, v: &Value) -> Result<Size> {
    anyhow::ensure!(matches!(v, Value::Table(_)), "expected a size table, got {}", v.type_name());
    Ok(Size::new(fnum(lua, v, "width"), fnum(lua, v, "height")))
}
pub fn rect(lua: &Lua, v: &Value) -> Result<Rect> {
    anyhow::ensure!(matches!(v, Value::Table(_)), "expected a rect table, got {}", v.type_name());
    let (x, y) = (fnum(lua, v, "x"), fnum(lua, v, "y"));
    // 2.x rects carry origin/size tables.
    if let (o @ Value::Table(_), s @ Value::Table(_)) = (field(lua, v, "origin"), field(lua, v, "size")) {
        return Ok(Rect::new(fnum(lua, &o, "x"), fnum(lua, &o, "y"), fnum(lua, &s, "width"), fnum(lua, &s, "height")));
    }
    Ok(Rect::new(x, y, fnum(lua, v, "width"), fnum(lua, v, "height")))
}
pub fn color(lua: &Lua, v: &Value) -> Result<[u8; 4]> {
    anyhow::ensure!(matches!(v, Value::Table(_)), "expected a colour table, got {}", v.type_name());
    let a = field(lua, v, "a");
    let mut c = [fnum(lua, v, "r"), fnum(lua, v, "g"), fnum(lua, v, "b"), a.as_f64().map_or(255., |a| a as f32)];
    // Color4F tables hold 0-1 floats.
    if c.iter().all(|x| *x <= 1.) && c.iter().any(|x| x.fract() != 0.) {
        c = c.map(|x| x * 255.);
    }
    Ok(c.map(|x| x.clamp(0., 255.) as u8))
}
/// `Color4F` arguments (0–1 components).
pub fn color4f(lua: &Lua, v: &Value) -> Result<[u8; 4]> {
    anyhow::ensure!(matches!(v, Value::Table(_)), "expected a Color4F table, got {}", v.type_name());
    let a = field(lua, v, "a");
    let c = [fnum(lua, v, "r"), fnum(lua, v, "g"), fnum(lua, v, "b"), a.as_f64().map_or(1., |a| a as f32)];
    Ok(c.map(|x| (x.clamp(0., 1.) * 255.).round() as u8))
}
fn c3b(c: [u8; 4]) -> Color3B {
    Color3B { r: c[0], g: c[1], b: c[2] }
}

fn table(lua: &mut Lua, pairs: &[(&str, Value)]) -> Result<Value> {
    let t = lua.new_table();
    for (k, v) in pairs {
        lua.set_field(t, k, v.clone())?;
    }
    Ok(Value::Table(t))
}
/// 2.x structs are tolua++ value objects with methods (`CCRect:containsPoint`):
/// tables carrying their class table as metatable.
fn with_class(lua: &mut Lua, v: Value, class: &str) -> Value {
    if let Value::Table(t) = v
        && let Some(Value::Table(c)) = LEGACY_STRUCTS.with(|m| m.borrow().get(class).cloned())
        && let Ok(t) = lua.table_mut(t)
    {
        t.meta = Some(c);
    }
    v
}

thread_local! {
    /// Class tables of `CCPoint`/`CCSize`/`CCRect` in a legacy binding.
    pub static LEGACY_STRUCTS: std::cell::RefCell<std::collections::BTreeMap<String, Value>> = Default::default();
}

pub fn point_value(lua: &mut Lua, p: Vec2) -> Result<Value> {
    let v = table(lua, &[("x", Value::Num(p.x.into())), ("y", Value::Num(p.y.into()))])?;
    Ok(with_class(lua, v, "Point"))
}
fn size_value(lua: &mut Lua, s: Size) -> Result<Value> {
    let v = table(lua, &[("width", Value::Num(s.width.into())), ("height", Value::Num(s.height.into()))])?;
    Ok(with_class(lua, v, "Size"))
}
fn rect_value(lua: &mut Lua, r: Rect) -> Result<Value> {
    let origin = point_value(lua, r.origin)?;
    let sz = size_value(lua, r.size)?;
    let v = table(lua, &[("x", Value::Num(r.origin.x.into())), ("y", Value::Num(r.origin.y.into())), ("width", Value::Num(r.size.width.into())), ("height", Value::Num(r.size.height.into())), ("origin", origin), ("size", sz)])?;
    Ok(with_class(lua, v, "Rect"))
}

/// Methods of 2.x value objects (`CCPoint`, `CCSize`, `CCRect`).
fn value_method(_h: &mut Hosted, lua: &mut Lua, class: &str, name: &str, args: &[Value]) -> Result<Option<Vec<Value>>> {
    let a = A(args);
    let this = a.get(0).clone();
    Ok(Some(match (class, name) {
        ("Rect", "containsPoint") => vec![Value::Bool(rect(lua, &this)?.contains_point(point(lua, a.get(1))?))],
        ("Rect", "intersectsRect") => vec![Value::Bool(rect(lua, &this)?.intersects(&rect(lua, a.get(1))?))],
        ("Rect", "getMinX") => vec![num(rect(lua, &this)?.min_x())],
        ("Rect", "getMaxX") => vec![num(rect(lua, &this)?.max_x())],
        ("Rect", "getMinY") => vec![num(rect(lua, &this)?.min_y())],
        ("Rect", "getMaxY") => vec![num(rect(lua, &this)?.max_y())],
        ("Rect", "getMidX") => {
            let r = rect(lua, &this)?;
            vec![num(r.origin.x + r.size.width / 2.)]
        }
        ("Rect", "getMidY") => {
            let r = rect(lua, &this)?;
            vec![num(r.origin.y + r.size.height / 2.)]
        }
        ("Rect", "equals") => vec![Value::Bool(rect(lua, &this)? == rect(lua, a.get(1))?)],
        ("Point", "equals") => vec![Value::Bool(point(lua, &this)? == point(lua, a.get(1))?)],
        ("Point", "getDistance") => vec![num(point(lua, &this)?.distance(point(lua, a.get(1))?))],
        ("Point", "getLength") => vec![num(point(lua, &this)?.length())],
        ("Point", "getX") => vec![num(point(lua, &this)?.x)],
        ("Point", "getY") => vec![num(point(lua, &this)?.y)],
        ("Size", "equals") => vec![Value::Bool(size(lua, &this)? == size(lua, a.get(1))?)],
        _ => bail!("method called on a table value"),
    }))
}
fn color_value(lua: &mut Lua, c: Color3B, a: Option<u8>) -> Result<Value> {
    let mut f = vec![("r", Value::Int(c.r.into())), ("g", Value::Int(c.g.into())), ("b", Value::Int(c.b.into()))];
    if let Some(a) = a {
        f.push(("a", Value::Int(a.into())));
    }
    table(lua, &f)
}
fn num(v: f32) -> Value {
    Value::Num(f64::from(v))
}
fn list(lua: &mut Lua, vals: Vec<Value>) -> Result<Value> {
    let t = lua.new_table();
    for (i, v) in vals.into_iter().enumerate() {
        lua.table_mut(t)?.set(&Value::Int(i as i64 + 1), v)?;
    }
    Ok(Value::Table(t))
}
fn array(lua: &Lua, v: &Value) -> Vec<Value> {
    let Value::Table(t) = v else { return Vec::new() };
    let Ok(t) = lua.table(*t) else { return Vec::new() };
    (1..=t.len()).map(|i| t.get_int(i)).collect()
}

/// Global functions of the binding (2.x helpers and `release_print`).
pub fn global(h: &mut Hosted, lua: &mut Lua, name: &str, args: Vec<Value>) -> Result<Vec<Value>> {
    let a = A(&args);
    Ok(match name {
        "ccp" | "CCPointMake" => vec![point_value(lua, Vec2::new(a.f32_or(0, 0.), a.f32_or(1, 0.)))?],
        "CCSizeMake" => vec![size_value(lua, Size::new(a.f32_or(0, 0.), a.f32_or(1, 0.)))?],
        "CCRectMake" => vec![rect_value(lua, Rect::new(a.f32_or(0, 0.), a.f32_or(1, 0.), a.f32_or(2, 0.), a.f32_or(3, 0.)))?],
        "ccc3" => vec![color_value(lua, Color3B { r: a.i64_or(0, 0) as u8, g: a.i64_or(1, 0) as u8, b: a.i64_or(2, 0) as u8 }, None)?],
        "ccc4" => vec![color_value(lua, Color3B { r: a.i64_or(0, 0) as u8, g: a.i64_or(1, 0) as u8, b: a.i64_or(2, 0) as u8 }, Some(a.i64_or(3, 255) as u8))?],
        "ccc4f" => vec![table(lua, &[("r", num(a.f32_or(0, 0.))), ("g", num(a.f32_or(1, 0.))), ("b", num(a.f32_or(2, 0.))), ("a", num(a.f32_or(3, 1.)))])?],
        "CCLuaLog" | "release_print" | "cclog" => {
            let parts: Vec<String> = args.iter().map(|v| String::from_utf8_lossy(&v.display()).into_owned()).collect();
            h.rt.note(parts.join("\t"));
            Vec::new()
        }
        "LuaLoadChunksFromZIP" | "CCLuaLoadChunksFromZIP" => vec![Value::Bool(load_chunks_from_zip(h, lua, &a.str(0)?)?)],
        other => bail!("cocos2d Lua global {other} is not implemented"),
    })
}

/// `LuaStack::luaLoadChunksFromZIP`: the archive (XXTEA-signed as a whole
/// or not) is read in directory order; each member, without a `.lua`/`.luac`
/// suffix and with separators as dots, becomes `package.preload[name]`.
/// A missing or invalid archive answers false; a member that fails to load
/// is skipped like upstream's non-zero `luaLoadBuffer`, but reported.
fn load_chunks_from_zip(h: &mut Hosted, lua: &mut Lua, path: &str) -> Result<bool> {
    const MEMBER_LIMIT: usize = 64 << 20;
    let Some(rel) = h.rt.files.resolve(path.strip_prefix('/').unwrap_or(path)) else {
        h.rt.note(format!("lua_loadChunksFromZIP() - not found or invalid zip file: {path}"));
        return Ok(false);
    };
    let mut bytes = h.rt.files.read_rel(&rel)?;
    if let Some((key, sign)) = &h.b.xxtea
        && !sign.is_empty()
        && bytes.starts_with(sign)
    {
        bytes = super::xxtea::decrypt(&bytes[sign.len()..], key).with_context(|| format!("{rel}: XXTEA decryption failed"))?;
    }
    let zip = match crysirror_resource::zip::Archive::parse(&bytes) {
        Ok(z) => z,
        Err(e) => {
            h.rt.note(format!("lua_loadChunksFromZIP() - not found or invalid zip file: {rel} ({e:#})"));
            return Ok(false);
        }
    };
    let preload = match lua.global("package") {
        Value::Table(p) => match lua.get_field(p, "preload")? {
            Value::Table(t) => t,
            _ => bail!("package.preload is not a table"),
        },
        _ => bail!("package is not a table"),
    };
    let mut count = 0;
    for entry in zip.entries().iter().filter(|e| e.size > 0) {
        let data = zip.read(entry, MEMBER_LIMIT)?;
        let mut name = entry.name.as_str();
        if let Some(pos) = name.rfind('.')
            && matches!(&name[pos..], ".lua" | ".luac")
        {
            name = &name[..pos];
        }
        let name = name.replace(['/', '\\'], ".");
        match h.load_chunk(lua, &data, &name) {
            Ok(chunk) => {
                lua.set_field(preload, &name, chunk)?;
                count += 1;
            }
            Err(e) => h.rt.warn_once(format!("{rel}: chunk {name} does not load: {e:#}")),
        }
    }
    h.rt.note(format!("lua_loadChunksFromZIP() - loaded chunks count: {count}"));
    Ok(true)
}

/// As `call`, answering `None` when the method layer has no
/// implementation (for bindings with their own fallbacks).
pub fn try_call(h: &mut Hosted, lua: &mut Lua, class: &'static str, name: &'static str, args: &[Value], is_static: bool) -> Result<Option<Vec<Value>>> {
    let result = if is_static { statics(h, lua, class, name, args) } else { method(h, lua, class, name, args) };
    result.map_err(|e| e.context(format!("{}.{}", h.b.script_name(class), name)))
}

pub fn call(h: &mut Hosted, lua: &mut Lua, class: &'static str, name: &'static str, args: Vec<Value>, is_static: bool) -> Result<Vec<Value>> {
    let result = if is_static { statics(h, lua, class, name, &args) } else { method(h, lua, class, name, &args) };
    match result {
        Ok(Some(v)) => Ok(v),
        Ok(None) => bail!("cocos2d Lua binding {}{}{} is not implemented", h.b.script_name(class), if is_static { ":" } else { ":" }, name),
        Err(e) => Err(e.context(format!("{}:{}", h.b.script_name(class), name))),
    }
}

fn new_node(h: &mut Hosted, class: &'static str, content: Content) -> (ObjId, NodeId) {
    h.rt.new_node(class, content)
}

fn layer_defaults(h: &mut Hosted, n: NodeId) -> Result<()> {
    transition::scene_defaults(h.rt, n)
}

fn new_sprite(h: &mut Hosted, class: &'static str) -> Result<(ObjId, NodeId)> {
    let (o, n) = new_node(h, class, Content::Sprite(Sprite::default()));
    h.rt.graph.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
    Ok((o, n))
}

fn sprite_from_file(h: &mut Hosted, class: &'static str, file: &str, rect: Option<Rect>) -> Result<ObjId> {
    // A '#'-prefixed name is a sprite frame (2.x/3.x `Sprite::create`).
    if let Some(frame) = file.strip_prefix('#') {
        return sprite_from_frame_name(h, class, frame);
    }
    let tex = h.rt.add_image(file)?;
    let (o, n) = new_sprite(h, class)?;
    h.rt.sprite_set_texture(n, tex, rect)?;
    Ok(o)
}

fn sprite_from_frame_name(h: &mut Hosted, class: &'static str, name: &str) -> Result<ObjId> {
    let frame = h.rt.frame_by_name(name).with_context(|| format!("Invalid spriteFrameName: {name}"))?;
    let (o, n) = new_sprite(h, class)?;
    crate::rt::sprite::set_frame(h.rt, n, frame)?;
    Ok(o)
}

fn action(h: &mut Hosted, class: &'static str, a: Action) -> ObjId {
    h.rt.new_object(class, Obj::Action(Box::new(a)))
}
fn action_of(h: &Hosted, v: &Value) -> Result<Action> {
    let Value::UserData(id) = v else { bail!("expected an action, got {}", v.type_name()) };
    match &h.rt.object(*id)?.obj {
        Obj::Action(a) => {
            let mut a = (**a).clone();
            a.id = 0;
            Ok(a)
        }
        _ => bail!("{} is not an action", h.rt.class_of(*id)),
    }
}
fn actions_of(h: &Hosted, lua: &Lua, args: &[Value]) -> Result<Vec<Action>> {
    let items: Vec<Value> = if let [Value::Table(_)] = args { array(lua, &args[0]) } else { args.iter().filter(|v| !v.is_nil()).cloned().collect() };
    items.iter().map(|v| action_of(h, v)).collect()
}

fn ease_of(name: &str, a: &A) -> Option<Ease> {
    Some(match name {
        "EaseIn" => Ease::RateIn(a.f32_or(1, 1.)),
        "EaseOut" => Ease::RateOut(a.f32_or(1, 1.)),
        "EaseInOut" => Ease::RateInOut(a.f32_or(1, 1.)),
        "EaseSineIn" => Ease::SineIn,
        "EaseSineOut" => Ease::SineOut,
        "EaseSineInOut" => Ease::SineInOut,
        "EaseExponentialIn" => Ease::ExpoIn,
        "EaseExponentialOut" => Ease::ExpoOut,
        "EaseExponentialInOut" => Ease::ExpoInOut,
        "EaseBackIn" => Ease::BackIn,
        "EaseBackOut" => Ease::BackOut,
        "EaseBackInOut" => Ease::BackInOut,
        "EaseBounceIn" => Ease::BounceIn,
        "EaseBounceOut" => Ease::BounceOut,
        "EaseBounceInOut" => Ease::BounceInOut,
        "EaseElasticIn" => Ease::ElasticIn(a.f32_or(1, 0.3)),
        "EaseElasticOut" => Ease::ElasticOut(a.f32_or(1, 0.3)),
        "EaseElasticInOut" => Ease::ElasticInOut(a.f32_or(1, 0.3)),
        "EaseQuadraticActionIn" => Ease::QuadraticIn,
        "EaseQuadraticActionOut" => Ease::QuadraticOut,
        "EaseQuadraticActionInOut" => Ease::QuadraticInOut,
        "EaseQuarticActionIn" => Ease::QuartIn,
        "EaseQuarticActionOut" => Ease::QuartOut,
        "EaseQuarticActionInOut" => Ease::QuartInOut,
        "EaseQuinticActionIn" => Ease::QuintIn,
        "EaseQuinticActionOut" => Ease::QuintOut,
        "EaseQuinticActionInOut" => Ease::QuintInOut,
        "EaseCircleActionIn" => Ease::CircIn,
        "EaseCircleActionOut" => Ease::CircOut,
        "EaseCircleActionInOut" => Ease::CircInOut,
        "EaseCubicActionIn" => Ease::CubicIn,
        "EaseCubicActionOut" => Ease::CubicOut,
        "EaseCubicActionInOut" => Ease::CubicInOut,
        "EaseBezierAction" => Ease::Bezier([0., 0., 1., 1.]),
        _ => return None,
    })
}

fn transition_effect(class: &str, a: &A, lua: &Lua) -> Option<Effect> {
    Some(match class {
        "TransitionScene" => Effect::None,
        "TransitionFade" => Effect::Fade(if a.is_table(2) { let c = color(lua, a.get(2)).ok()?; [c[0], c[1], c[2]] } else { [0, 0, 0] }),
        "TransitionCrossFade" => Effect::CrossFade,
        "TransitionMoveInL" => Effect::MoveIn(0),
        "TransitionMoveInR" => Effect::MoveIn(1),
        "TransitionMoveInT" => Effect::MoveIn(2),
        "TransitionMoveInB" => Effect::MoveIn(3),
        "TransitionSlideInL" => Effect::SlideIn(0),
        "TransitionSlideInR" => Effect::SlideIn(1),
        "TransitionSlideInT" => Effect::SlideIn(2),
        "TransitionSlideInB" => Effect::SlideIn(3),
        "TransitionShrinkGrow" => Effect::ShrinkGrow,
        "TransitionRotoZoom" => Effect::RotoZoom,
        "TransitionJumpZoom" => Effect::JumpZoom,
        c if c.starts_with("Transition") => Effect::Approximate,
        _ => return None,
    })
}

fn label_node(h: &mut Hosted, class: &'static str, label: Label) -> Result<(ObjId, NodeId)> {
    let (o, n) = new_node(h, class, Content::Label(Box::new(label)));
    h.rt.graph.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
    h.rt.layout_label(n)?;
    Ok((o, n))
}

fn menu_item(h: &mut Hosted, class: &'static str, item: MenuItem) -> Result<(ObjId, NodeId)> {
    let (o, n) = new_node(h, class, Content::MenuItem(Box::new(item)));
    h.rt.graph.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
    h.rt.graph.set_cascade_color(n, true)?;
    h.rt.graph.set_cascade_opacity(n, true)?;
    Ok((o, n))
}

fn set_item_image(h: &mut Hosted, item: NodeId, slot: usize, image: Option<NodeId>) -> Result<()> {
    let old = h.rt.item(item)?.images[slot];
    // MenuItemSprite::setSelectedImage/setDisabledImage ignore the normal image.
    if old == image || (slot > 0 && image.is_some() && image == h.rt.item(item)?.images[0]) {
        return Ok(());
    }
    if let Some(img) = image {
        h.rt.graph.attach(item, img, 0, Some(0x0c0c_0000 + slot as i32), None)?;
        if h.rt.graph.get(item)?.running {
            h.rt.graph.set_running(img, true)?;
        }
        h.rt.graph.set_anchor_point(img, Vec2::ZERO)?;
    }
    if let Some(o) = old.filter(|o| h.rt.graph.contains(*o)) {
        h.rt.graph.detach(o)?;
    }
    h.rt.item_mut(item)?.images[slot] = image;
    if slot == 0
        && let Some(img) = image
    {
        let s = h.rt.graph.get(img)?.content_size();
        h.rt.graph.set_content_size(item, s)?;
    }
    h.rt.update_item_images(item)
}

fn sprite_item(h: &mut Hosted, lua: &mut Lua, class: &'static str, images: [Option<NodeId>; 3], handler: Option<&Value>) -> Result<ObjId> {
    let (o, n) = menu_item(h, class, MenuItem { kind: ItemKind::Sprite, ..Default::default() })?;
    for (i, img) in images.into_iter().enumerate() {
        set_item_image(h, n, i, img)?;
    }
    if let Some(f @ Value::Function(_)) = handler {
        let id = h.b.new_handler(lua, f.clone())?;
        h.rt.item_mut(n)?.handler = Some(id);
    }
    Ok(o)
}

/// A menu item's callback given at creation (the first function argument).
fn item_callback(h: &mut Hosted, lua: &mut Lua, o: ObjId, args: &[Value]) -> Result<()> {
    if let Some(f) = args.iter().find(|v| matches!(v, Value::Function(_))) {
        let n = h.rt.node_of(o)?;
        let id = h.b.new_handler(lua, f.clone())?;
        if let Some(old) = h.rt.item_mut(n)?.handler.replace(id) {
            h.b.drop_handler(lua, old);
        }
    }
    Ok(())
}

fn label_item(h: &mut Hosted, class: &'static str, label: NodeId) -> Result<ObjId> {
    let (o, n) = menu_item(h, class, MenuItem { kind: ItemKind::Label, label: Some(label), ..Default::default() })?;
    h.rt.graph.attach(n, label, 0, None, None)?;
    h.rt.graph.set_anchor_point(label, Vec2::ZERO)?;
    let s = h.rt.graph.get(label)?.content_size();
    h.rt.graph.set_content_size(n, s)?;
    Ok(o)
}

fn new_menu(h: &mut Hosted, lua: &mut Lua, class: &'static str, items: Vec<Value>) -> Result<ObjId> {
    let (o, n) = new_node(h, class, Content::Menu(events::Menu { enabled: true, ..Default::default() }));
    layer_defaults(h, n)?;
    let win = h.rt.director.win_size();
    h.rt.graph.set_position(n, Vec2::new(win.width / 2., win.height / 2.))?;
    h.rt.graph.set_cascade_color(n, true)?;
    h.rt.graph.set_cascade_opacity(n, true)?;
    h.rt.menu_listener(n)?;
    for (z, v) in items.iter().enumerate() {
        if let Value::UserData(id) = v {
            let c = h.rt.node_of(*id)?;
            h.rt.add_child(cx!(h, lua), n, c, Some(z as i32), None, None)?;
        }
    }
    Ok(o)
}

fn statics(h: &mut Hosted, lua: &mut Lua, class: &'static str, name: &str, args: &[Value]) -> Result<Option<Vec<Value>>> {
    let a = A(args);
    let ret = |h: &mut Hosted, lua: &mut Lua, o: ObjId| -> Result<Option<Vec<Value>>> { Ok(Some(vec![h.push(lua, o)])) };
    // Singletons.
    if name == "getInstance" || (name.starts_with("shared") && name.len() > 6 && name != "sharedSpriteFrameCacheWithFile") {
        let o = h.rt.singleton(class);
        return ret(h, lua, o);
    }
    // tolua++ value types (0.x–2.x): `CCPoint(x, y)`, `ccColor3B:new()`, ….
    match (class, name) {
        ("Point", "new") => {
            let p = if a.n() == 1 { point(lua, a.get(0))? } else { Vec2::new(a.f32_or(0, 0.), a.f32_or(1, 0.)) };
            return Ok(Some(vec![point_value(lua, p)?]));
        }
        ("Size", "new") => {
            let s = if a.n() == 1 { size(lua, a.get(0))? } else { Size::new(a.f32_or(0, 0.), a.f32_or(1, 0.)) };
            return Ok(Some(vec![size_value(lua, s)?]));
        }
        ("Rect", "new") => {
            let r = if a.n() == 1 { rect(lua, a.get(0))? } else { Rect::new(a.f32_or(0, 0.), a.f32_or(1, 0.), a.f32_or(2, 0.), a.f32_or(3, 0.)) };
            return Ok(Some(vec![rect_value(lua, r)?]));
        }
        ("ccColor3B", "new") => return Ok(Some(vec![table(lua, &[("r", Value::Int(0)), ("g", Value::Int(0)), ("b", Value::Int(0))])?])),
        ("ccColor4B", "new") => return Ok(Some(vec![table(lua, &[("r", Value::Int(0)), ("g", Value::Int(0)), ("b", Value::Int(0)), ("a", Value::Int(0))])?])),
        ("ccColor4F", "new") => return Ok(Some(vec![table(lua, &[("r", num(0.)), ("g", num(0.)), ("b", num(0.)), ("a", num(0.))])?])),
        ("ccBlendFunc", "new") => return Ok(Some(vec![table(lua, &[("src", Value::Int(1)), ("dst", Value::Int(0x303))])?])),
        ("ccTexParams", "new") => {
            let mut fields = Vec::new();
            for (i, k) in ["minFilter", "magFilter", "wrapS", "wrapT"].into_iter().enumerate() {
                fields.push((k, Value::Int(a.i64_or(i, 0))));
            }
            return Ok(Some(vec![table(lua, &fields)?]));
        }
        ("ccBezierConfig", "new") => {
            let z = point_value(lua, Vec2::new(0., 0.))?;
            let (c1, c2) = (point_value(lua, Vec2::new(0., 0.))?, point_value(lua, Vec2::new(0., 0.))?);
            return Ok(Some(vec![table(lua, &[("endPosition", z), ("controlPoint_1", c1), ("controlPoint_2", c2)])?]));
        }
        _ => {}
    }
    match (class, name) {
        ("Node", "create") | ("Node", "new") => {
            let (o, _) = new_node(h, class, Content::Plain);
            return ret(h, lua, o);
        }
        ("Scene" | "Layer", "create" | "new" | "node") => {
            let (o, n) = new_node(h, class, Content::Plain);
            layer_defaults(h, n)?;
            return ret(h, lua, o);
        }
        ("LayerColor", "create" | "new") => {
            let (o, n) = new_node(h, class, Content::Color(None));
            layer_defaults(h, n)?;
            let c = if a.is_table(0) { color(lua, a.get(0))? } else { [0, 0, 0, 0] };
            h.rt.graph.set_color(n, c3b(c))?;
            h.rt.graph.set_opacity(n, c[3])?;
            if a.n() >= 3 {
                h.rt.graph.set_content_size(n, Size::new(a.f32(1)?, a.f32(2)?))?;
            }
            return ret(h, lua, o);
        }
        ("LayerGradient", "create") => {
            let s = if a.is_table(0) { color(lua, a.get(0))? } else { [0, 0, 0, 255] };
            let e = if a.is_table(1) { color(lua, a.get(1))? } else { [0, 0, 0, 255] };
            let v = if a.is_table(2) { point(lua, a.get(2))? } else { Vec2::new(0., -1.) };
            let (o, n) = new_node(h, class, Content::Color(Some(crate::rt::Gradient { start: s, end: e, vector: v, compressed: true })));
            layer_defaults(h, n)?;
            // LayerGradient::initWithColor: the node colour is the start colour.
            h.rt.graph.set_color(n, c3b(s))?;
            return ret(h, lua, o);
        }
        ("Sprite", "create" | "new") => {
            let o = if a.n() == 0 {
                new_sprite(h, class)?.0
            } else {
                let file = a.str(0)?;
                let r = if a.is_table(1) { Some(rect(lua, a.get(1))?) } else { None };
                sprite_from_file(h, class, &file, r)?
            };
            return ret(h, lua, o);
        }
        ("Sprite", "createWithSpriteFrameName" | "spriteWithSpriteFrameName") => {
            let o = sprite_from_frame_name(h, class, &a.str(0)?)?;
            return ret(h, lua, o);
        }
        ("Sprite", "createWithSpriteFrame" | "spriteWithSpriteFrame") => {
            let frame = a.obj(0)?;
            let (o, n) = new_sprite(h, class)?;
            crate::rt::sprite::set_frame(h.rt, n, frame)?;
            return ret(h, lua, o);
        }
        ("Sprite", "createWithTexture") => {
            let tex = h.rt.texture_of(a.obj(0)?)?;
            let r = if a.is_table(1) { Some(rect(lua, a.get(1))?) } else { None };
            let (o, n) = new_sprite(h, class)?;
            h.rt.sprite_set_texture(n, tex, r)?;
            return ret(h, lua, o);
        }
        // `Scale9Sprite` (2.x extension, 3.x `cc.`/`ccui.`): a sprite frame
        // drawn nine-sliced at the node's content size.
        ("Scale9Sprite" | "ui.Scale9Sprite", "create" | "new" | "createWithSpriteFrame" | "createWithSpriteFrameName") => {
            let (o, cap) = match name {
                _ if a.n() == 0 => (new_sprite(h, class)?.0, None),
                "createWithSpriteFrame" => {
                    let (o, n) = new_sprite(h, class)?;
                    crate::rt::sprite::set_frame(h.rt, n, a.obj(0)?)?;
                    (o, if a.is_table(1) { Some(rect(lua, a.get(1))?) } else { None })
                }
                "createWithSpriteFrameName" => (sprite_from_frame_name(h, class, &a.str(0)?)?, if a.is_table(1) { Some(rect(lua, a.get(1))?) } else { None }),
                // create(capInsets, file)
                _ if a.is_table(0) => (sprite_from_file(h, class, &a.str(1)?, None)?, Some(rect(lua, a.get(0))?)),
                // create(file[, rect[, capInsets]])
                _ => {
                    let r = if a.is_table(1) { Some(rect(lua, a.get(1))?) } else { None };
                    (sprite_from_file(h, class, &a.str(0)?, r)?, if a.is_table(2) { Some(rect(lua, a.get(2))?) } else { None })
                }
            };
            let n = h.rt.node_of(o)?;
            let frame = h.rt.sprite(n)?.rect.size;
            h.rt.sprite_mut(n)?.nine = Some(crate::rt::sprite::nine_insets(frame, cap.unwrap_or_default()));
            return ret(h, lua, o);
        }
        ("SpriteBatchNode", "create" | "createWithTexture") => {
            let (o, _) = new_node(h, class, Content::Plain);
            return ret(h, lua, o);
        }
        ("Menu", "create" | "createWithArray" | "createWithItem") => {
            let items: Vec<Value> = if a.is_table(0) { array(lua, a.get(0)) } else { args.to_vec() };
            let o = new_menu(h, lua, class, items)?;
            return ret(h, lua, o);
        }
        ("MenuItemSprite", "create") => {
            let img = |i: usize| -> Result<Option<NodeId>> { if a.is_obj(i) { Ok(Some(h.rt.node_of(a.obj(i)?)?)) } else { Ok(None) } };
            let images = [img(0)?, img(1)?, if a.is_obj(2) { img(2)? } else { None }];
            let handler = args.iter().find(|v| matches!(v, Value::Function(_)));
            let o = sprite_item(h, lua, class, images, handler)?;
            return ret(h, lua, o);
        }
        ("MenuItemImage", "create") => {
            let mut images = [None; 3];
            for i in 0..3 {
                if a.is_str(i) && !a.str(i)?.is_empty() {
                    let s = sprite_from_file(h, "Sprite", &a.str(i)?, None)?;
                    images[i] = Some(h.rt.node_of(s)?);
                }
            }
            let handler = args.iter().find(|v| matches!(v, Value::Function(_)));
            let o = sprite_item(h, lua, class, images, handler)?;
            return ret(h, lua, o);
        }
        ("MenuItemLabel", "create") => {
            let label = h.rt.node_of(a.obj(0)?)?;
            let o = label_item(h, class, label)?;
            item_callback(h, lua, o, args)?;
            return ret(h, lua, o);
        }
        // `MenuItemFont::create(value[, callback])` with the class-wide font
        // (`setFontName`/`setFontSize`, default "Marker Felt" 32).
        ("MenuItemFont", "create") => {
            let (font, size) = (h.rt.menu_font.0.clone(), h.rt.menu_font.1);
            let label = Label { font_name: font, text: a.str_or(0, ""), size, legacy: true, ..Default::default() };
            let (_, ln) = label_node(h, "Label", label)?;
            let o = label_item(h, class, ln)?;
            item_callback(h, lua, o, args)?;
            return ret(h, lua, o);
        }
        ("MenuItemFont", "setFontSize") => {
            h.rt.menu_font.1 = a.f32(0)?;
            return Ok(Some(Vec::new()));
        }
        ("MenuItemFont", "setFontName") => {
            h.rt.menu_font.0 = a.str(0)?;
            return Ok(Some(Vec::new()));
        }
        ("MenuItemFont", "getFontSize" | "fontSize") => return Ok(Some(vec![num(h.rt.menu_font.1)])),
        ("MenuItemFont", "getFontName" | "fontName") => return Ok(Some(vec![Value::str(&h.rt.menu_font.0)])),
        ("MenuItemToggle", "create" | "createWithCallback") => {
            let items: Vec<Value> = if a.is_table(0) { array(lua, a.get(0)) } else { args.iter().filter(|v| matches!(v, Value::UserData(_))).cloned().collect() };
            let mut subs = Vec::new();
            for v in items {
                if let Value::UserData(id) = v {
                    subs.push(h.rt.node_of(id)?);
                }
            }
            let (o, n) = menu_item(h, class, MenuItem { kind: ItemKind::Toggle, sub_items: subs.clone(), selected_index: usize::MAX, ..Default::default() })?;
            if !subs.is_empty() {
                h.rt.item_mut(n)?.selected_index = 0;
                h.rt.toggle_select(n, 0)?;
            }
            return ret(h, lua, o);
        }
        ("Label", "create" | "createWithSystemFont") | ("LabelTTF", "create" | "new") => {
            let legacy = class == "LabelTTF";
            if a.n() == 0 {
                let (o, _) = label_node(h, class, Label { legacy, ..Default::default() })?;
                return ret(h, lua, o);
            }
            let font = a.str_or(1, "Arial");
            let source = if h.rt.files.resolve(&font).is_some_and(|f| f.to_ascii_lowercase().ends_with(".ttf")) { Source::Ttf(font.clone()) } else { Source::System };
            let (dims, ha, va) = if a.is_table(3) { (size(lua, a.get(3))?, a.i64_or(4, 0), a.i64_or(5, 0)) } else { (Size::ZERO, if a.is_num(3) { a.i64(3)? } else { 0 }, 0) };
            let label = Label { source, font_name: font, text: a.str(0)?, size: a.f32_or(2, 12.), dimensions: dims, h_align: ha, v_align: va, legacy, ..Default::default() };
            let (o, _) = label_node(h, class, label)?;
            return ret(h, lua, o);
        }
        ("Label", "createWithTTF") => {
            let label = if a.is_table(0) {
                // (TTFConfig, text, hAlign, maxLineWidth)
                let cfg = a.get(0).clone();
                let file = String::from_utf8_lossy(field(lua, &cfg, "fontFilePath").as_bytes().unwrap_or(b"")).into_owned();
                let outline = field(lua, &cfg, "outlineSize").as_f64().unwrap_or(0.) as f32;
                Label {
                    source: Source::Ttf(file.clone()),
                    font_name: file,
                    text: a.str_or(1, ""),
                    size: field(lua, &cfg, "fontSize").as_f64().unwrap_or(12.) as f32,
                    h_align: a.i64_or(2, 0),
                    max_line_width: a.f32_or(3, 0.),
                    outline: (outline > 0.).then_some(([0, 0, 0, 255], outline)),
                    ..Default::default()
                }
            } else {
                let (dims, ha, va) = if a.is_table(3) { (size(lua, a.get(3))?, a.i64_or(4, 0), a.i64_or(5, 0)) } else { (Size::ZERO, 0, 0) };
                Label { source: Source::Ttf(a.str(1)?), font_name: a.str(1)?, text: a.str(0)?, size: a.f32_or(2, 12.), dimensions: dims, h_align: ha, v_align: va, ..Default::default() }
            };
            let (o, _) = label_node(h, class, label)?;
            return ret(h, lua, o);
        }
        ("Label", "createWithBMFont") | ("LabelBMFont", "create" | "new") => {
            let (file, text, ha, width) = if class == "Label" {
                (a.str(0)?, a.str_or(1, ""), a.i64_or(2, 0), a.f32_or(3, 0.))
            } else {
                (a.str_or(1, ""), a.str_or(0, ""), a.i64_or(3, 0), a.f32_or(2, 0.))
            };
            let font = if file.is_empty() { None } else { Some(h.rt.bm_font(&file)?) };
            let label = Label { source: font.map_or(Source::System, Source::Bm), font_name: file, text, h_align: ha, max_line_width: width, ..Default::default() };
            let (o, _) = label_node(h, class, label)?;
            return ret(h, lua, o);
        }
        ("Label", "createWithCharMap") | ("LabelAtlas", "create" | "new") => {
            let (text, file, w, hh, first) = if class == "Label" { (String::new(), a.str(0)?, a.f32(1)?, a.f32(2)?, a.i64(3)?) } else { (a.str(0)?, a.str(1)?, a.f32(2)?, a.f32(3)?, a.i64(4)?) };
            let tex = h.rt.add_image(&file)?;
            let s = h.rt.content_scale();
            let label = Label { source: Source::CharMap { texture: tex, item: Size::new(w / s, hh / s), first: first as u32 }, text, legacy: true, ..Default::default() };
            let (o, n) = label_node(h, class, label)?;
            if class == "LabelAtlas" {
                h.rt.graph.set_anchor_point(n, Vec2::ZERO)?;
            }
            return ret(h, lua, o);
        }
        ("TMXTiledMap", "create") => {
            let (o, n) = new_node(h, class, Content::Map);
            let map = h.rt.load_tmx(&a.str(0)?, n)?;
            h.rt.maps.insert(n, map);
            return ret(h, lua, o);
        }
        ("ParticleSystemQuad" | "ParticleSystem", "create" | "new") => {
            let (sys, pos) = if a.is_str(0) { h.rt.particle_from_plist(&a.str(0)?)? } else { (crate::rt::particle::System::with_total(a.i64_or(0, 0).max(0) as usize), Vec2::ZERO) };
            let (o, n) = new_node(h, class, Content::Particles(Box::new(sys)));
            h.rt.graph.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
            h.rt.graph.set_position(n, pos)?;
            return ret(h, lua, o);
        }
        ("ParticleSystemQuad", "createWithTotalParticles") => {
            let (o, n) = new_node(h, class, Content::Particles(Box::new(crate::rt::particle::System::with_total(a.i64(0)?.max(0) as usize))));
            h.rt.graph.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
            return ret(h, lua, o);
        }
        ("Texture2D", "PVRImagesHavePremultipliedAlpha") | ("Image", "setPVRImagesHavePremultipliedAlpha") => {
            h.rt.pvr_premultiplied = a.bool_or(0, false);
            return Ok(Some(Vec::new()));
        }
        ("Scene", "createWithPhysics") => {
            let (o, n) = new_node(h, class, Content::Plain);
            layer_defaults(h, n)?;
            h.rt.add_world(n);
            return ret(h, lua, o);
        }
        ("PhysicsBody", _) | ("PhysicsShapeCircle" | "PhysicsShapeBox" | "PhysicsShapePolygon" | "PhysicsShapeEdgeBox" | "PhysicsShapeEdgeSegment" | "PhysicsShapeEdgePolygon" | "PhysicsShapeEdgeChain", "create") => {
            if let Some(o) = physics_static(h, lua, class, name, &a)? {
                return ret(h, lua, o);
            }
        }
        ("DrawNode", "create") => {
            let (o, _) = new_node(h, class, Content::Draw(Vec::new()));
            return ret(h, lua, o);
        }
        ("ClippingNode", "create") => {
            let stencil = if a.is_obj(0) { Some(h.rt.node_of(a.obj(0)?)?) } else { None };
            let (o, _) = new_node(h, class, Content::Clip { stencil, alpha_threshold: 1., inverted: false });
            return ret(h, lua, o);
        }
        ("ProgressTimer", "create") => {
            let sp = h.rt.node_of(a.obj(0)?)?;
            let size = h.rt.graph.get(sp)?.content_size();
            let (o, n) = new_node(h, class, Content::Progress(Box::new(crate::rt::sprite::Progress { sprite: Some(sp), kind: 0, midpoint: Vec2::new(0.5, 0.5), bar_rate: Vec2::new(1., 1.), ..Default::default() })));
            h.rt.graph.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
            h.rt.graph.set_content_size(n, size)?;
            h.rt.graph.set_position(sp, Vec2::new(size.width / 2., size.height / 2.))?;
            return ret(h, lua, o);
        }
        ("Animation", "create" | "createWithSpriteFrames") => {
            let frames: Vec<(ObjId, f32)> = if a.is_table(0) {
                array(lua, a.get(0)).iter().filter_map(|v| match v { Value::UserData(u) => Some((*u, 1.)), _ => None }).collect()
            } else {
                Vec::new()
            };
            let anim = crate::rt::sprite::Animation { frames, delay_per_unit: a.f32_or(1, 0.), loops: a.i64_or(2, 1).max(1) as u32, restore: false };
            let o = h.rt.new_object(class, Obj::Animation(anim));
            return ret(h, lua, o);
        }
        ("Animate", "create") => {
            let Obj::Animation(anim) = &h.rt.object(a.obj(0)?)?.obj else { bail!("Animate:create expects an Animation") };
            let act = Action::animate(&anim.frames, anim.delay_per_unit, anim.loops, anim.restore);
            let o = action(h, class, act);
            return ret(h, lua, o);
        }
        ("SpriteFrame", "create" | "createWithTexture") => {
            let tex = if a.is_str(0) { h.rt.add_image(&a.str(0)?)? } else { h.rt.texture_of(a.obj(0)?)? };
            let r = rect(lua, a.get(1))?;
            let rotated = a.bool_or(2, false);
            let off = if a.is_table(3) { point(lua, a.get(3))? } else { Vec2::ZERO };
            let orig = if a.is_table(4) { size(lua, a.get(4))? } else { r.size };
            let o = h.rt.new_frame(tex, r, rotated, off, orig, false);
            return ret(h, lua, o);
        }
        ("EventListenerTouchOneByOne", "create") | ("EventListenerTouchAllAtOnce", "create") | ("EventListenerKeyboard", "create") | ("EventListenerMouse", "create") | ("EventListenerAcceleration", "create") | ("EventListenerPhysicsContact", "create") | ("EventListenerCustom", "create") => {
            let kind = match class {
                "EventListenerTouchOneByOne" => LKind::TouchOne,
                "EventListenerTouchAllAtOnce" => LKind::TouchAll,
                "EventListenerKeyboard" => LKind::Keyboard,
                "EventListenerMouse" => LKind::Mouse,
                "EventListenerAcceleration" => LKind::Acceleration,
                "EventListenerCustom" => LKind::Custom(a.str(0)?),
                _ => LKind::PhysicsContact,
            };
            let o = h.rt.new_object(class, Obj::Static);
            let id = h.rt.events.new_listener(o, kind);
            h.rt.object_mut(o)?.obj = Obj::Listener(id);
            if class == "EventListenerCustom" && a.is_fn(1) {
                let hid = h.b.new_handler(lua, a.get(1).clone())?;
                h.rt.events.listeners.get_mut(&id).context("listener")?.handlers.insert(events::handler::CUSTOM, hid);
            }
            return ret(h, lua, o);
        }
        _ => {}
    }
    // Transitions.
    if let Some(effect) = transition_effect(class, &a, lua) {
        anyhow::ensure!(name == "create" || name == "transitionWithDuration", "{class}:{name}");
        let scene = h.rt.node_of(a.obj(1)?)?;
        let o = transition::create(h.rt, class, effect, a.f32(0)?, scene)?;
        return ret(h, lua, o);
    }
    // Actions.
    if name == "create" || name == "actionWithDuration" || name == "createWithTwoActions" || name == "actionOneTwo" {
        if let Some(act) = action_static(h, lua, class, &a, args)? {
            let o = action(h, class, act);
            return ret(h, lua, o);
        }
    }
    Ok(None)
}

fn action_static(h: &mut Hosted, lua: &mut Lua, class: &str, a: &A, args: &[Value]) -> Result<Option<Action>> {
    let d = || a.f32(0);
    let pt = |i: usize| -> Result<Vec2> { if a.is_table(i) { point(lua, a.get(i)) } else { Ok(Vec2::new(a.f32(i)?, a.f32(i + 1)?)) } };
    Ok(Some(match class {
        "MoveTo" => Action::move_to(d()?, pt(1)?),
        "MoveBy" => Action::move_by(d()?, pt(1)?),
        "JumpTo" => Action::jump_to(d()?, pt(1)?, a.f32(2)?, a.i64(3)? as u32),
        "JumpBy" => Action::jump_by(d()?, pt(1)?, a.f32(2)?, a.i64(3)? as u32),
        "BezierTo" | "BezierBy" => {
            let pts: Vec<Vec2> = array(lua, a.get(1)).iter().map(|v| point(lua, v)).collect::<Result<_>>()?;
            anyhow::ensure!(pts.len() >= 3, "{class} needs three control points");
            Action::bezier(d()?, class == "BezierTo", [pts[0], pts[1], pts[2]])
        }
        "ScaleTo" | "ScaleBy" => {
            let sx = a.f32(1)?;
            let sy = a.f32_or(2, sx);
            if class == "ScaleTo" { Action::scale_to(d()?, sx, sy) } else { Action::scale_by(d()?, sx, sy) }
        }
        "RotateTo" | "RotateBy" => {
            let x = a.f32(1)?;
            let y = a.f32_or(2, x);
            if class == "RotateTo" { Action::rotate_to(d()?, x, y) } else { Action::rotate_by(d()?, x, y) }
        }
        "SkewTo" => Action::skew_to(d()?, a.f32(1)?, a.f32(2)?),
        "SkewBy" => Action::skew_by(d()?, a.f32(1)?, a.f32(2)?),
        "FadeIn" => Action::fade(d()?, FadeMode::In, 255),
        "FadeOut" => Action::fade(d()?, FadeMode::Out, 0),
        "FadeTo" => Action::fade(d()?, FadeMode::To, a.i64(1)?.clamp(0, 255) as u8),
        "TintTo" => Action::tint_to(d()?, Color3B { r: a.i64(1)? as u8, g: a.i64(2)? as u8, b: a.i64(3)? as u8 }),
        "TintBy" => Action::tint_by(d()?, [a.i64(1)? as i16, a.i64(2)? as i16, a.i64(3)? as i16]),
        "Blink" => Action::blink(d()?, a.i64(1)? as u32),
        "DelayTime" => Action::delay(d()?),
        "Sequence" => Action::sequence(actions_of(h, lua, args)?)?,
        "Spawn" => Action::spawn(actions_of(h, lua, args)?)?,
        "Repeat" => Action::repeat(action_of(h, a.get(0))?, a.i64(1)?.max(0) as u32),
        "RepeatForever" => Action::repeat_forever(action_of(h, a.get(0))?),
        "Speed" => Action::speed(action_of(h, a.get(0))?, a.f32(1)?),
        "ReverseTime" => Action::reverse_time(action_of(h, a.get(0))?),
        "TargetedAction" => Action::targeted(h.rt.node_of(a.obj(0)?)?, action_of(h, a.get(1))?),
        "Show" => Action::instant_kind(Kind::Show),
        "Hide" => Action::instant_kind(Kind::Hide),
        "ToggleVisibility" => Action::instant_kind(Kind::ToggleVisibility),
        "Place" => Action::instant_kind(Kind::Place(pt(0)?)),
        "RemoveSelf" => Action::instant_kind(Kind::RemoveSelf { cleanup: a.bool_or(0, true) }),
        "FlipX" => Action::instant_kind(Kind::FlipX(a.bool_or(0, false))),
        "FlipY" => Action::instant_kind(Kind::FlipY(a.bool_or(0, false))),
        "CallFunc" | "CallFuncN" => {
            let hid = h.b.new_handler(lua, a.get(0).clone())?;
            Action::call(hid)
        }
        "OrbitCamera" => {
            h.rt.warn_once("OrbitCamera is timed but not drawn");
            Action::delay(d()?)
        }
        c => match ease_of(c, a) {
            Some(e) => Action::ease(action_of(h, a.get(0))?, e),
            None => return Ok(None),
        },
    }))
}

fn node_arg(h: &Hosted, a: &A, i: usize) -> Result<NodeId> {
    h.rt.node_of(a.obj(i)?)
}

fn method(h: &mut Hosted, lua: &mut Lua, class: &'static str, name: &str, args: &[Value]) -> Result<Option<Vec<Value>>> {
    let a = A(args);
    let this = match a.get(0) {
        Value::UserData(u) => *u,
        Value::Table(_) => return value_method(h, lua, class, name, args),
        other => bail!("method called on a {} value", other.type_name()),
    };
    if name == "isnull" {
        return Ok(Some(vec![Value::Bool(!h.rt.alive(this))]));
    }
    h.rt.object(this)?;
    let rest = A(&args[1.min(args.len())..]);
    // Reference counting.
    match name {
        "retain" => {
            h.rt.object_mut(this)?.retained += 1;
            return Ok(Some(Vec::new()));
        }
        "release" => {
            let o = h.rt.object_mut(this)?;
            o.retained = o.retained.saturating_sub(1);
            return Ok(Some(Vec::new()));
        }
        "autorelease" => return Ok(Some(vec![a.get(0).clone()])),
        "getReferenceCount" | "retainCount" => {
            let c = h.rt.object(this)?.retained + 1;
            return Ok(Some(vec![Value::Int(c.into())]));
        }
        _ => {}
    }
    let obj = h.rt.object(this)?.obj.clone();
    match obj {
        Obj::Node(n) => {
            if let Some(r) = node_method(h, lua, class, this, n, name, &rest)? {
                return Ok(Some(r));
            }
        }
        Obj::Static => {
            if let Some(r) = singleton_method(h, lua, h.rt.class_of(this), name, &rest)? {
                return Ok(Some(r));
            }
        }
        Obj::Action(_) => return action_method(h, lua, this, name, &rest),
        Obj::Texture(t) => return texture_method(h, lua, t, name, &rest),
        Obj::Frame(_) => return frame_method(h, lua, this, name, &rest),
        Obj::Animation(_) => return animation_method(h, lua, this, name, &rest),
        Obj::Listener(l) => return listener_method(h, lua, l, name, &rest),
        Obj::Touch(t) => return touch_method(h, lua, &t, name),
        Obj::Event(e) => return event_method(h, lua, this, &e, name),
        Obj::Body | Obj::Shape | Obj::World(_) | Obj::Contact(..) => return physics_method(h, lua, this, name, &rest),
    }
    Ok(None)
}

fn get_node<'a>(h: &'a Hosted<'_>, n: NodeId) -> Result<&'a crate::node::Node> {
    h.rt.graph.get(n)
}

#[allow(clippy::too_many_arguments)]
fn node_method(h: &mut Hosted, lua: &mut Lua, class: &'static str, this: ObjId, n: NodeId, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let none = || Ok(Some(Vec::new()));
    let pt = |lua: &Lua, i: usize| -> Result<Vec2> { if a.is_table(i) { point(lua, a.get(i)) } else { Ok(Vec2::new(a.f32(i)?, a.f32(i + 1)?)) } };
    if h.b.quick
        && h.b.legacy
        && let Some(r) = quick2_method(h, lua, class, n, name, a)?
    {
        return Ok(Some(r));
    }
    if h.b.quick
        && !h.b.legacy
        && let Some(r) = quick_method(h, lua, n, name, a)?
    {
        return Ok(Some(r));
    }
    let v: Vec<Value> = match name {
        // Hierarchy.
        "addChild" => {
            let child = node_arg(h, a, 0)?;
            let z = if a.is_num(1) { Some(a.i64(1)? as i32) } else { None };
            let (tag, cname) = if a.is_num(2) { (Some(a.i64(2)? as i32), None) } else if a.is_str(2) { (None, Some(a.str(2)?)) } else { (None, None) };
            h.rt.add_child(cx!(h, lua), n, child, z, tag, cname.as_deref())?;
            if let Content::Menu(_) = h.rt.ext(n)?.content
                && h.rt.item(child).is_err()
            {
                h.rt.warn_once("Menu children must be MenuItems");
            }
            return none();
        }
        "removeChild" => {
            let child = node_arg(h, a, 0)?;
            if h.rt.graph.get(child)?.parent == Some(n) {
                h.rt.remove_child(cx!(h, lua), child, a.bool_or(1, true))?;
            }
            return none();
        }
        "removeChildByTag" | "removeChildByName" => {
            let c = if name == "removeChildByTag" { h.rt.graph.child_by_tag(n, a.i64(0)? as i32)? } else { h.rt.graph.child_by_name(n, &a.str(0)?)? };
            if let Some(c) = c {
                h.rt.remove_child(cx!(h, lua), c, a.bool_or(1, true))?;
            }
            return none();
        }
        "removeAllChildren" | "removeAllChildrenWithCleanup" => {
            h.rt.remove_all_children(cx!(h, lua), n, a.bool_or(0, true))?;
            return none();
        }
        "removeFromParent" | "removeFromParentAndCleanup" => {
            h.rt.remove_child(cx!(h, lua), n, a.bool_or(0, true))?;
            return none();
        }
        "getChildByTag" | "getChildByName" => {
            let c = if name == "getChildByTag" { h.rt.graph.child_by_tag(n, a.i64(0)? as i32)? } else { h.rt.graph.child_by_name(n, &a.str(0)?)? };
            let o = c.map_or(0, |c| h.rt.obj_of(c));
            vec![h.push(lua, o)]
        }
        "getChildren" => {
            let kids: Vec<ObjId> = h.rt.graph.children(n)?.iter().map(|c| h.rt.obj_of(*c)).collect();
            let vals = kids.into_iter().map(|o| h.push(lua, o)).collect();
            vec![list(lua, vals)?]
        }
        "getChildrenCount" => vec![Value::Int(h.rt.graph.children(n)?.len() as i64)],
        "getParent" => {
            let p = get_node(h, n)?.parent.map_or(0, |p| h.rt.obj_of(p));
            vec![h.push(lua, p)]
        }
        "reorderChild" => {
            let c = node_arg(h, a, 0)?;
            h.rt.graph.reorder_child(c, a.i64(1)? as i32)?;
            return none();
        }
        "sortAllChildren" => {
            h.rt.graph.sort_children(n)?;
            return none();
        }
        "getScene" => {
            let mut cur = n;
            while let Some(p) = get_node(h, cur)?.parent {
                cur = p;
            }
            let o = h.rt.obj_of(cur);
            vec![h.push(lua, o)]
        }
        // Geometry.
        "setPosition" => {
            let p = pt(lua, 0)?;
            h.rt.graph.set_position(n, p)?;
            return none();
        }
        "getPosition" => {
            let p = get_node(h, n)?.position;
            vec![num(p.x), num(p.y)]
        }
        "getPositionX" => vec![num(get_node(h, n)?.position.x)],
        "getPositionY" => vec![num(get_node(h, n)?.position.y)],
        "setPositionX" => {
            h.rt.graph.get_mut(n)?.position.x = a.f32(0)?;
            return none();
        }
        "setPositionY" => {
            h.rt.graph.get_mut(n)?.position.y = a.f32(0)?;
            return none();
        }
        "setNormalizedPosition" => {
            let p = pt(lua, 0)?;
            let ps = get_node(h, n)?.parent.and_then(|p| h.rt.graph.get(p).ok()).map_or(Size::ZERO, |p| p.content_size());
            h.rt.graph.set_position(n, Vec2::new(p.x * ps.width, p.y * ps.height))?;
            return none();
        }
        "getContentSize" => {
            let s = get_node(h, n)?.content_size();
            vec![size_value(lua, s)?]
        }
        "setContentSize" => {
            let s = if a.is_table(0) { size(lua, a.get(0))? } else { Size::new(a.f32(0)?, a.f32(1)?) };
            h.rt.graph.set_content_size(n, s)?;
            return none();
        }
        "getBoundingBox" | "boundingBox" => {
            let r = h.rt.graph.bounding_box(n)?;
            vec![rect_value(lua, r)?]
        }
        "setAnchorPoint" => {
            let p = pt(lua, 0)?;
            h.rt.graph.set_anchor_point(n, p)?;
            return none();
        }
        "getAnchorPoint" => {
            let p = get_node(h, n)?.anchor_point();
            vec![point_value(lua, p)?]
        }
        "getAnchorPointInPoints" => {
            let p = get_node(h, n)?.anchor_in_points();
            vec![point_value(lua, p)?]
        }
        "setIgnoreAnchorPointForPosition" | "ignoreAnchorPointForPosition" => {
            h.rt.graph.get_mut(n)?.ignore_anchor_for_position = a.bool_or(0, true);
            return none();
        }
        "isIgnoreAnchorPointForPosition" => vec![Value::Bool(get_node(h, n)?.ignore_anchor_for_position)],
        "setScale" => {
            let x = a.f32(0)?;
            let y = a.f32_or(1, x);
            let g = h.rt.graph.get_mut(n)?;
            g.scale_x = x;
            g.scale_y = y;
            g.scale_z = x;
            return none();
        }
        "setScaleX" => {
            h.rt.graph.get_mut(n)?.scale_x = a.f32(0)?;
            return none();
        }
        "setScaleY" => {
            h.rt.graph.get_mut(n)?.scale_y = a.f32(0)?;
            return none();
        }
        "getScale" => vec![num(get_node(h, n)?.scale_x)],
        "getScaleX" => vec![num(get_node(h, n)?.scale_x)],
        "getScaleY" => vec![num(get_node(h, n)?.scale_y)],
        "setRotation" => {
            h.rt.graph.set_rotation(n, a.f32(0)?)?;
            return none();
        }
        "getRotation" => vec![num(get_node(h, n)?.rotation())],
        "setRotationSkewX" | "setRotationX" => {
            let (_, y) = get_node(h, n)?.rotation_skew();
            h.rt.graph.set_rotation_skew(n, a.f32(0)?, y)?;
            return none();
        }
        "setRotationSkewY" | "setRotationY" => {
            let (x, _) = get_node(h, n)?.rotation_skew();
            h.rt.graph.set_rotation_skew(n, x, a.f32(0)?)?;
            return none();
        }
        "getRotationSkewX" | "getRotationX" => vec![num(get_node(h, n)?.rotation_skew().0)],
        "getRotationSkewY" | "getRotationY" => vec![num(get_node(h, n)?.rotation_skew().1)],
        "setSkewX" => {
            h.rt.graph.get_mut(n)?.skew_x = a.f32(0)?;
            return none();
        }
        "setSkewY" => {
            h.rt.graph.get_mut(n)?.skew_y = a.f32(0)?;
            return none();
        }
        "getSkewX" => vec![num(get_node(h, n)?.skew_x)],
        "getSkewY" => vec![num(get_node(h, n)?.skew_y)],
        "setVisible" => {
            h.rt.graph.get_mut(n)?.visible = a.bool_or(0, true);
            return none();
        }
        "isVisible" => vec![Value::Bool(get_node(h, n)?.visible)],
        "setTag" => {
            h.rt.graph.get_mut(n)?.tag = a.i64(0)? as i32;
            return none();
        }
        "getTag" => vec![Value::Int(get_node(h, n)?.tag.into())],
        "setName" => {
            h.rt.graph.get_mut(n)?.name = a.str(0)?;
            return none();
        }
        "getName" => vec![Value::str(&get_node(h, n)?.name)],
        "setLocalZOrder" | "setZOrder" => {
            h.rt.graph.set_local_z(n, a.i64(0)? as i32)?;
            return none();
        }
        "getLocalZOrder" | "getZOrder" => vec![Value::Int(get_node(h, n)?.local_z.into())],
        "setGlobalZOrder" => {
            h.rt.graph.get_mut(n)?.global_z = a.f32(0)?;
            return none();
        }
        "getGlobalZOrder" => vec![num(get_node(h, n)?.global_z)],
        "setPositionZ" | "setVertexZ" => {
            h.rt.graph.get_mut(n)?.position_z = a.f32(0)?;
            return none();
        }
        "convertToNodeSpace" | "convertToWorldSpace" | "convertToNodeSpaceAR" | "convertToWorldSpaceAR" => {
            let p = pt(lua, 0)?;
            let r = match name {
                "convertToNodeSpace" => h.rt.graph.convert_to_node_space(n, p)?,
                "convertToWorldSpace" => h.rt.graph.convert_to_world_space(n, p)?,
                "convertToNodeSpaceAR" => h.rt.graph.convert_to_node_space_ar(n, p)?,
                _ => h.rt.graph.convert_to_world_space_ar(n, p)?,
            };
            vec![point_value(lua, r)?]
        }
        "convertTouchToNodeSpace" | "convertTouchToNodeSpaceAR" => {
            let Obj::Touch(t) = &h.rt.object(a.obj(0)?)?.obj else { bail!("expected a Touch") };
            let p = t.point;
            let r = if name.ends_with("AR") { h.rt.graph.convert_to_node_space_ar(n, p)? } else { h.rt.graph.convert_to_node_space(n, p)? };
            vec![point_value(lua, r)?]
        }
        // Colour.
        "setOpacity" => {
            h.rt.graph.set_opacity(n, a.f64(0)?.clamp(0., 255.) as u8)?;
            return none();
        }
        "getOpacity" => vec![Value::Int(get_node(h, n)?.opacity().into())],
        "getDisplayedOpacity" => vec![Value::Int(get_node(h, n)?.displayed_opacity().into())],
        "setColor" => {
            let c = color(lua, a.get(0))?;
            h.rt.graph.set_color(n, c3b(c))?;
            return none();
        }
        "getColor" => {
            let c = get_node(h, n)?.color();
            vec![color_value(lua, c, None)?]
        }
        "getDisplayedColor" => {
            let c = get_node(h, n)?.displayed_color();
            vec![color_value(lua, c, None)?]
        }
        "setCascadeOpacityEnabled" => {
            h.rt.graph.set_cascade_opacity(n, a.bool_or(0, true))?;
            return none();
        }
        "setCascadeColorEnabled" => {
            h.rt.graph.set_cascade_color(n, a.bool_or(0, true))?;
            return none();
        }
        "isCascadeOpacityEnabled" => vec![Value::Bool(get_node(h, n)?.cascade_opacity())],
        "isCascadeColorEnabled" => vec![Value::Bool(get_node(h, n)?.cascade_color())],
        "setOpacityModifyRGB" | "setCameraMask" | "setGLProgram" | "setGLProgramState" | "setShaderProgram" | "setOrderOfArrival" | "setUserObject" => return none(),
        "isOpacityModifyRGB" => vec![Value::Bool(false)],
        // Actions and scheduling.
        "runAction" => {
            let act = a.obj(0)?;
            h.rt.run_action(cx!(h, lua), n, act)?;
            vec![a.get(0).clone()]
        }
        "stopAllActions" => {
            let e = h.rt.actions.remove_all(&mut h.rt.graph, n)?;
            h.rt.apply_effects(cx!(h, lua), e)?;
            return none();
        }
        "stopAction" => {
            let id = a.obj(0)?;
            let e = h.rt.actions.remove_by_id(&mut h.rt.graph, id)?;
            h.rt.apply_effects(cx!(h, lua), e)?;
            return none();
        }
        "stopActionByTag" => {
            let e = h.rt.actions.remove_by_tag(&mut h.rt.graph, n, a.i64(0)? as i32)?;
            h.rt.apply_effects(cx!(h, lua), e)?;
            return none();
        }
        "getActionByTag" => {
            let id = h.rt.actions.by_tag(n, a.i64(0)? as i32).map_or(0, |x| x.id);
            vec![h.push(lua, id)]
        }
        "getNumberOfRunningActions" => vec![Value::Int(h.rt.actions.running(n) as i64)],
        "pause" | "pauseSchedulerAndActions" => {
            h.rt.pause_node(n)?;
            return none();
        }
        "resume" | "resumeSchedulerAndActions" => {
            h.rt.resume_node(n)?;
            return none();
        }
        "scheduleUpdateWithPriorityLua" => {
            let hid = h.b.new_handler(lua, a.get(0).clone())?;
            if let Some(old) = h.rt.ext_mut(n)?.update.replace(hid) {
                h.b.drop_handler(lua, old);
            }
            let paused = !get_node(h, n)?.running;
            h.rt.scheduler.schedule_update(u64::from(this), a.i64_or(1, 0) as i32, paused);
            return none();
        }
        "scheduleUpdate" => {
            let paused = !get_node(h, n)?.running;
            h.rt.scheduler.schedule_update(u64::from(this), 0, paused);
            return none();
        }
        "unscheduleUpdate" => {
            h.rt.scheduler.unschedule_update(u64::from(this));
            if let Some(old) = h.rt.ext_mut(n)?.update.take() {
                h.b.drop_handler(lua, old);
            }
            return none();
        }
        "unscheduleAllSelectors" | "unscheduleAllCallbacks" => {
            h.rt.scheduler.unschedule_all_for(u64::from(this));
            return none();
        }
        "schedule" | "scheduleOnce" => {
            // Lua `node:schedule(fn, interval)` (3.x extension) / scheduleOnce(fn, delay).
            let hid = h.b.new_handler(lua, a.get(0).clone())?;
            let key = format!("script:{hid}");
            let paused = !get_node(h, n)?.running;
            if name == "scheduleOnce" {
                h.rt.scheduler.schedule(u64::from(this), &key, 0., 0, a.f32_or(1, 0.), paused);
            } else {
                h.rt.scheduler.schedule(u64::from(this), &key, a.f32_or(1, 0.), crate::scheduler::REPEAT_FOREVER, 0., paused);
            }
            vec![Value::Int(hid as i64)]
        }
        // quick-cocos2d-x 2.x `CCEventDispatcher` (a CCNode base class).
        "addScriptEventListener" => {
            let event = a.i64(0)?;
            let hid = h.b.new_handler(lua, a.get(1).clone())?;
            h.rt.quick.next_listener += 1;
            let id = h.rt.quick.next_listener;
            h.rt.ext_mut(n)?.script_listeners.entry(event).or_default().insert(id, hid);
            if event == crate::rt::node_event::ENTER_FRAME {
                let paused = !get_node(h, n)?.running;
                h.rt.scheduler.schedule_update(u64::from(this), 0, paused);
            }
            vec![Value::Int(id)]
        }
        "removeScriptEventListener" => {
            let (event, id) = (a.i64(0)?, a.i64(1)?);
            if let Some(hid) = h.rt.ext_mut(n)?.script_listeners.get_mut(&event).and_then(|m| m.remove(&id)) {
                h.b.drop_handler(lua, hid);
            }
            return none();
        }
        "removeAllScriptEventListenersForEvent" | "removeAllScriptEventListeners" => {
            let ext = h.rt.ext_mut(n)?;
            let removed: Vec<_> = if name == "removeAllScriptEventListeners" {
                std::mem::take(&mut ext.script_listeners).into_values().collect()
            } else {
                ext.script_listeners.remove(&a.i64(0)?).into_iter().collect()
            };
            for hid in removed.into_iter().flat_map(|m| m.into_values()) {
                h.b.drop_handler(lua, hid);
            }
            return none();
        }
        "hasScriptEventListener" => vec![Value::Bool(h.rt.ext(n)?.script_listeners.contains_key(&a.i64(0)?))],
        "registerScriptHandler" => {
            let hid = h.b.new_handler(lua, a.get(0).clone())?;
            if let Some(old) = h.rt.ext_mut(n)?.handler.replace(hid) {
                h.b.drop_handler(lua, old);
            }
            return none();
        }
        "unregisterScriptHandler" => {
            if let Some(old) = h.rt.ext_mut(n)?.handler.take() {
                h.b.drop_handler(lua, old);
            }
            return none();
        }
        "isRunning" => vec![Value::Bool(get_node(h, n)?.running)],
        "cleanup" => {
            h.rt.cleanup(cx!(h, lua), n)?;
            return none();
        }
        "onEnter" => {
            h.rt.on_enter(cx!(h, lua), n)?;
            return none();
        }
        "onExit" => {
            h.rt.on_exit(cx!(h, lua), n)?;
            return none();
        }
        "getEventDispatcher" => {
            let o = h.rt.singleton("EventDispatcher");
            vec![h.push(lua, o)]
        }
        "getScheduler" => {
            let o = h.rt.singleton("Scheduler");
            vec![h.push(lua, o)]
        }
        "getActionManager" => {
            let o = h.rt.singleton("ActionManager");
            vec![h.push(lua, o)]
        }
        "getDescription" => vec![Value::str(&format!("<{} | Tag = {}>", h.rt.class_of(this), get_node(h, n)?.tag))],
        "setPhysicsBody" => {
            let b = if a.is_obj(0) { Some(a.obj(0)?) } else { None };
            h.rt.set_physics_body(n, b)?;
            return none();
        }
        "getPhysicsBody" => {
            let b = h.rt.physics.by_node.get(&n).copied().unwrap_or(0);
            vec![h.push(lua, b)]
        }
        "getPhysicsWorld" => {
            let o = match h.rt.physics.world_objs.iter().find(|(_, s)| **s == n) {
                Some((o, _)) => *o,
                None if h.rt.physics.worlds.contains_key(&n) => {
                    let o = h.rt.new_object("PhysicsWorld", Obj::World(n));
                    h.rt.physics.world_objs.insert(o, n);
                    h.rt.object_mut(o)?.retained = 1;
                    o
                }
                None => 0,
            };
            vec![h.push(lua, o)]
        }
        _ => return content_method(h, lua, class, this, n, name, a),
    };
    Ok(Some(v))
}

fn relayout(h: &mut Hosted, n: NodeId, f: impl FnOnce(&mut Label)) -> Result<()> {
    if let Content::Label(l) = &mut h.rt.ext_mut(n)?.content {
        f(l);
    }
    h.rt.layout_label(n)?;
    // A label inside a MenuItemLabel resizes its item.
    if let Some(p) = h.rt.graph.get(n)?.parent
        && h.rt.item(p).is_ok_and(|i| i.label == Some(n))
    {
        let s = h.rt.graph.get(n)?.content_size();
        h.rt.graph.set_content_size(p, s)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn content_method(h: &mut Hosted, lua: &mut Lua, _class: &'static str, _this: ObjId, n: NodeId, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let content = h.rt.ext(n)?.content.clone();
    let none = Ok(Some(Vec::new()));
    match (&content, name) {
        // Sprite.
        (Content::Sprite(sp), _) if sp.nine.is_some() && let Some(r) = scale9_method(h, lua, n, &sp, name, a)? => Ok(Some(r)),
        (Content::Sprite(_), "setSpriteFrame" | "setDisplayFrame") => {
            let f = if a.is_str(0) { h.rt.frame_by_name(&a.str(0)?).with_context(|| format!("Invalid spriteFrameName: {}", a.str(0).unwrap_or_default()))? } else { a.obj(0)? };
            crate::rt::sprite::set_frame(h.rt, n, f)?;
            none
        }
        (Content::Sprite(_), "getSpriteFrame" | "displayFrame") => {
            let f = h.rt.graph.get(n)?.frame.unwrap_or(0);
            Ok(Some(vec![h.push(lua, f)]))
        }
        (Content::Sprite(_), "isFrameDisplayed") => {
            let f = a.obj(0)?;
            Ok(Some(vec![Value::Bool(h.rt.graph.get(n)?.frame == Some(f))]))
        }
        (Content::Sprite(_), "setTexture") => {
            let t = if a.is_str(0) { h.rt.add_image(&a.str(0)?)? } else { h.rt.texture_of(a.obj(0)?)? };
            if a.is_str(0) {
                h.rt.sprite_set_texture(n, t, None)?;
            } else {
                let obj = h.rt.texture(t)?.obj;
                let sp = h.rt.sprite_mut(n)?;
                sp.texture = Some(t);
                sp.texture_obj = Some(obj);
            }
            none
        }
        (Content::Sprite(sp), "getTexture") => {
            let o = sp.texture_obj.unwrap_or(0);
            Ok(Some(vec![h.push(lua, o)]))
        }
        (Content::Sprite(sp), "setTextureRect") => {
            let r = rect(lua, a.get(0))?;
            let rotated = a.bool_or(1, sp.rotated);
            let s = if a.is_table(2) { size(lua, a.get(2))? } else { r.size };
            h.rt.sprite_set_rect(n, r, rotated, s)?;
            none
        }
        (Content::Sprite(sp), "getTextureRect") => Ok(Some(vec![rect_value(lua, sp.rect)?])),
        (Content::Sprite(_), "setFlippedX" | "setFlipX") => {
            h.rt.sprite_mut(n)?.flip_x = a.bool_or(0, true);
            none
        }
        (Content::Sprite(_), "setFlippedY" | "setFlipY") => {
            h.rt.sprite_mut(n)?.flip_y = a.bool_or(0, true);
            none
        }
        (Content::Sprite(sp), "isFlippedX" | "isFlipX") => Ok(Some(vec![Value::Bool(sp.flip_x)])),
        (Content::Sprite(sp), "isFlippedY" | "isFlipY") => Ok(Some(vec![Value::Bool(sp.flip_y)])),
        (Content::Sprite(_) | Content::Particles(_), "setBlendFunc") => {
            let (src, dst) = if a.is_table(0) { (fnum(lua, a.get(0), "src") as i64, fnum(lua, a.get(0), "dst") as i64) } else { (a.i64(0)?, a.i64(1)?) };
            let additive = dst == 1;
            let _ = src;
            match &mut h.rt.ext_mut(n)?.content {
                Content::Sprite(s) => s.additive = additive,
                Content::Particles(p) => p.additive = additive,
                _ => {}
            }
            none
        }
        // SpriteBatchNode: one blend function for every sprite it draws.
        (Content::Plain, "setBlendFunc") => {
            let dst = if a.is_table(0) { fnum(lua, a.get(0), "dst") as i64 } else { a.i64(1)? };
            h.rt.ext_mut(n)?.batch_additive = dst == 1;
            none
        }
        (Content::Plain, "getBlendFunc") => {
            let dst = if h.rt.ext(n)?.batch_additive { 1 } else { 771 };
            Ok(Some(vec![table(lua, &[("src", Value::Int(if dst == 1 { 770 } else { 1 })), ("dst", Value::Int(dst))])?]))
        }
        (Content::Sprite(_) | Content::Particles(_), "getBlendFunc") => Ok(Some(vec![table(lua, &[("src", Value::Int(1)), ("dst", Value::Int(771))])?])),
        // Labels.
        (Content::Label(_), "setString" | "setText") => {
            let s = a.str_or(0, "");
            relayout(h, n, |l| l.text = s)?;
            none
        }
        (Content::Label(l), "getString" | "getText") => Ok(Some(vec![Value::str(&l.text)])),
        (Content::Label(l), "getStringLength") => Ok(Some(vec![Value::Int(l.text.chars().count() as i64)])),
        (Content::Label(_), "setTextColor" | "setFontFillColor") => {
            let c = color(lua, a.get(0))?;
            relayout(h, n, |l| l.text_color = c)?;
            none
        }
        (Content::Label(l), "getTextColor") => Ok(Some(vec![color_value(lua, c3b(l.text_color), Some(l.text_color[3]))?])),
        (Content::Label(_), "enableShadow") => {
            let c = if a.is_table(0) { color(lua, a.get(0))? } else { [0, 0, 0, 255] };
            let off = if a.is_table(1) { size(lua, a.get(1))? } else { Size::new(2., -2.) };
            relayout(h, n, |l| l.shadow = Some((c, [off.width, off.height])))?;
            none
        }
        (Content::Label(_), "enableOutline" | "enableStroke") => {
            let c = if a.is_table(0) { color(lua, a.get(0))? } else { [0, 0, 0, 255] };
            let w = a.f32_or(1, 1.).max(1.);
            relayout(h, n, |l| l.outline = Some((c, w)))?;
            none
        }
        (Content::Label(_), "disableEffect" | "disableShadow" | "disableStroke") => {
            relayout(h, n, |l| {
                l.shadow = None;
                l.outline = None;
            })?;
            none
        }
        (Content::Label(_), "enableGlow") => {
            h.rt.warn_once("Label glow is not drawn");
            none
        }
        (Content::Label(_), "setDimensions") => {
            let s = if a.is_table(0) { size(lua, a.get(0))? } else { Size::new(a.f32(0)?, a.f32(1)?) };
            relayout(h, n, |l| l.dimensions = s)?;
            none
        }
        (Content::Label(l), "getDimensions") => Ok(Some(vec![size_value(lua, l.dimensions)?])),
        (Content::Label(_), "setWidth") => {
            let w = a.f32(0)?;
            relayout(h, n, |l| l.dimensions.width = w)?;
            none
        }
        (Content::Label(_), "setHeight") => {
            let v = a.f32(0)?;
            relayout(h, n, |l| l.dimensions.height = v)?;
            none
        }
        (Content::Label(_), "setMaxLineWidth") => {
            let v = a.f32(0)?;
            relayout(h, n, |l| l.max_line_width = v)?;
            none
        }
        (Content::Label(_), "setHorizontalAlignment") => {
            let v = a.i64(0)?;
            relayout(h, n, |l| l.h_align = v)?;
            none
        }
        (Content::Label(_), "setVerticalAlignment") => {
            let v = a.i64(0)?;
            relayout(h, n, |l| l.v_align = v)?;
            none
        }
        (Content::Label(_), "setAlignment") => {
            let (x, y) = (a.i64(0)?, a.i64_or(1, 0));
            relayout(h, n, |l| {
                l.h_align = x;
                l.v_align = y;
            })?;
            none
        }
        (Content::Label(l), "getHorizontalAlignment") => Ok(Some(vec![Value::Int(l.h_align)])),
        (Content::Label(_), "setSystemFontSize" | "setFontSize") => {
            let v = a.f32(0)?;
            relayout(h, n, |l| l.size = v)?;
            none
        }
        (Content::Label(l), "getSystemFontSize" | "getFontSize") => Ok(Some(vec![num(l.size)])),
        (Content::Label(_), "setSystemFontName" | "setFontName") => {
            let v = a.str(0)?;
            let ttf = h.rt.files.resolve(&v).is_some_and(|f| f.to_ascii_lowercase().ends_with(".ttf"));
            relayout(h, n, |l| {
                l.source = if ttf { Source::Ttf(v.clone()) } else { Source::System };
                l.font_name = v;
            })?;
            none
        }
        (Content::Label(l), "getSystemFontName" | "getFontName") => Ok(Some(vec![Value::str(&l.font_name)])),
        (Content::Label(_), "setTTFConfig") => {
            let cfg = a.get(0).clone();
            let file = String::from_utf8_lossy(field(lua, &cfg, "fontFilePath").as_bytes().unwrap_or(b"")).into_owned();
            let sz = field(lua, &cfg, "fontSize").as_f64().unwrap_or(12.) as f32;
            relayout(h, n, |l| {
                l.source = Source::Ttf(file.clone());
                l.font_name = file;
                l.size = sz;
            })?;
            Ok(Some(vec![Value::Bool(true)]))
        }
        (Content::Label(_), "setBMFontFilePath" | "setFntFile") => {
            let f = h.rt.bm_font(&a.str(0)?)?;
            relayout(h, n, |l| l.source = Source::Bm(f))?;
            Ok(Some(vec![Value::Bool(true)]))
        }
        (Content::Label(_), "setLineHeight") => {
            let v = a.f32(0)?;
            relayout(h, n, |l| l.line_height = Some(v))?;
            none
        }
        (Content::Label(_), "setAdditionalKerning") => {
            let v = a.f32(0)?;
            relayout(h, n, |l| l.additional_kerning = v)?;
            none
        }
        (Content::Label(l), "getLineHeight") => Ok(Some(vec![num(l.line_height.unwrap_or(l.size))])),
        // Menus.
        (Content::Menu(_), "alignItemsVertically" | "alignItemsVerticallyWithPadding" | "alignItemsHorizontally" | "alignItemsHorizontallyWithPadding") => {
            let padding = a.f32_or(0, 5.);
            let kids = h.rt.graph.children(n)?.to_vec();
            let vertical = name.starts_with("alignItemsVertically");
            let extent = |g: &crate::node::Node| if vertical { g.content_size().height * g.scale_y } else { g.content_size().width * g.scale_x };
            let mut total = -padding;
            for c in &kids {
                total += extent(h.rt.graph.get(*c)?) + padding;
            }
            let mut at = if vertical { total / 2. } else { -total / 2. };
            for c in kids {
                let e = extent(h.rt.graph.get(c)?);
                if vertical {
                    h.rt.graph.set_position(c, Vec2::new(0., at - e / 2.))?;
                    at -= e + padding;
                } else {
                    h.rt.graph.set_position(c, Vec2::new(at + e / 2., 0.))?;
                    at += e + padding;
                }
            }
            none
        }
        (Content::Menu(_), "setEnabled") => {
            if let Content::Menu(m) = &mut h.rt.ext_mut(n)?.content {
                m.enabled = a.bool_or(0, true);
            }
            none
        }
        (Content::Menu(m), "isEnabled") => Ok(Some(vec![Value::Bool(m.enabled)])),
        (Content::Menu(_), "setHandlerPriority" | "setTouchPriority" | "setSwallowsTouches") => none,
        (Content::MenuItem(item), "setFontSize" | "setFontSizeObj" | "setFontName" | "setFontNameObj") if item.label.is_some() => {
            let ln = item.label.expect("checked");
            if name.starts_with("setFontSize") {
                let v = a.f32(0)?;
                relayout(h, ln, |l| l.size = v)?;
            } else {
                let v = a.str(0)?;
                relayout(h, ln, |l| l.font_name = v)?;
            }
            let size = h.rt.graph.get(ln)?.content_size();
            h.rt.graph.set_content_size(n, size)?;
            none
        }
        (Content::MenuItem(_), "registerScriptTapHandler") => {
            let hid = h.b.new_handler(lua, a.get(0).clone())?;
            if let Some(old) = h.rt.item_mut(n)?.handler.replace(hid) {
                h.b.drop_handler(lua, old);
            }
            none
        }
        (Content::MenuItem(_), "unregisterScriptTapHandler") => {
            if let Some(old) = h.rt.item_mut(n)?.handler.take() {
                h.b.drop_handler(lua, old);
            }
            none
        }
        (Content::MenuItem(_), "setEnabled") => {
            let on = a.bool_or(0, true);
            let item = h.rt.item_mut(n)?;
            item.enabled = on;
            let kind = item.kind.clone();
            let label = item.label;
            if kind == ItemKind::Sprite {
                h.rt.update_item_images(n)?;
            }
            if kind == ItemKind::Label
                && let Some(l) = label
            {
                let item = h.rt.item(n)?.clone();
                if on {
                    h.rt.graph.set_color(l, item.color_backup)?;
                } else {
                    let c = h.rt.graph.get(l)?.color();
                    h.rt.item_mut(n)?.color_backup = c;
                    h.rt.graph.set_color(l, item.disabled_color)?;
                }
            }
            if kind == ItemKind::Toggle {
                for s in h.rt.item(n)?.sub_items.clone() {
                    if let Ok(i) = h.rt.item_mut(s) {
                        i.enabled = on;
                    }
                }
            }
            none
        }
        (Content::MenuItem(i), "isEnabled") => Ok(Some(vec![Value::Bool(i.enabled)])),
        (Content::MenuItem(i), "isSelected") => Ok(Some(vec![Value::Bool(i.selected)])),
        (Content::MenuItem(_), "selected") => {
            h.rt.item_selected(n, true)?;
            none
        }
        (Content::MenuItem(_), "unselected") => {
            h.rt.item_selected(n, false)?;
            none
        }
        (Content::MenuItem(_), "activate") => {
            h.rt.item_activate(cx!(h, lua), n)?;
            none
        }
        (Content::MenuItem(_), "rect") => {
            let r = h.rt.graph.bounding_box(n)?;
            Ok(Some(vec![rect_value(lua, r)?]))
        }
        (Content::MenuItem(_), "setNormalImage" | "setSelectedImage" | "setDisabledImage" | "setNormalSpriteFrame" | "setSelectedSpriteFrame" | "setDisabledSpriteFrame") => {
            let slot = if name.contains("Normal") { 0 } else if name.contains("Selected") { 1 } else { 2 };
            let img = if name.ends_with("SpriteFrame") {
                let s = h.rt.new_node("Sprite", Content::Sprite(Sprite::default()));
                crate::rt::sprite::set_frame(h.rt, s.1, a.obj(0)?)?;
                Some(s.1)
            } else if a.is_obj(0) {
                Some(node_arg(h, a, 0)?)
            } else {
                None
            };
            set_item_image(h, n, slot, img)?;
            none
        }
        (Content::MenuItem(i), "getNormalImage" | "getSelectedImage" | "getDisabledImage") => {
            let slot = if name.contains("Normal") { 0 } else if name.contains("Selected") { 1 } else { 2 };
            let o = i.images[slot].map_or(0, |x| h.rt.obj_of(x));
            Ok(Some(vec![h.push(lua, o)]))
        }
        (Content::MenuItem(i), "getLabel") => {
            let o = i.label.map_or(0, |x| h.rt.obj_of(x));
            Ok(Some(vec![h.push(lua, o)]))
        }
        (Content::MenuItem(i), "setString") => {
            if let Some(l) = i.label {
                let s = a.str_or(0, "");
                relayout(h, l, |x| x.text = s)?;
            }
            none
        }
        (Content::MenuItem(_), "setDisabledColor") => {
            let c = c3b(color(lua, a.get(0))?);
            h.rt.item_mut(n)?.disabled_color = c;
            none
        }
        (Content::MenuItem(_), "setSelectedIndex") => {
            h.rt.toggle_select(n, a.i64(0)?.max(0) as usize)?;
            none
        }
        (Content::MenuItem(i), "getSelectedIndex") => Ok(Some(vec![Value::Int(i.selected_index as i64)])),
        (Content::MenuItem(i), "getSelectedItem") => {
            let o = i.sub_items.get(i.selected_index).map_or(0, |x| h.rt.obj_of(*x));
            Ok(Some(vec![h.push(lua, o)]))
        }
        (Content::MenuItem(_), "addSubItem") => {
            let s = node_arg(h, a, 0)?;
            h.rt.item_mut(n)?.sub_items.push(s);
            none
        }
        // Colour layers.
        (Content::Color(_), "changeWidth" | "setWidth") => {
            let s = h.rt.graph.get(n)?.content_size();
            h.rt.graph.set_content_size(n, Size::new(a.f32(0)?, s.height))?;
            none
        }
        (Content::Color(_), "changeHeight" | "setHeight") => {
            let s = h.rt.graph.get(n)?.content_size();
            h.rt.graph.set_content_size(n, Size::new(s.width, a.f32(0)?))?;
            none
        }
        (Content::Color(_), "changeWidthAndHeight") => {
            h.rt.graph.set_content_size(n, Size::new(a.f32(0)?, a.f32(1)?))?;
            none
        }
        (Content::Plain | Content::Color(_), "registerScriptTouchHandler") => {
            let hid = h.b.new_handler(lua, a.get(0).clone())?;
            let t = (hid, a.bool_or(1, false), a.i64_or(2, 0) as i32, a.bool_or(3, false));
            if let Some(old) = h.rt.ext_mut(n)?.touch_script.replace(t) {
                h.b.drop_handler(lua, old.0);
            }
            if h.rt.ext(n)?.touch_enabled {
                h.rt.layer_touch(n, true)?;
            }
            none
        }
        (Content::Plain | Content::Color(_), "unregisterScriptTouchHandler") => {
            if let Some(old) = h.rt.ext_mut(n)?.touch_script.take() {
                h.b.drop_handler(lua, old.0);
            }
            h.rt.layer_touch(n, false)?;
            none
        }
        (Content::Plain | Content::Color(_), "setTouchEnabled" | "setIsTouchEnabled") => {
            h.rt.layer_touch(n, a.bool_or(0, true))?;
            none
        }
        (Content::Plain | Content::Color(_), "isTouchEnabled" | "getIsTouchEnabled") => Ok(Some(vec![Value::Bool(h.rt.ext(n)?.touch_enabled)])),
        (Content::Plain | Content::Color(_), "setKeypadEnabled" | "setKeyboardEnabled" | "setAccelerometerEnabled" | "setTouchMode" | "setTouchPriority" | "setSwallowsTouches" | "registerScriptKeypadHandler" | "registerScriptAccelerateHandler") => {
            h.rt.warn_once(format!("Layer:{name} is not implemented"));
            none
        }
        // Tiled maps.
        (Content::Map, "getLayer" | "layerNamed") => {
            let c = h.rt.graph.child_by_name(n, &a.str(0)?)?;
            let o = c.map_or(0, |c| h.rt.obj_of(c));
            Ok(Some(vec![h.push(lua, o)]))
        }
        (Content::Map, "getMapSize") => {
            let m = h.rt.maps.get(&n).context("TMX map data")?;
            let s = Size::new(m.size[0] as f32, m.size[1] as f32);
            Ok(Some(vec![size_value(lua, s)?]))
        }
        (Content::Map, "getTileSize") => {
            let s = h.rt.maps.get(&n).context("TMX map data")?.tile;
            Ok(Some(vec![size_value(lua, s)?]))
        }
        (Content::Map, "getMapOrientation") => Ok(Some(vec![Value::Int(h.rt.maps.get(&n).map_or(0, |m| m.orientation))])),
        (Content::Map, "getProperty") => {
            let v = h.rt.maps.get(&n).and_then(|m| m.properties.get(&a.str(0).unwrap_or_default()).cloned());
            Ok(Some(vec![v.map_or(Value::Nil, |s| Value::str(&s))]))
        }
        (Content::Map, "getObjectGroup" | "objectGroupNamed") => {
            let want = a.str(0)?;
            let g = h.rt.maps.get(&n).and_then(|m| m.groups.iter().find(|g| g.name == want).cloned());
            let Some(g) = g else { return Ok(Some(vec![Value::Nil])) };
            // Object groups are handed over as plain tables of their objects.
            let mut objs = Vec::new();
            for o in &g.objects {
                let t = lua.new_table();
                for (k, v) in o {
                    let val = crysirror_lua::value::parse_number(v).unwrap_or_else(|| Value::str(v));
                    lua.set_field(t, k, val)?;
                }
                objs.push(Value::Table(t));
            }
            let objects = list(lua, objs)?;
            let gt = table(lua, &[("name", Value::str(&g.name)), ("objects", objects)])?;
            h.rt.warn_once("TMXObjectGroup is a plain table (getObjects/getObject via fields)");
            Ok(Some(vec![gt]))
        }
        (Content::Tiles(t), "getTileGIDAt" | "tileGIDAt") => {
            let p = point(lua, a.get(0))?;
            Ok(Some(vec![Value::Int(t.gid(p.x as u32, p.y as u32).into())]))
        }
        (Content::Tiles(t), "getLayerSize" | "getMapSize") => Ok(Some(vec![size_value(lua, Size::new(t.cols as f32, t.rows as f32))?])),
        (Content::Tiles(t), "getMapTileSize") => Ok(Some(vec![size_value(lua, t.map_tile)?])),
        (Content::Tiles(t), "getLayerName") => Ok(Some(vec![Value::str(&t.name)])),
        (Content::Tiles(t), "getPositionAt" | "positionAt") => {
            let p = point(lua, a.get(0))?;
            Ok(Some(vec![point_value(lua, t.position_at(p.x as u32, p.y as u32))?]))
        }
        (Content::Tiles(t), "getProperty") => Ok(Some(vec![t.properties.get(&a.str(0)?).map_or(Value::Nil, |s| Value::str(s))])),
        (Content::Tiles(_), "setTileGID" | "removeTileAt") => {
            let (gid, p) = if name == "setTileGID" { (a.i64(0)? as u32, point(lua, a.get(1))?) } else { (0, point(lua, a.get(0))?) };
            if let Content::Tiles(t) = &mut h.rt.ext_mut(n)?.content
                && (p.x as u32) < t.cols
                && (p.y as u32) < t.rows
            {
                let i = (p.y as u32 * t.cols + p.x as u32) as usize;
                t.gids[i] = gid;
            }
            none
        }
        // Particles.
        (Content::Particles(_), _) => particle_method(h, lua, n, name, a),
        // Progress timers.
        (Content::Progress(_), "setPercentage" | "setType" | "setMidpoint" | "setBarChangeRate" | "setReverseDirection" | "setReverseProgress") => {
            let v = a.get(0).clone();
            let pv = if matches!(v, Value::Table(_)) { point(lua, &v)? } else { Vec2::ZERO };
            if let Content::Progress(p) = &mut h.rt.ext_mut(n)?.content {
                match name {
                    "setPercentage" => p.percentage = a.f32(0)?.clamp(0., 100.),
                    "setType" => p.kind = a.i64(0)?,
                    "setMidpoint" => p.midpoint = pv,
                    "setBarChangeRate" => p.bar_rate = pv,
                    _ => p.reverse = a.bool_or(0, true),
                }
            }
            none
        }
        (Content::Progress(p), "getPercentage") => Ok(Some(vec![num(p.percentage)])),
        (Content::Progress(p), "getSprite") => {
            let o = p.sprite.map_or(0, |s| h.rt.obj_of(s));
            Ok(Some(vec![h.push(lua, o)]))
        }
        // Drawing.
        (Content::Draw(_), "clear") => {
            h.rt.ext_mut(n)?.content = Content::Draw(Vec::new());
            none
        }
        (Content::Draw(_), _) if name.starts_with("draw") => {
            use crate::rt::draw;
            let c4 = |i: usize| color4f(lua, a.get(i));
            let pts = |i: usize| -> Result<Vec<Vec2>> { array(lua, a.get(i)).iter().map(|v| point(lua, v)).collect() };
            let mut tris = Vec::new();
            match name {
                "drawDot" => draw::dot(point(lua, a.get(0))?, a.f32(1)?, c4(2)?, &mut tris),
                "drawSegment" => draw::segment(point(lua, a.get(0))?, point(lua, a.get(1))?, a.f32(2)?, c4(3)?, &mut tris),
                "drawLine" => draw::line(point(lua, a.get(0))?, point(lua, a.get(1))?, c4(2)?, &mut tris),
                "drawPoint" => draw::dot(point(lua, a.get(0))?, a.f32(1)? / 2., c4(2)?, &mut tris),
                "drawPoints" => {
                    let (size, ci) = if a.is_num(2) { (a.f32(2)?, 3) } else { (1., 2) };
                    for p in pts(0)? {
                        draw::dot(p, size / 2., c4(ci)?, &mut tris);
                    }
                }
                "drawSolidRect" => {
                    let (o, d) = (point(lua, a.get(0))?, point(lua, a.get(1))?);
                    draw::fan(&[o, Vec2::new(d.x, o.y), d, Vec2::new(o.x, d.y)], c4(2)?, &mut tris);
                }
                "drawRect" => {
                    let corners = if a.n() >= 5 { vec![point(lua, a.get(0))?, point(lua, a.get(1))?, point(lua, a.get(2))?, point(lua, a.get(3))?] } else {
                        let (o, d) = (point(lua, a.get(0))?, point(lua, a.get(1))?);
                        vec![o, Vec2::new(d.x, o.y), d, Vec2::new(o.x, d.y)]
                    };
                    draw::polyline(&corners, true, c4(a.n() - 1)?, &mut tris);
                }
                "drawPoly" => draw::polyline(&pts(0)?, a.bool_or(2, false), c4(3)?, &mut tris),
                "drawPolygon" => {
                    let fill = c4(2)?;
                    draw::polygon(&pts(0)?, fill, a.f32_or(3, 0.), if a.is_table(4) { c4(4)? } else { fill }, &mut tris);
                }
                "drawSolidPoly" => draw::fan(&pts(0)?, c4(2)?, &mut tris),
                "drawTriangle" => draw::fan(&[point(lua, a.get(0))?, point(lua, a.get(1))?, point(lua, a.get(2))?], c4(3)?, &mut tris),
                "drawCircle" | "drawSolidCircle" => {
                    // (center, radius, angle, segments, [drawLineToCenter,] [scaleX, scaleY,] color)
                    let (center, radius, angle, segs) = (point(lua, a.get(0))?, a.f32(1)?, a.f32_or(2, 0.), a.i64_or(3, 32) as u32);
                    let last = a.n() - 1;
                    let line_to_center = name == "drawCircle" && matches!(a.get(4), Value::Bool(true));
                    let first_scale = if name == "drawCircle" { 5 } else { 4 };
                    let (sx, sy) = if last > first_scale + 1 { (a.f32_or(first_scale, 1.), a.f32_or(first_scale + 1, 1.)) } else { (1., 1.) };
                    let ring = draw::circle_points(center, radius, angle, segs, sx, sy);
                    if name == "drawSolidCircle" {
                        draw::fan(&ring, c4(last)?, &mut tris);
                    } else {
                        draw::polyline(&ring, true, c4(last)?, &mut tris);
                        if line_to_center {
                            draw::line(ring[0], center, c4(last)?, &mut tris);
                        }
                    }
                }
                "drawQuadBezier" | "drawQuadraticBezier" => {
                    let p = draw::quad_bezier(point(lua, a.get(0))?, point(lua, a.get(1))?, point(lua, a.get(2))?, a.i64(3)? as u32);
                    draw::polyline(&p, false, c4(4)?, &mut tris);
                }
                "drawCubicBezier" => {
                    let p = draw::cubic_bezier(point(lua, a.get(0))?, point(lua, a.get(1))?, point(lua, a.get(2))?, point(lua, a.get(3))?, a.i64(4)? as u32);
                    draw::polyline(&p, false, c4(5)?, &mut tris);
                }
                _ => return Ok(None),
            }
            if let Content::Draw(list) = &mut h.rt.ext_mut(n)?.content {
                list.extend(tris);
            }
            none
        }
        (Content::Color(Some(_)), "setStartColor" | "setEndColor" | "setStartOpacity" | "setEndOpacity" | "setVector" | "setCompressedInterpolation") => {
            let c = if a.is_table(0) { Some(color(lua, a.get(0))?) } else { None };
            let v = if a.is_table(0) { point(lua, a.get(0)).ok() } else { None };
            if name == "setStartColor" && let Some(c) = c {
                h.rt.graph.set_color(n, c3b(c))?;
            }
            if let Content::Color(Some(g)) = &mut h.rt.ext_mut(n)?.content {
                match name {
                    "setStartColor" => {}
                    "setEndColor" => {
                        let c = c.unwrap_or([0; 4]);
                        g.end = [c[0], c[1], c[2], g.end[3]];
                    }
                    "setStartOpacity" => g.start[3] = a.i64(0)?.clamp(0, 255) as u8,
                    "setEndOpacity" => g.end[3] = a.i64(0)?.clamp(0, 255) as u8,
                    "setVector" => g.vector = v.unwrap_or(g.vector),
                    _ => g.compressed = a.bool_or(0, true),
                }
            }
            none
        }
        (Content::Color(Some(g)), "getStartOpacity") => Ok(Some(vec![Value::Int(g.start[3].into())])),
        (Content::Color(Some(g)), "getEndOpacity") => Ok(Some(vec![Value::Int(g.end[3].into())])),
        (Content::Color(Some(g)), "getVector") => Ok(Some(vec![point_value(lua, g.vector)?])),
        (Content::Color(Some(g)), "getEndColor") => Ok(Some(vec![color_value(lua, c3b(g.end), None)?])),
        (Content::Color(Some(_)), "getStartColor") => {
            let c = h.rt.graph.get(n)?.color();
            Ok(Some(vec![color_value(lua, c, None)?]))
        }
        (Content::Clip { .. }, "setStencil" | "setAlphaThreshold" | "setInverted") => {
            let stencil = if name == "setStencil" { Some(node_arg(h, a, 0)?) } else { None };
            if let Content::Clip { stencil: s, alpha_threshold, inverted } = &mut h.rt.ext_mut(n)?.content {
                match name {
                    "setStencil" => *s = stencil,
                    "setAlphaThreshold" => *alpha_threshold = a.f32(0)?,
                    _ => *inverted = a.bool_or(0, true),
                }
            }
            none
        }
        (Content::Clip { stencil, .. }, "getStencil") => {
            let o = stencil.map_or(0, |s| h.rt.obj_of(s));
            Ok(Some(vec![h.push(lua, o)]))
        }
        _ => Ok(None),
    }
}

fn particle_method(h: &mut Hosted, lua: &mut Lua, n: NodeId, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let pv = if a.is_table(0) { point(lua, a.get(0)).ok() } else { None };
    let cv = if a.is_table(0) { color(lua, a.get(0)).ok() } else { None };
    let tex = if name == "setTexture" { Some(if a.is_str(0) { h.rt.add_image(&a.str(0)?)? } else { h.rt.texture_of(a.obj(0)?)? }) } else { None };
    let Content::Particles(s) = &mut h.rt.ext_mut(n)?.content else { return Ok(None) };
    let f = |c: [u8; 4]| c.map(|v| v as f32 / 255.);
    let r = match name {
        "stopSystem" => {
            s.stop();
            Vec::new()
        }
        "resetSystem" => {
            s.reset();
            Vec::new()
        }
        "isActive" => vec![Value::Bool(s.active)],
        "setAutoRemoveOnFinish" => {
            s.auto_remove = a.bool_or(0, true);
            Vec::new()
        }
        "setPositionType" => {
            s.position_type = a.i64(0)?;
            Vec::new()
        }
        "setDuration" => {
            s.duration = a.f32(0)?;
            Vec::new()
        }
        "setEmissionRate" => {
            s.emission_rate = a.f32(0)?;
            Vec::new()
        }
        "setTotalParticles" => {
            s.total = a.i64(0)?.max(0) as usize;
            Vec::new()
        }
        "getParticleCount" => vec![Value::Int(s.particles.len() as i64)],
        "setLife" => {
            s.life = a.f32(0)?;
            Vec::new()
        }
        "setLifeVar" => {
            s.life_var = a.f32(0)?;
            Vec::new()
        }
        "setSpeed" => {
            s.speed = a.f32(0)?;
            Vec::new()
        }
        "setSpeedVar" => {
            s.speed_var = a.f32(0)?;
            Vec::new()
        }
        "setAngle" => {
            s.angle = a.f32(0)?;
            Vec::new()
        }
        "setAngleVar" => {
            s.angle_var = a.f32(0)?;
            Vec::new()
        }
        "setGravity" => {
            s.gravity = pv.unwrap_or_default();
            Vec::new()
        }
        "setPosVar" => {
            s.pos_var = pv.unwrap_or_default();
            Vec::new()
        }
        "setSourcePosition" => {
            s.source = pv.unwrap_or_default();
            Vec::new()
        }
        "setStartSize" => {
            s.start_size = a.f32(0)?;
            Vec::new()
        }
        "setEndSize" => {
            s.end_size = a.f32(0)?;
            Vec::new()
        }
        "setStartColor" => {
            s.start_color = f(cv.unwrap_or([255; 4]));
            Vec::new()
        }
        "setEndColor" => {
            s.end_color = f(cv.unwrap_or([255; 4]));
            Vec::new()
        }
        "setEmitterMode" => {
            s.mode = a.i64(0)?;
            Vec::new()
        }
        "setTexture" => {
            s.texture = tex;
            Vec::new()
        }
        _ => return Ok(None),
    };
    Ok(Some(r))
}

fn singleton_method(h: &mut Hosted, lua: &mut Lua, class: &str, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let none = || Ok(Some(Vec::new()));
    let v: Vec<Value> = match (class, name) {
        // Director.
        ("Director", "getWinSize" | "getVisibleSize") => {
            let s = if name == "getWinSize" { h.rt.director.win_size() } else { h.rt.director.visible_size() };
            vec![size_value(lua, s)?]
        }
        ("Director", "getWinSizeInPixels") => {
            let s = h.rt.director.win_size_in_pixels();
            vec![size_value(lua, s)?]
        }
        ("Director", "getVisibleOrigin") => {
            let p = h.rt.director.visible_origin();
            vec![point_value(lua, p)?]
        }
        ("Director", "getOpenGLView") => {
            let o = h.rt.singleton(if h.b.legacy { "EGLView" } else { "GLView" });
            vec![h.push(lua, o)]
        }
        ("Director", "setContentScaleFactor") => {
            h.rt.director.content_scale = a.f32(0)?.max(1.0e-3);
            return none();
        }
        ("Director", "getContentScaleFactor") => vec![num(h.rt.director.content_scale)],
        ("Director", "runWithScene") => {
            let s = node_arg(h, a, 0)?;
            h.rt.director.run_with_scene(s)?;
            return none();
        }
        ("Director", "replaceScene") => {
            let s = node_arg(h, a, 0)?;
            director::replace_scene(h.rt, cx!(h, lua), s)?;
            return none();
        }
        ("Director", "pushScene") => {
            let s = node_arg(h, a, 0)?;
            h.rt.director.push_scene(s);
            return none();
        }
        ("Director", "popScene") => {
            director::pop_scene(h.rt)?;
            return none();
        }
        ("Director", "popToRootScene") => {
            director::pop_to_level(h.rt, cx!(h, lua), 1)?;
            return none();
        }
        ("Director", "popToSceneStackLevel") => {
            director::pop_to_level(h.rt, cx!(h, lua), a.i64(0)?.max(0) as usize)?;
            return none();
        }
        ("Director", "getRunningScene") => {
            let o = h.rt.director.running.map_or(0, |n| h.rt.obj_of(n));
            vec![h.push(lua, o)]
        }
        ("Director", "getTextureCache") => {
            let o = h.rt.singleton("TextureCache");
            vec![h.push(lua, o)]
        }
        ("Director", "getScheduler") => {
            let o = h.rt.singleton("Scheduler");
            vec![h.push(lua, o)]
        }
        ("Director", "getEventDispatcher") => {
            let o = h.rt.singleton("EventDispatcher");
            vec![h.push(lua, o)]
        }
        ("Director", "getActionManager") => {
            let o = h.rt.singleton("ActionManager");
            vec![h.push(lua, o)]
        }
        ("Director", "setDisplayStats") => {
            h.rt.director.display_stats = a.bool_or(0, false);
            return none();
        }
        ("Director", "isDisplayStats") => vec![Value::Bool(h.rt.director.display_stats)],
        ("Director", "setAnimationInterval") => {
            h.rt.director.animation_interval = a.f64(0)?.max(1. / 240.);
            return none();
        }
        ("Director", "getAnimationInterval") => vec![Value::Num(h.rt.director.animation_interval)],
        ("Director", "pause") => {
            h.rt.director.paused = true;
            return none();
        }
        ("Director", "resume") => {
            h.rt.director.paused = false;
            return none();
        }
        ("Director", "isPaused") => vec![Value::Bool(h.rt.director.paused)],
        ("Director", "endToLua" | "end") => {
            h.rt.out.end = true;
            return none();
        }
        ("Director", "getTotalFrames") => vec![Value::Int(h.rt.frame_count as i64)],
        ("Director", "getDeltaTime") => vec![Value::Num(h.rt.director.animation_interval)],
        ("Director", "setProjection") => {
            h.rt.director.projection = a.i64(0)?;
            return none();
        }
        ("Director", "getProjection") => vec![Value::Int(h.rt.director.projection)],
        ("Director", "setDepthTest") => {
            h.rt.director.depth_test = a.bool_or(0, false);
            return none();
        }
        ("Director", "convertToGL" | "convertToUI") => {
            let p = point(lua, a.get(0))?;
            let r = if name == "convertToGL" { h.rt.director.to_gl(p.x * h.rt.director.scale.x + h.rt.director.viewport.origin.x, p.y * h.rt.director.scale.y) } else { h.rt.director.to_ui(p) };
            vec![point_value(lua, r)?]
        }
        ("Director", "setNotificationNode") => {
            h.rt.director.notification = if a.is_obj(0) { Some(node_arg(h, a, 0)?) } else { None };
            return none();
        }
        ("Director", "getNotificationNode") => {
            let o = h.rt.director.notification.map_or(0, |n| h.rt.obj_of(n));
            vec![h.push(lua, o)]
        }
        ("Director", "startAnimation" | "stopAnimation" | "purgeCachedData" | "setClearColor" | "setAlphaBlending" | "setDefaultValues" | "restart") => return none(),
        ("Director", "getSecondsPerFrame") => vec![Value::Num(h.rt.director.animation_interval)],
        ("Director", "isSendCleanupToScene") => vec![Value::Bool(h.rt.director.send_cleanup)],
        // GLView.
        ("GLView" | "EGLView", "getFrameSize") => {
            let s = h.rt.director.frame_size;
            vec![size_value(lua, s)?]
        }
        ("GLView" | "EGLView", "setFrameSize") => {
            h.rt.warn_once("GLView:setFrameSize keeps the host canvas size");
            return none();
        }
        ("GLView" | "EGLView", "setDesignResolutionSize") => {
            h.rt.director.set_design(a.f32(0)?, a.f32(1)?, director::Policy::from_code(a.i64_or(2, 0)));
            return none();
        }
        ("GLView" | "EGLView", "getDesignResolutionSize") => {
            let s = h.rt.director.design;
            vec![size_value(lua, s)?]
        }
        ("GLView" | "EGLView", "getVisibleSize") => {
            let s = h.rt.director.visible_size();
            vec![size_value(lua, s)?]
        }
        ("GLView" | "EGLView", "getVisibleOrigin") => {
            let p = h.rt.director.visible_origin();
            vec![point_value(lua, p)?]
        }
        ("GLView" | "EGLView", "getVisibleRect") => {
            let (o, s) = (h.rt.director.visible_origin(), h.rt.director.visible_size());
            vec![rect_value(lua, Rect::new(o.x, o.y, s.width, s.height))?]
        }
        ("GLView" | "EGLView", "getScaleX") => vec![num(h.rt.director.scale.x)],
        ("GLView" | "EGLView", "getScaleY") => vec![num(h.rt.director.scale.y)],
        ("GLView" | "EGLView", "getViewPortRect") => {
            let r = h.rt.director.viewport;
            vec![rect_value(lua, r)?]
        }
        ("GLView" | "EGLView", "isRetinaDisplay") => vec![Value::Bool(false)],
        ("GLView" | "EGLView", "setViewName" | "setIMEKeyboardState" | "setScissorInPoints" | "setViewPortInPoints") => return none(),
        ("GLView" | "EGLView", "getResolutionPolicy") => vec![Value::Int(h.rt.director.policy as i64)],
        // FileUtils.
        ("FileUtils", "addSearchPath") => {
            let p = a.str(0)?;
            h.rt.files.add_search_path(&p, a.bool_or(1, false));
            return none();
        }
        ("FileUtils", "getSearchPaths") => {
            let paths: Vec<Value> = h.rt.files.script_search_paths().iter().map(|p| Value::str(p)).collect();
            vec![list(lua, paths)?]
        }
        ("FileUtils", "setSearchPaths") => {
            let paths: Vec<String> = array(lua, a.get(0)).iter().filter_map(|v| v.as_bytes().map(|b| String::from_utf8_lossy(b).into_owned())).collect();
            h.rt.files.set_search_paths(&paths);
            return none();
        }
        ("FileUtils", "setSearchResolutionsOrder" | "addSearchResolutionsOrder") => {
            let mut order: Vec<String> = if name == "addSearchResolutionsOrder" { h.rt.files.resolutions.clone() } else { Vec::new() };
            if a.is_table(0) {
                order.extend(array(lua, a.get(0)).iter().filter_map(|v| v.as_bytes().map(|b| String::from_utf8_lossy(b).into_owned())));
            } else {
                order.insert(if a.bool_or(1, false) { 0 } else { order.len() }, a.str(0)?);
            }
            h.rt.files.set_resolutions(&order);
            return none();
        }
        ("FileUtils", "getSearchResolutionsOrder") => {
            let r: Vec<Value> = h.rt.files.resolutions.iter().map(|p| Value::str(p)).collect();
            vec![list(lua, r)?]
        }
        ("FileUtils", "fullPathForFilename") => {
            let f = a.str(0)?;
            vec![Value::str(&h.rt.files.resolve(&f).map(|r| format!("/{r}")).unwrap_or(f))]
        }
        ("FileUtils", "isFileExist") => {
            let f = a.str(0)?;
            vec![Value::Bool(h.rt.files.resolve(&f).is_some())]
        }
        ("FileUtils", "isDirectoryExist") => {
            let f = a.str(0)?;
            vec![Value::Bool(h.rt.files.resolve_dir(&f).is_some())]
        }
        ("FileUtils", "getStringFromFile") => {
            let f = a.str(0)?;
            vec![match h.rt.files.read(&f) {
                Ok(b) => Value::bytes(&b),
                Err(_) => Value::str(""),
            }]
        }
        ("FileUtils", "getWritablePath") => vec![Value::str("/writable/")],
        // quick-cocos2d-x: the cache path falls back to the writable path.
        ("FileUtils", "getCachePath") => vec![Value::str(if h.rt.cache_path.is_empty() { "/writable/" } else { &h.rt.cache_path })],
        ("FileUtils", "setCachePath") => {
            let p = a.str(0)?;
            anyhow::ensure!(p.is_empty() || p.starts_with("/writable/"), "CCFileUtils:setCachePath({p}) outside the writable path");
            h.rt.cache_path = p;
            return none();
        }
        ("FileUtils", "getValueMapFromFile" | "getValueVectorFromFile") => {
            let f = a.str(0)?;
            let p = crate::plist::parse(&h.rt.files.read(&f)?)?;
            vec![plist_value(lua, &p)?]
        }
        ("FileUtils", "setPopupNotify" | "purgeCachedEntries" | "loadFilenameLookup") => return none(),
        ("FileUtils", "isPopupNotify") => vec![Value::Bool(false)],
        ("FileUtils", "isAbsolutePath") => vec![Value::Bool(a.str(0)?.starts_with('/'))],
        // UserDefault.
        ("UserDefault", "getBoolForKey") => vec![Value::Bool(h.rt.ud_bool(&a.str(0)?, a.bool_or(1, false)))],
        ("UserDefault", "getIntegerForKey") => vec![Value::Int(h.rt.ud_int(&a.str(0)?, a.i64_or(1, 0)))],
        ("UserDefault", "getFloatForKey" | "getDoubleForKey") => vec![Value::Num(h.rt.ud_float(&a.str(0)?, if a.get(1).is_nil() { 0. } else { a.f64(1)? }))],
        ("UserDefault", "getStringForKey") => vec![Value::str(&h.rt.ud_string(&a.str(0)?, &a.str_or(1, "")))],
        ("UserDefault", "setBoolForKey") => {
            let v = if a.bool_or(1, false) { "true" } else { "false" };
            h.rt.ud_set(&a.str(0)?, v.into());
            h.rt.ud_flush();
            return none();
        }
        ("UserDefault", "setIntegerForKey") => {
            h.rt.ud_set(&a.str(0)?, a.i64(1)?.to_string());
            h.rt.ud_flush();
            return none();
        }
        ("UserDefault", "setFloatForKey" | "setDoubleForKey") => {
            h.rt.ud_set(&a.str(0)?, format!("{:.6}", a.f64(1)?));
            h.rt.ud_flush();
            return none();
        }
        ("UserDefault", "setStringForKey") => {
            h.rt.ud_set(&a.str(0)?, a.str(1)?);
            h.rt.ud_flush();
            return none();
        }
        ("UserDefault", "deleteValueForKey") => {
            h.rt.user_default.values.remove(&a.str(0)?);
            h.rt.user_default.dirty = true;
            h.rt.ud_flush();
            return none();
        }
        ("UserDefault", "flush") => {
            h.rt.user_default.dirty = true;
            h.rt.ud_flush();
            return none();
        }
        // Sprite frames.
        ("SpriteFrameCache", "addSpriteFrames" | "addSpriteFramesWithFile") => {
            let tex = if a.is_str(1) { Some(h.rt.add_image(&a.str(1)?)?) } else if a.is_obj(1) { Some(h.rt.texture_of(a.obj(1)?)?) } else { None };
            h.rt.add_sprite_frames(&a.str(0)?, tex)?;
            return none();
        }
        ("SpriteFrameCache", "getSpriteFrame" | "getSpriteFrameByName" | "spriteFrameByName") => {
            let o = h.rt.frame_by_name(&a.str(0)?).unwrap_or(0);
            vec![h.push(lua, o)]
        }
        ("SpriteFrameCache", "addSpriteFrame") => {
            let f = a.obj(0)?;
            h.rt.frames.insert(a.str(1)?, f);
            return none();
        }
        ("SpriteFrameCache", "removeSpriteFrameByName") => {
            h.rt.frames.remove(&a.str(0)?);
            return none();
        }
        ("SpriteFrameCache", "removeSpriteFrames" | "removeUnusedSpriteFrames" | "removeSpriteFramesFromFile" | "removeSpriteFramesFromTexture") => {
            if name == "removeSpriteFrames" {
                h.rt.frames.clear();
            }
            return none();
        }
        // Textures.
        ("TextureCache", "addImage") => {
            let t = h.rt.add_image(&a.str(0)?)?;
            let o = h.rt.texture(t)?.obj;
            vec![h.push(lua, o)]
        }
        ("TextureCache", "addImageAsync") => {
            let t = h.rt.add_image(&a.str(0)?)?;
            if a.is_fn(1) {
                // The callback runs on a later frame, as the loading thread's
                // completion is polled by the scheduler.
                let hid = h.b.new_handler(lua, a.get(1).clone())?;
                let o = h.rt.texture(t)?.obj;
                h.rt.async_textures.push((hid, o));
            }
            return none();
        }
        ("TextureCache", "getTextureForKey") => {
            let key = a.str(0)?;
            let o = h.rt.files.resolve(&key).and_then(|r| h.rt.textures.by_key.get(&r).copied()).map_or(0, |t| h.rt.textures.list[t].obj);
            vec![h.push(lua, o)]
        }
        ("TextureCache", "removeTexture" | "removeTextureForKey" | "removeUnusedTextures" | "removeAllTextures" | "unbindAllImageAsync" | "unbindImageAsync") => return none(),
        ("TextureCache", "getCachedTextureInfo") => vec![Value::str("")],
        // Animations.
        ("AnimationCache", "addAnimation") => {
            let o = a.obj(0)?;
            h.rt.animations.insert(a.str(1)?, o);
            return none();
        }
        ("AnimationCache", "getAnimation" | "animationByName") => {
            let o = h.rt.animations.get(&a.str(0)?).copied().unwrap_or(0);
            vec![h.push(lua, o)]
        }
        ("AnimationCache", "removeAnimation") => {
            h.rt.animations.remove(&a.str(0)?);
            return none();
        }
        // Scheduler.
        ("Scheduler", "scheduleScriptFunc") => {
            let hid = h.b.new_handler(lua, a.get(0).clone())?;
            let id = h.rt.scheduler.schedule_script(hid, a.f32_or(1, 0.), a.bool_or(2, false));
            h.rt.script_entries.insert(id, hid);
            vec![Value::Int(id.into())]
        }
        ("Scheduler", "unscheduleScriptEntry") => {
            let id = a.i64(0)? as u32;
            h.rt.scheduler.unschedule_script(id);
            if let Some(hid) = h.rt.script_entries.remove(&id) {
                h.rt.dropped_handlers.push(hid);
            }
            return none();
        }
        ("Scheduler", "setTimeScale") => {
            h.rt.scheduler.time_scale = a.f32(0)?;
            return none();
        }
        ("Scheduler", "getTimeScale") => vec![num(h.rt.scheduler.time_scale)],
        // Event dispatcher.
        ("EventDispatcher", "addEventListenerWithSceneGraphPriority" | "addEventListenerWithFixedPriority") => {
            let Obj::Listener(l) = h.rt.object(a.obj(0)?)?.obj else { bail!("expected an EventListener") };
            if name.ends_with("SceneGraphPriority") {
                let node = node_arg(h, a, 1)?;
                h.rt.add_listener(l, Some(node), 0)?;
            } else {
                let p = a.i64(1)? as i32;
                anyhow::ensure!(p != 0, "0 priority is forbidden for fixed priority since it's used for scene graph based priority");
                h.rt.add_listener(l, None, p)?;
            }
            return none();
        }
        ("EventDispatcher", "removeEventListener") => {
            if let Obj::Listener(l) = h.rt.object(a.obj(0)?)?.obj {
                h.rt.events.unregister(l);
            }
            return none();
        }
        ("EventDispatcher", "removeEventListenersForTarget") => {
            let node = node_arg(h, a, 0)?;
            let ids: Vec<u32> = h.rt.events.listeners.iter().filter(|(_, l)| l.node == Some(node) && l.menu.is_none()).map(|(i, _)| *i).collect();
            for i in ids {
                h.rt.events.unregister(i);
            }
            return none();
        }
        ("EventDispatcher", "removeCustomEventListeners") => {
            let ev = a.str(0)?;
            let ids: Vec<u32> = h.rt.events.listeners.iter().filter(|(_, l)| l.kind == LKind::Custom(ev.clone())).map(|(i, _)| *i).collect();
            for i in ids {
                h.rt.events.unregister(i);
            }
            return none();
        }
        ("EventDispatcher", "removeAllEventListeners") => {
            let ids: Vec<u32> = h.rt.events.listeners.iter().filter(|(_, l)| l.menu.is_none()).map(|(i, _)| *i).collect();
            for i in ids {
                h.rt.events.unregister(i);
            }
            return none();
        }
        ("EventDispatcher", "setEnabled") => {
            h.rt.events.enabled = a.bool_or(0, true);
            return none();
        }
        ("EventDispatcher", "isEnabled") => vec![Value::Bool(h.rt.events.enabled)],
        ("EventDispatcher", "dispatchCustomEvent") => {
            h.rt.custom_event(cx!(h, lua), &a.str(0)?, None)?;
            return none();
        }
        ("EventDispatcher", "dispatchEvent") => {
            let e = a.obj(0)?;
            if let Obj::Event(ev) = &h.rt.object(e)?.obj {
                let n = ev.name.clone();
                h.rt.custom_event(cx!(h, lua), &n, None)?;
            }
            return none();
        }
        ("EventDispatcher", "pauseEventListenersForTarget" | "resumeEventListenersForTarget") => {
            let node = node_arg(h, a, 0)?;
            h.rt.events.resume_node(node, name.starts_with("resume"));
            return none();
        }
        ("ActionManager", "removeAllActionsFromTarget") => {
            let node = node_arg(h, a, 0)?;
            let e = h.rt.actions.remove_all(&mut h.rt.graph, node)?;
            h.rt.apply_effects(cx!(h, lua), e)?;
            return none();
        }
        ("ActionManager", "pauseTarget" | "resumeTarget") => {
            let node = node_arg(h, a, 0)?;
            h.rt.actions.pause(node, name == "pauseTarget");
            return none();
        }
        ("ActionManager", "addAction") => {
            let act = a.obj(0)?;
            let node = node_arg(h, a, 1)?;
            h.rt.run_action(cx!(h, lua), node, act)?;
            return none();
        }
        // Application.
        ("Application", "getTargetPlatform") => vec![Value::Int(h.rt.platform)],
        // The reported platform is a desktop one.
        ("Application", "is64BitIOSDevice") => vec![Value::Bool(false)],
        ("Application", "getCurrentLanguage") => vec![Value::Int(1)],
        ("Application", "getCurrentLanguageCode") => vec![Value::str("en")],
        ("Application", "openURL") => {
            h.rt.note(format!("Application:openURL({}) is not opened by the player", a.str_or(0, "")));
            vec![Value::Bool(false)]
        }
        ("Application", "getVersion") => vec![Value::str("")],
        ("Application", "setAnimationInterval") => {
            h.rt.director.animation_interval = a.f64(0)?.max(1. / 240.);
            return none();
        }
        // SimpleAudioEngine.
        ("SimpleAudioEngine", "playMusic" | "playBackgroundMusic") => {
            h.rt.play_music(&a.str(0)?, a.bool_or(1, false))?;
            return none();
        }
        ("SimpleAudioEngine", "stopMusic" | "stopBackgroundMusic") => {
            h.rt.stop_music();
            return none();
        }
        ("SimpleAudioEngine", "pauseMusic" | "pauseBackgroundMusic") => {
            h.rt.pause_music(true);
            return none();
        }
        ("SimpleAudioEngine", "resumeMusic" | "resumeBackgroundMusic") => {
            h.rt.pause_music(false);
            return none();
        }
        ("SimpleAudioEngine", "rewindMusic" | "rewindBackgroundMusic") => {
            if let Some(m) = h.rt.audio.music.clone() {
                h.rt.out.audio.push(crate::rt::audio::Command::Play { channel: crate::rt::audio::MUSIC, file: m, looping: true, gain: h.rt.audio.music_volume, pan: 0.5 });
            }
            return none();
        }
        ("SimpleAudioEngine", "isMusicPlaying" | "isBackgroundMusicPlaying") => vec![Value::Bool(h.rt.music_playing())],
        ("SimpleAudioEngine", "willPlayMusic" | "willPlayBackgroundMusic") => vec![Value::Bool(false)],
        ("SimpleAudioEngine", "getMusicVolume" | "getBackgroundMusicVolume") => vec![num(h.rt.audio.music_volume)],
        ("SimpleAudioEngine", "setMusicVolume" | "setBackgroundMusicVolume") => {
            h.rt.set_music_volume(a.f32(0)?);
            return none();
        }
        ("SimpleAudioEngine", "getEffectsVolume") => vec![num(h.rt.audio.effects_volume)],
        ("SimpleAudioEngine", "setEffectsVolume") => {
            h.rt.set_effects_volume(a.f32(0)?);
            return none();
        }
        ("SimpleAudioEngine", "playEffect") => {
            let id = h.rt.play_effect(&a.str(0)?, a.bool_or(1, false), a.f32_or(3, 0.), a.f32_or(4, 1.))?;
            vec![Value::Int(id.into())]
        }
        ("SimpleAudioEngine", "stopEffect" | "pauseEffect" | "resumeEffect") => {
            let op = &name[..name.len() - 6];
            h.rt.effect_command(Some(a.i64(0)? as u32), op);
            return none();
        }
        ("SimpleAudioEngine", "stopAllEffects" | "pauseAllEffects" | "resumeAllEffects") => {
            let op = &name[..name.find("All").unwrap_or(4)];
            h.rt.effect_command(None, op);
            return none();
        }
        ("SimpleAudioEngine", "preloadMusic" | "preloadBackgroundMusic" | "preloadEffect" | "unloadEffect" | "end") => return none(),
        _ => return Ok(None),
    };
    Ok(Some(v))
}

fn plist_value(lua: &mut Lua, p: &crate::plist::Plist) -> Result<Value> {
    use crate::plist::Plist;
    Ok(match p {
        Plist::Dict(d) => {
            let t = lua.new_table();
            for (k, v) in d {
                let v = plist_value(lua, v)?;
                lua.set_field(t, k, v)?;
            }
            Value::Table(t)
        }
        Plist::Array(a) => {
            let vals = a.iter().map(|v| plist_value(lua, v)).collect::<Result<Vec<_>>>()?;
            list(lua, vals)?
        }
        Plist::String(s) => Value::str(s),
        Plist::Integer(i) => Value::Int(*i),
        Plist::Real(r) => Value::Num(*r),
        Plist::Bool(b) => Value::Bool(*b),
        Plist::Data(d) => Value::bytes(d),
    })
}

fn action_method(h: &mut Hosted, lua: &mut Lua, this: ObjId, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let Obj::Action(act) = h.rt.object(this)?.obj.clone() else { unreachable!() };
    let class = h.rt.class_of(this);
    let v = match name {
        "setTag" => {
            if let Obj::Action(x) = &mut h.rt.object_mut(this)?.obj {
                x.tag = a.i64(0)? as i32;
            }
            Vec::new()
        }
        "getTag" => vec![Value::Int(act.tag.into())],
        "getDuration" => vec![num(act.duration)],
        "setDuration" => {
            if let Obj::Action(x) = &mut h.rt.object_mut(this)?.obj {
                x.duration = a.f32(0)?;
            }
            Vec::new()
        }
        "reverse" => {
            let r = act.reverse().with_context(|| format!("{class}::reverse is not defined upstream"))?;
            let o = h.rt.new_object(class, Obj::Action(Box::new(r)));
            vec![h.push(lua, o)]
        }
        "clone" | "copy" => {
            let o = h.rt.new_object(class, Obj::Action(act));
            vec![h.push(lua, o)]
        }
        "isDone" => vec![Value::Bool(!h.rt.actions.is_running_id(this))],
        "setSpeed" => {
            if let Obj::Action(x) = &mut h.rt.object_mut(this)?.obj
                && let Kind::Speed { speed, .. } = &mut x.kind
            {
                *speed = a.f32(0)?;
            }
            Vec::new()
        }
        "getSpeed" => match act.kind {
            Kind::Speed { speed, .. } => vec![num(speed)],
            _ => vec![num(1.)],
        },
        "setBezierParamer" => {
            if let Obj::Action(x) = &mut h.rt.object_mut(this)?.obj
                && let Kind::Ease { ease, .. } = &mut x.kind
            {
                *ease = Ease::Bezier([a.f32(0)?, a.f32(1)?, a.f32(2)?, a.f32(3)?]);
            }
            Vec::new()
        }
        "getTarget" | "getOriginalTarget" | "startWithTarget" | "stop" | "step" | "update" => {
            h.rt.warn_once(format!("Action:{name} on a template action has no running target"));
            Vec::new()
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

fn texture_method(h: &mut Hosted, lua: &mut Lua, t: usize, name: &str, _a: &A) -> Result<Option<Vec<Value>>> {
    let tex = h.rt.texture(t)?.clone();
    Ok(Some(match name {
        "getContentSize" => {
            let s = h.rt.texture_size(t)?;
            vec![size_value(lua, s)?]
        }
        "getContentSizeInPixels" => vec![size_value(lua, Size::new(tex.pixels[0] as f32, tex.pixels[1] as f32))?],
        "getPixelsWide" => vec![Value::Int(tex.pixels[0].into())],
        "getPixelsHigh" => vec![Value::Int(tex.pixels[1].into())],
        "setAntiAliasTexParameters" | "setAliasTexParameters" | "setTexParameters" | "generateMipmap" => Vec::new(),
        "getName" => vec![Value::Int(t as i64 + 1)],
        "hasPremultipliedAlpha" => vec![Value::Bool(true)],
        "getPath" => vec![Value::str(&tex.key)],
        _ => return Ok(None),
    }))
}

fn frame_method(h: &mut Hosted, lua: &mut Lua, this: ObjId, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let f = h.rt.frame(this)?.clone();
    Ok(Some(match name {
        "getRect" => vec![rect_value(lua, f.rect)?],
        "getRectInPixels" => vec![rect_value(lua, f.rect_px)?],
        "getOriginalSize" => vec![size_value(lua, f.original)?],
        "getOriginalSizeInPixels" => {
            let s = h.rt.content_scale();
            vec![size_value(lua, Size::new(f.original.width * s, f.original.height * s))?]
        }
        "getOffset" => vec![point_value(lua, f.offset)?],
        "isRotated" => vec![Value::Bool(f.rotated)],
        "getTexture" => {
            let o = h.rt.texture(f.texture)?.obj;
            vec![h.push(lua, o)]
        }
        "clone" => {
            let o = h.rt.new_object("SpriteFrame", Obj::Frame(f));
            vec![h.push(lua, o)]
        }
        "setRect" => {
            let r = rect(lua, a.get(0))?;
            let s = h.rt.content_scale();
            if let Obj::Frame(x) = &mut h.rt.object_mut(this)?.obj {
                x.rect = r;
                x.rect_px = Rect::new(r.origin.x * s, r.origin.y * s, r.size.width * s, r.size.height * s);
            }
            Vec::new()
        }
        _ => return Ok(None),
    }))
}

fn animation_method(h: &mut Hosted, lua: &mut Lua, this: ObjId, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let new_frame = match name {
        "addSpriteFrameWithFile" | "addSpriteFrameWithFileName" => {
            let t = h.rt.add_image(&a.str(0)?)?;
            let s = h.rt.texture_size(t)?;
            Some(h.rt.new_frame(t, Rect::new(0., 0., s.width, s.height), false, Vec2::ZERO, s, false))
        }
        "addSpriteFrameWithTexture" => {
            let t = h.rt.texture_of(a.obj(0)?)?;
            let r = rect(lua, a.get(1))?;
            Some(h.rt.new_frame(t, r, false, Vec2::ZERO, r.size, false))
        }
        "addSpriteFrame" => Some(a.obj(0)?),
        _ => None,
    };
    let Obj::Animation(anim) = &mut h.rt.object_mut(this)?.obj else { unreachable!() };
    let v = match name {
        "addSpriteFrame" | "addSpriteFrameWithFile" | "addSpriteFrameWithFileName" | "addSpriteFrameWithTexture" => {
            anim.frames.push((new_frame.expect("frame"), 1.));
            Vec::new()
        }
        "setDelayPerUnit" | "setDelay" => {
            anim.delay_per_unit = a.f32(0)?;
            Vec::new()
        }
        "getDelayPerUnit" => vec![num(anim.delay_per_unit)],
        "setRestoreOriginalFrame" => {
            anim.restore = a.bool_or(0, true);
            Vec::new()
        }
        "getRestoreOriginalFrame" => vec![Value::Bool(anim.restore)],
        "setLoops" => {
            anim.loops = a.i64(0)?.max(1) as u32;
            Vec::new()
        }
        "getLoops" => vec![Value::Int(anim.loops.into())],
        "getDuration" => vec![num(anim.frames.iter().map(|f| f.1).sum::<f32>() * anim.delay_per_unit)],
        "getTotalDelayUnits" => vec![num(anim.frames.iter().map(|f| f.1).sum::<f32>())],
        "clone" => {
            let c = anim.clone();
            let o = h.rt.new_object("Animation", Obj::Animation(c));
            vec![h.push(lua, o)]
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

fn listener_method(h: &mut Hosted, lua: &mut Lua, l: u32, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let v = match name {
        "registerScriptHandler" => {
            let hid = h.b.new_handler(lua, a.get(0).clone())?;
            let kind = handler_kind(lua, a.i64(1)?);
            let listener = h.rt.events.listeners.get_mut(&l).context("released event listener")?;
            if let Some(old) = listener.handlers.insert(kind, hid) {
                h.rt.dropped_handlers.push(old);
            }
            Vec::new()
        }
        "setSwallowTouches" => {
            h.rt.events.listeners.get_mut(&l).context("released event listener")?.swallow = a.bool_or(0, true);
            Vec::new()
        }
        "isSwallowTouches" => vec![Value::Bool(h.rt.events.listeners.get(&l).is_some_and(|x| x.swallow))],
        "setEnabled" => {
            h.rt.events.listeners.get_mut(&l).context("released event listener")?.enabled = a.bool_or(0, true);
            Vec::new()
        }
        "isEnabled" => vec![Value::Bool(h.rt.events.listeners.get(&l).is_some_and(|x| x.enabled))],
        "checkAvailable" => vec![Value::Bool(true)],
        "clone" => {
            let src = h.rt.events.listeners.get(&l).cloned().context("released event listener")?;
            let class = h.rt.class_of(src.obj);
            let o = h.rt.new_object(class, Obj::Static);
            let id = h.rt.events.new_listener(o, src.kind.clone());
            if let Some(x) = h.rt.events.listeners.get_mut(&id) {
                x.handlers = src.handlers.clone();
                x.swallow = src.swallow;
            }
            h.rt.object_mut(o)?.obj = Obj::Listener(id);
            vec![h.push(lua, o)]
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

fn touch_method(h: &mut Hosted, lua: &mut Lua, t: &events::Touch, name: &str) -> Result<Option<Vec<Value>>> {
    let ui = |p: Vec2| h.rt.director.to_ui(p);
    Ok(Some(match name {
        "getLocation" => vec![point_value(lua, t.point)?],
        "getPreviousLocation" => vec![point_value(lua, t.previous)?],
        "getStartLocation" => vec![point_value(lua, t.start)?],
        "getDelta" => vec![point_value(lua, t.point - t.previous)?],
        "getLocationInView" => vec![point_value(lua, t.view)?],
        "getPreviousLocationInView" => vec![point_value(lua, ui(t.previous))?],
        "getStartLocationInView" => vec![point_value(lua, ui(t.start))?],
        "getId" => vec![Value::Int(t.id.into())],
        _ => return Ok(None),
    }))
}

fn event_method(h: &mut Hosted, lua: &mut Lua, this: ObjId, e: &events::EventData, name: &str) -> Result<Option<Vec<Value>>> {
    Ok(Some(match name {
        "getCurrentTarget" => vec![h.push(lua, e.target.unwrap_or(0))],
        "stopPropagation" => {
            if let Obj::Event(x) = &mut h.rt.object_mut(this)?.obj {
                x.stopped = true;
            }
            Vec::new()
        }
        "isStopped" => vec![Value::Bool(e.stopped)],
        "getEventCode" => vec![Value::Int(e.code)],
        "getEventName" => vec![Value::str(&e.name)],
        "getType" => vec![Value::Int(match e.kind {
            "touch" => 0,
            "keyboard" => 1,
            "custom" => 7,
            _ => 2,
        })],
        "getTouches" => {
            let vals: Vec<Value> = e.touches.iter().map(|t| h.push(lua, *t)).collect();
            vec![list(lua, vals)?]
        }
        _ => return Ok(None),
    }))
}

#[allow(dead_code)]
fn to_arg(v: &Value) -> Arg {
    match v {
        Value::UserData(u) => Arg::Obj(*u),
        Value::Int(i) => Arg::Int(*i),
        Value::Num(n) => Arg::Num(*n),
        Value::Bool(b) => Arg::Bool(*b),
        Value::Str(s) => Arg::Str(String::from_utf8_lossy(s).into_owned()),
        _ => Arg::Nil,
    }
}

fn material_offset(lua: &Lua, a: &A, i: usize) -> Result<Vec2> {
    // (..., material, offset): the offset follows the material table.
    if a.is_table(i + 1) { point(lua, a.get(i + 1)) } else { Ok(Vec2::ZERO) }
}

fn points_arg(lua: &Lua, v: &Value) -> Result<Vec<Vec2>> {
    array(lua, v).iter().map(|p| point(lua, p)).collect()
}

fn physics_static(h: &mut Hosted, lua: &mut Lua, class: &'static str, name: &str, a: &A) -> Result<Option<ObjId>> {
    use crate::rt::physics::{Geometry, Shape};
    let geometry = match (class, name) {
        ("PhysicsBody", "create") => {
            let b = h.rt.new_body(Vec::new());
            if a.is_num(0) {
                h.rt.body_mut(b)?.mass = a.f32(0)?;
            }
            return Ok(Some(b));
        }
        ("PhysicsBody", "createBox") | ("PhysicsShapeBox", "create") => Geometry::Polygon { points: Shape::box_points(size(lua, a.get(0))?, material_offset(lua, a, 1)?) },
        ("PhysicsBody", "createCircle") | ("PhysicsShapeCircle", "create") => Geometry::Circle { radius: a.f32(0)?, offset: material_offset(lua, a, 1)? },
        ("PhysicsBody", "createPolygon") | ("PhysicsShapePolygon", "create") => {
            let off = material_offset(lua, a, 1)?;
            Geometry::Polygon { points: points_arg(lua, a.get(0))?.into_iter().map(|p| p + off).collect() }
        }
        ("PhysicsBody", "createEdgeBox") | ("PhysicsShapeEdgeBox", "create") => {
            let pts = Shape::box_points(size(lua, a.get(0))?, if a.is_table(3) { point(lua, a.get(3))? } else { Vec2::ZERO });
            let border = a.f32_or(2, 1.);
            let e = if a.is_table(1) && !field(lua, a.get(1), "restitution").is_nil() { fnum(lua, a.get(1), "restitution") } else { 0.5 };
            let shapes: Vec<Shape> = (0..4).map(|i| { let mut s = Shape::new(Geometry::Segment { a: pts[i], b: pts[(i + 1) % 4], border }); s.restitution = e; s }).collect();
            return Ok(Some(if class == "PhysicsBody" {
                let b = h.rt.new_body(shapes);
                h.rt.body_mut(b)?.dynamic = false;
                b
            } else {
                h.rt.warn_once("PhysicsShapeEdgeBox is kept as its first edge");
                h.rt.new_shape("PhysicsShapeEdgeSegment", shapes.into_iter().next().expect("edge"))
            }));
        }
        ("PhysicsBody", "createEdgeSegment") | ("PhysicsShapeEdgeSegment", "create") => Geometry::Segment { a: point(lua, a.get(0))?, b: point(lua, a.get(1))?, border: a.f32_or(3, 1.) },
        ("PhysicsBody", "createEdgePolygon" | "createEdgeChain") | ("PhysicsShapeEdgePolygon" | "PhysicsShapeEdgeChain", "create") => {
            let pts = points_arg(lua, a.get(0))?;
            let closed = name == "createEdgePolygon" || class == "PhysicsShapeEdgePolygon";
            let n = pts.len();
            let segs = if closed { n } else { n.saturating_sub(1) };
            let shapes: Vec<Shape> = (0..segs).map(|i| Shape::new(Geometry::Segment { a: pts[i], b: pts[(i + 1) % n], border: a.f32_or(2, 1.) })).collect();
            let b = h.rt.new_body(shapes);
            h.rt.body_mut(b)?.dynamic = false;
            return Ok(Some(b));
        }
        _ => return Ok(None),
    };
    let mut shape = Shape::new(geometry);
    if a.is_table(1) && !field(lua, a.get(1), "restitution").is_nil() {
        shape.restitution = fnum(lua, a.get(1), "restitution");
    }
    Ok(Some(if class == "PhysicsBody" {
        let static_edge = matches!(shape.geometry, Geometry::Segment { .. });
        let b = h.rt.new_body(vec![shape]);
        if static_edge {
            h.rt.body_mut(b)?.dynamic = false;
        }
        b
    } else {
        h.rt.new_shape(class, shape)
    }))
}

fn physics_method(h: &mut Hosted, lua: &mut Lua, this: ObjId, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let obj = h.rt.object(this)?.obj.clone();
    let none = Vec::new;
    let v: Vec<Value> = match obj {
        Obj::Contact(sa, sb) => match name {
            "getShapeA" => vec![h.push(lua, sa)],
            "getShapeB" => vec![h.push(lua, sb)],
            "getContactData" | "getPreContactData" => vec![Value::Nil],
            "getEventCode" => vec![Value::Int(0)],
            _ => return Ok(None),
        },
        Obj::World(scene) => {
            let w = h.rt.physics.worlds.get_mut(&scene).context("released PhysicsWorld")?;
            match name {
                "setGravity" => {
                    w.gravity = point(lua, a.get(0))?;
                    none()
                }
                "getGravity" => {
                    let g = w.gravity;
                    vec![point_value(lua, g)?]
                }
                "setSpeed" => {
                    w.speed = a.f32(0)?;
                    none()
                }
                "getSpeed" => vec![num(w.speed)],
                "setAutoStep" => {
                    w.auto_step = a.bool_or(0, true);
                    none()
                }
                "setDebugDrawMask" => {
                    w.debug_mask = a.i64(0)?;
                    none()
                }
                "getDebugDrawMask" => vec![Value::Int(w.debug_mask)],
                "setUpdateRate" | "setSubsteps" | "setFixedUpdateRate" => none(),
                "getAllBodies" => {
                    let ids: Vec<ObjId> = h.rt.physics.by_node.iter().filter(|(n, _)| h.rt.world_of(**n) == Some(scene)).map(|(_, b)| *b).collect();
                    let vals = ids.into_iter().map(|b| h.push(lua, b)).collect();
                    vec![list(lua, vals)?]
                }
                "getBody" => {
                    let tag = a.i64(0)? as i32;
                    let id = h.rt.physics.by_node.values().copied().find(|b| h.rt.physics.bodies.get(b).is_some_and(|x| x.tag == tag)).unwrap_or(0);
                    vec![h.push(lua, id)]
                }
                "rayCast" | "queryRect" | "queryPoint" | "getShapes" | "getShape" | "addJoint" | "removeJoint" | "removeAllJoints" => {
                    h.rt.warn_once(format!("PhysicsWorld:{name} is not implemented"));
                    none()
                }
                "removeBody" | "removeAllBodies" => {
                    if name == "removeAllBodies" {
                        let nodes: Vec<NodeId> = h.rt.physics.by_node.keys().copied().filter(|n| h.rt.world_of(*n) == Some(scene)).collect();
                        for n in nodes {
                            h.rt.set_physics_body(n, None)?;
                        }
                    } else if a.is_obj(0) {
                        let b = a.obj(0)?;
                        if let Some(n) = h.rt.body(b)?.node {
                            h.rt.set_physics_body(n, None)?;
                        }
                    }
                    none()
                }
                _ => return Ok(None),
            }
        }
        Obj::Body => {
            let masks = |h: &mut Hosted, f: &dyn Fn(&mut crate::rt::physics::Shape)| -> Result<()> {
                for s in h.rt.body(this)?.shapes.clone() {
                    f(h.rt.shape_mut(s)?);
                }
                Ok(())
            };
            match name {
                "setCategoryBitmask" | "setCollisionBitmask" | "setContactTestBitmask" | "setGroup" => {
                    let v = a.i64(0)?;
                    let which = name.to_owned();
                    masks(h, &|s| match which.as_str() {
                        "setCategoryBitmask" => s.category = v as u32,
                        "setCollisionBitmask" => s.collision = v as u32,
                        "setContactTestBitmask" => s.contact_test = v as u32,
                        _ => s.group = v as i32,
                    })?;
                    none()
                }
                "getCategoryBitmask" | "getCollisionBitmask" | "getContactTestBitmask" | "getGroup" => {
                    let first = h.rt.body(this)?.shapes.first().and_then(|s| h.rt.physics.shapes.get(s)).cloned();
                    let v = first.map_or(0, |s| match name {
                        "getCategoryBitmask" => i64::from(s.category),
                        "getCollisionBitmask" => i64::from(s.collision),
                        "getContactTestBitmask" => i64::from(s.contact_test),
                        _ => i64::from(s.group),
                    });
                    vec![Value::Int(v)]
                }
                "addShape" => {
                    let s = a.obj(0)?;
                    h.rt.shape_mut(s)?.body = Some(this);
                    h.rt.body_mut(this)?.shapes.push(s);
                    vec![a.get(0).clone()]
                }
                "removeShape" | "removeAllShapes" => {
                    if name == "removeAllShapes" {
                        h.rt.body_mut(this)?.shapes.clear();
                    } else if a.is_obj(0) {
                        let s = a.obj(0)?;
                        h.rt.body_mut(this)?.shapes.retain(|x| *x != s);
                    }
                    none()
                }
                "getShapes" => {
                    let ids = h.rt.body(this)?.shapes.clone();
                    let vals = ids.into_iter().map(|s| h.push(lua, s)).collect();
                    vec![list(lua, vals)?]
                }
                "getShape" => {
                    let tag = a.i64(0)? as i32;
                    let id = h.rt.body(this)?.shapes.iter().copied().find(|s| h.rt.physics.shapes.get(s).is_some_and(|x| x.tag == tag)).unwrap_or(0);
                    vec![h.push(lua, id)]
                }
                "getFirstShape" => {
                    let id = h.rt.body(this)?.shapes.first().copied().unwrap_or(0);
                    vec![h.push(lua, id)]
                }
                "getNode" | "getOwner" => {
                    let n = h.rt.body(this)?.node.map_or(0, |n| h.rt.obj_of(n));
                    vec![h.push(lua, n)]
                }
                "getWorld" => vec![Value::Nil],
                "setDynamic" => {
                    h.rt.body_mut(this)?.dynamic = a.bool_or(0, true);
                    none()
                }
                "isDynamic" => vec![Value::Bool(h.rt.body(this)?.dynamic)],
                "setGravityEnable" => {
                    h.rt.body_mut(this)?.gravity = a.bool_or(0, true);
                    none()
                }
                "isGravityEnabled" => vec![Value::Bool(h.rt.body(this)?.gravity)],
                "setEnable" | "setEnabled" => {
                    h.rt.body_mut(this)?.enabled = a.bool_or(0, true);
                    none()
                }
                "isEnabled" => vec![Value::Bool(h.rt.body(this)?.enabled)],
                "setRotationEnable" => {
                    h.rt.body_mut(this)?.rotation_enabled = a.bool_or(0, true);
                    none()
                }
                "setVelocity" => {
                    h.rt.body_mut(this)?.velocity = point(lua, a.get(0))?;
                    none()
                }
                "getVelocity" => {
                    let v = h.rt.body(this)?.velocity;
                    vec![point_value(lua, v)?]
                }
                "setAngularVelocity" => {
                    h.rt.body_mut(this)?.angular_velocity = a.f32(0)?;
                    none()
                }
                "getAngularVelocity" => vec![num(h.rt.body(this)?.angular_velocity)],
                "setVelocityLimit" => {
                    h.rt.body_mut(this)?.velocity_limit = a.f32(0)?;
                    none()
                }
                "applyImpulse" => {
                    let i = point(lua, a.get(0))?;
                    let b = h.rt.body_mut(this)?;
                    let m = b.mass.max(1.0e-6);
                    b.velocity = b.velocity + i * (1. / m);
                    none()
                }
                "applyForce" | "applyTorque" | "resetForces" => {
                    h.rt.warn_once(format!("PhysicsBody:{name} is not simulated"));
                    none()
                }
                "setMass" => {
                    h.rt.body_mut(this)?.mass = a.f32(0)?;
                    none()
                }
                "getMass" => vec![num(h.rt.body(this)?.mass)],
                "setMoment" | "setLinearDamping" | "setAngularDamping" | "setResting" | "setPositionOffset" | "setRotationOffset" => none(),
                "setTag" => {
                    h.rt.body_mut(this)?.tag = a.i64(0)? as i32;
                    none()
                }
                "getTag" => vec![Value::Int(h.rt.body(this)?.tag.into())],
                "removeFromWorld" => {
                    if let Some(n) = h.rt.body(this)?.node {
                        h.rt.set_physics_body(n, None)?;
                    }
                    none()
                }
                "getPosition" => {
                    let n = h.rt.body(this)?.node;
                    let p = match n {
                        Some(n) => h.rt.graph.convert_to_world_space_ar(n, Vec2::ZERO)?,
                        None => Vec2::ZERO,
                    };
                    vec![point_value(lua, p)?]
                }
                _ => return Ok(None),
            }
        }
        Obj::Shape => {
            let s = h.rt.shape_mut(this)?;
            match name {
                "setCategoryBitmask" => {
                    s.category = a.i64(0)? as u32;
                    none()
                }
                "setCollisionBitmask" => {
                    s.collision = a.i64(0)? as u32;
                    none()
                }
                "setContactTestBitmask" => {
                    s.contact_test = a.i64(0)? as u32;
                    none()
                }
                "setGroup" => {
                    s.group = a.i64(0)? as i32;
                    none()
                }
                "setTag" => {
                    s.tag = a.i64(0)? as i32;
                    none()
                }
                "getCategoryBitmask" => vec![Value::Int(s.category.into())],
                "getCollisionBitmask" => vec![Value::Int(s.collision.into())],
                "getContactTestBitmask" => vec![Value::Int(s.contact_test.into())],
                "getGroup" => vec![Value::Int(s.group.into())],
                "getTag" => vec![Value::Int(s.tag.into())],
                "getBody" => {
                    let b = s.body.unwrap_or(0);
                    vec![h.push(lua, b)]
                }
                "setSensor" | "setMaterial" | "setDensity" | "setRestitution" | "setFriction" | "setMass" | "setMoment" => none(),
                _ => return Ok(None),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

/// The runtime event of a `cc.Handler.EVENT_*` number. The numbering is
/// the release's `ScriptHandlerMgr::HandlerType`; the game's own
/// `cc.Handler` table (from its constants script) names it.
fn handler_kind(lua: &Lua, n: i64) -> i64 {
    use crate::rt::events::handler as k;
    let cc = lua.global("cc");
    let handler = field(lua, &cc, "Handler");
    let Value::Table(t) = handler else { return n };
    let Ok(t) = lua.table(t) else { return n };
    let mut key = Value::Nil;
    while let Ok(Some((k2, v))) = t.next(&key) {
        if v.as_i64() == Some(n)
            && let Some(name) = k2.as_bytes()
        {
            let name = String::from_utf8_lossy(name);
            let mapped = match name.as_ref() {
                "EVENT_TOUCH_BEGAN" => k::TOUCH_BEGAN,
                "EVENT_TOUCH_MOVED" => k::TOUCH_MOVED,
                "EVENT_TOUCH_ENDED" => k::TOUCH_ENDED,
                "EVENT_TOUCH_CANCELLED" => k::TOUCH_CANCELLED,
                "EVENT_TOUCHES_BEGAN" => k::TOUCHES_BEGAN,
                "EVENT_TOUCHES_MOVED" => k::TOUCHES_MOVED,
                "EVENT_TOUCHES_ENDED" => k::TOUCHES_ENDED,
                "EVENT_TOUCHES_CANCELLED" => k::TOUCHES_CANCELLED,
                "EVENT_MOUSE_DOWN" => k::MOUSE_DOWN,
                "EVENT_MOUSE_UP" => k::MOUSE_UP,
                "EVENT_MOUSE_MOVE" => k::MOUSE_MOVE,
                "EVENT_MOUSE_SCROLL" => k::MOUSE_SCROLL,
                "EVENT_KEYBOARD_PRESSED" => k::KEYBOARD_PRESSED,
                "EVENT_KEYBOARD_RELEASED" => k::KEYBOARD_RELEASED,
                "EVENT_ACC" => k::ACC,
                "EVENT_CUSTIOM" | "EVENT_CUSTOM" => k::CUSTOM,
                "EVENT_PHYSICS_CONTACT_BEGIN" => k::PHYSICS_CONTACT_BEGIN,
                "EVENT_PHYSICS_CONTACT_PRESOLVE" => k::PHYSICS_CONTACT_PRESOLVE,
                "EVENT_PHYSICS_CONTACT_POSTSOLVE" => k::PHYSICS_CONTACT_POSTSOLVE,
                "EVENT_PHYSICS_CONTACT_SEPERATE" | "EVENT_PHYSICS_CONTACT_SEPARATE" => k::PHYSICS_CONTACT_SEPERATE,
                _ => -1,
            };
            if mapped >= 0 {
                return mapped;
            }
        }
        key = k2;
    }
    n
}

/// `Scale9Sprite` methods: cap insets, preferred (content) size, frames.
fn scale9_method(h: &mut Hosted, lua: &mut Lua, n: NodeId, sp: &Sprite, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let [l, t, r, b] = sp.nine.unwrap_or_default();
    let frame = sp.rect.size;
    let set = |h: &mut Hosted, v: [f32; 4]| -> Result<()> {
        h.rt.sprite_mut(n)?.nine = Some(v);
        Ok(())
    };
    Ok(Some(match name {
        "getCapInsets" => vec![rect_value(lua, Rect::new(l, t, frame.width - l - r, frame.height - t - b))?],
        "setCapInsets" => {
            set(h, crate::rt::sprite::nine_insets(frame, rect(lua, a.get(0))?))?;
            Vec::new()
        }
        "getInsetLeft" => vec![num(l)],
        "getInsetTop" => vec![num(t)],
        "getInsetRight" => vec![num(r)],
        "getInsetBottom" => vec![num(b)],
        "setInsetLeft" => {
            set(h, [a.f32(0)?, t, r, b])?;
            Vec::new()
        }
        "setInsetTop" => {
            set(h, [l, a.f32(0)?, r, b])?;
            Vec::new()
        }
        "setInsetRight" => {
            set(h, [l, t, a.f32(0)?, b])?;
            Vec::new()
        }
        "setInsetBottom" => {
            set(h, [l, t, r, a.f32(0)?])?;
            Vec::new()
        }
        "getOriginalSize" => vec![size_value(lua, frame)?],
        "getPreferredSize" => vec![size_value(lua, h.rt.graph.get(n)?.content_size())?],
        "setPreferredSize" => {
            let s = size(lua, a.get(0))?;
            h.rt.graph.set_content_size(n, s)?;
            Vec::new()
        }
        // A new frame keeps the preferred size; insets come with it.
        "setSpriteFrame" | "updateWithSprite" | "updateWithBatchNode" | "initWithSpriteFrame" | "initWithSpriteFrameName" => {
            let keep = h.rt.graph.get(n)?.content_size();
            let cap = a.0.iter().skip(1).find(|v| matches!(v, Value::Table(_))).map(|v| rect(lua, v)).transpose()?;
            if name == "initWithSpriteFrameName" {
                let f = h.rt.frame_by_name(&a.str(0)?).with_context(|| format!("Invalid spriteFrameName: {}", a.str(0).unwrap_or_default()))?;
                crate::rt::sprite::set_frame(h.rt, n, f)?;
            } else if a.is_obj(0) && matches!(h.rt.object(a.obj(0)?)?.obj, Obj::Frame(_)) {
                crate::rt::sprite::set_frame(h.rt, n, a.obj(0)?)?;
            } else {
                h.rt.warn_once(format!("Scale9Sprite:{name} with a sprite or batch node keeps the current frame"));
            }
            let frame = h.rt.sprite(n)?.rect.size;
            set(h, crate::rt::sprite::nine_insets(frame, cap.unwrap_or_default()))?;
            if keep.width > 0. && keep.height > 0. {
                h.rt.graph.set_content_size(n, keep)?;
            }
            Vec::new()
        }
        "resizableSpriteWithCapInsets" => {
            let class = h.rt.class_of(h.rt.obj_of(n));
            let (o, m) = new_sprite(h, class)?;
            let mut copy = h.rt.sprite(n)?.clone();
            copy.nine = Some(crate::rt::sprite::nine_insets(frame, rect(lua, a.get(0))?));
            if let Content::Sprite(target) = &mut h.rt.ext_mut(m)?.content {
                *target = copy;
            }
            h.rt.graph.set_content_size(m, frame)?;
            vec![h.push(lua, o)]
        }
        // Disabled: the whole frame stretches (no caps).
        "setScale9Enabled" => {
            let on = a.bool_or(0, true);
            let s = h.rt.sprite_mut(n)?;
            match (on, s.nine_disabled.take()) {
                (true, Some(saved)) => s.nine = Some(saved),
                (false, None) => {
                    s.nine_disabled = s.nine;
                    s.nine = Some([0.; 4]);
                }
                (_, saved) => s.nine_disabled = saved,
            }
            Vec::new()
        }
        "isScale9Enabled" => vec![Value::Bool(sp.nine_disabled.is_none())],
        _ => return Ok(None),
    }))
}

/// quick-cocos2d-x 2.x node touch (`CCNode`): non-layer nodes go through
/// their scene's touchable list; layers keep the 2.x touch delegate, for
/// which `addTouchEventListener` is `registerScriptTouchHandler`.
fn quick2_method(h: &mut Hosted, lua: &mut Lua, class: &'static str, n: NodeId, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    // The object's own class: `class` is where the profile defines the method.
    let layer = h.b.derives(h.rt.class_of(h.rt.obj_of(n)), "Layer");
    Ok(Some(match name {
        "getCascadeBoundingBox" => vec![rect_value(lua, h.rt.quick2_cascade_box(n, a.bool_or(0, true))?)?],
        "setCascadeBoundingBox" => {
            let r = rect(lua, a.get(0))?;
            h.rt.quick2.cascade_box.insert(n, r);
            Vec::new()
        }
        "addTouchEventListener" | "registerScriptTouchHandler" if !layer => {
            let hid = h.b.new_handler(lua, a.get(0).clone())?;
            let t = (hid, a.bool_or(1, false), a.i64_or(2, 0) as i32, a.bool_or(3, false));
            if let Some(old) = h.rt.ext_mut(n)?.touch_script.replace(t) {
                h.b.drop_handler(lua, old.0);
            }
            Vec::new()
        }
        "removeTouchEventListener" | "unregisterScriptTouchHandler" if !layer => {
            if let Some(old) = h.rt.ext_mut(n)?.touch_script.take() {
                h.b.drop_handler(lua, old.0);
            }
            Vec::new()
        }
        "addTouchEventListener" => return method(h, lua, class, "registerScriptTouchHandler", &std::iter::once(Value::UserData(h.rt.obj_of(n))).chain(a.0.iter().cloned()).collect::<Vec<_>>()),
        "removeTouchEventListener" => return method(h, lua, class, "unregisterScriptTouchHandler", &[Value::UserData(h.rt.obj_of(n))]),
        "setTouchEnabled" if !layer => {
            h.rt.ext_mut(n)?.quick2_touch = true;
            h.rt.quick2_set_touch(n, a.bool_or(0, true))?;
            Vec::new()
        }
        "isTouchEnabled" if !layer => vec![Value::Bool(h.rt.ext(n)?.touch_enabled)],
        _ => return Ok(None),
    }))
}

/// quick-cocos2d-x `extendNode` (`lua_cocos2dx_quick_manual.cpp`).
fn quick_method(h: &mut Hosted, lua: &mut Lua, n: NodeId, name: &str, a: &A) -> Result<Option<Vec<Value>>> {
    let t = h.rt.quick.nodes.get(&n).copied().unwrap_or_default();
    let set = |h: &mut Hosted, f: &dyn Fn(&mut crate::rt::quick::TouchNode)| {
        let e = h.rt.quick.nodes.entry(n).or_default();
        f(e);
    };
    Ok(Some(match name {
        "isTouchEnabled" => vec![Value::Bool(t.enabled)],
        "isTouchSwallowEnabled" => vec![Value::Bool(t.swallow)],
        "isTouchCaptureEnabled" => vec![Value::Bool(t.capture)],
        "getTouchMode" => vec![Value::Int(t.mode)],
        "setTouchEnabled" => {
            let v = a.bool_or(0, true);
            set(h, &|e| e.enabled = v);
            Vec::new()
        }
        "setTouchSwallowEnabled" => {
            let v = a.bool_or(0, true);
            set(h, &|e| e.swallow = v);
            Vec::new()
        }
        "setTouchCaptureEnabled" => {
            let v = a.bool_or(0, true);
            set(h, &|e| e.capture = v);
            Vec::new()
        }
        "setTouchMode" => {
            let v = a.i64(0)?;
            set(h, &|e| e.mode = v);
            Vec::new()
        }
        "removeTouchEvent" => {
            h.rt.quick.nodes.remove(&n);
            Vec::new()
        }
        "getCascadeBoundingBox" => {
            let r = h.rt.cascade_bounding_box(n)?;
            vec![rect_value(lua, r)?]
        }
        _ => return Ok(None),
    }))
}
