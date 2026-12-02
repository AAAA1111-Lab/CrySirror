// SPDX-License-Identifier: MPL-2.0
//! Script views (RetouchSelectView) of the 2011 and late residents:
//! cmdPrepareView/ShowView/SelectView/DestroyView/RemoveView (0xcb..0xcf;
//! late 0x189940/0x18d660/0x18ba30/0x16b3d0/0x18ae60, 2011 0x12fa80/
//! 0x124d40/0x13aba0/0x11b420/0x1042e0).
//!
//! A view is the declarative `key=value` text rsv_createDirect (late
//! 0x1e6610) hands to the view parser (0x19d460/0xfaba0): `layers=`, per
//! layer `layer.N.create` (0xf79c0) and `layer.N.items`, per item
//! `layer.N.item.M.create/action/sound` (0xf97b0, 0xf8750). Layers are
//! native layer slots, so ordinary fade/move/remove commands address them;
//! items are children of their layer.
use crate::{
    branch::Condition,
    registers::Expression,
    native_numbers::integer2011,
    registers::Registers,
    select_items::Panels,
    panel_animation::Kind,
};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::{
        AudioAsset, AudioParameters, AudioPcm16Gain, AudioRequest, HostServices, InputFrame,
        PcmBus, buttons,
    },
    state::ClientId,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The private view id of a cmdUserDialog modal.
const DIALOG_VIEW: i32 = i32::MIN;
/// Select item groups 0..7 (cmdPrepareSelectItems, CG mode pages) are
/// private views over layers that already exist.
const GROUP_VIEW: i32 = i32::MIN + 1;

pub(super) fn group_view(group: u8) -> i32 {
    GROUP_VIEW + i32::from(group)
}
/// Engine ids of item layers: base + slot * 256 + item.
const ITEM_BASE: u32 = 0x4558_3000;

pub(super) fn fields(raw: &[u8], count: usize) -> Vec<&[u8]> {
    raw.splitn(count, |b| *b == b',').map(<[u8]>::trim_ascii).collect()
}

pub(super) fn asset(raw: &[u8]) -> Result<String> {
    let name = std::str::from_utf8(raw).context("ExHibit view image path")?.replace('\\', "/");
    Ok(VfsPath::new(Mount::Asset, &name)?.relative().to_owned())
}

/// `FCNList<int>` lists: comma separated ids and `a-b` ranges.
pub(super) fn id_list(raw: &[u8]) -> Result<Vec<i32>> {
    let mut out = Vec::new();
    for part in raw.split(|b| *b == b',').map(<[u8]>::trim_ascii).filter(|p| !p.is_empty()) {
        if let Some(dash) = part.iter().skip(1).position(|b| *b == b'-').map(|i| i + 1) {
            let (a, b) = (integer2011(&part[..dash]), integer2011(&part[dash + 1..]));
            ensure!(a <= b && b - a < 1024, "unsupported ExHibit view id range");
            out.extend(a..=b);
        } else {
            out.push(integer2011(part));
        }
    }
    Ok(out)
}

#[derive(Debug, PartialEq)]
pub(super) enum Background {
    /// Type -1: no surface of its own (0x80 keeps it out of view fades
    /// unless the record gives a level).
    None,
    /// Type 1: an image billboard.
    Image(String),
    /// Type 2: a w×h billboard; only the transparent form is admitted.
    Rect([i32; 2]),
}

#[derive(Debug, PartialEq)]
pub(super) struct Sound {
    pub channel: i32,
    pub volume: i32,
    pub path: String,
}

#[derive(Debug, PartialEq)]
pub(super) struct Item {
    pub id: u8,
    pub origin: [i32; 2],
    pub atlas: String,
    /// Three cells (idle, focused, disabled) or six with the checked row.
    pub cells: u32,
    pub visible: Condition,
    pub disabled: Condition,
    /// action id, four numbers and the text (NULL is none).
    pub action: (i32, [i32; 4], Option<Vec<u8>>),
    pub enter: Option<Sound>,
    pub decide: Option<Sound>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Layer {
    pub lid: i32,
    /// A native slot fixed by the caller (dialogs resolve theirs at 0x42).
    pub slot: Option<u8>,
    pub background: Background,
    pub origin: [i32; 2],
    /// rsvFade2fade input (this[7]); None for an unfaded type -1 layer.
    pub level: Option<i32>,
    pub items: Vec<Item>,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Layout {
    pub layers: Vec<Layer>,
    /// Retained keys the runtime does not model (voiceMode presets, info
    /// and thumbnail panes, multi-page layouts); showing such a view fails.
    pub unsupported: Vec<String>,
}

fn sound(raw: &[u8]) -> Result<Sound> {
    let f = fields(raw, 3);
    ensure!(f.len() == 3, "short ExHibit view item sound");
    let channel = integer2011(f[0]);
    let volume = integer2011(f[1]);
    // 0xf97b0 clamps the channel to 2 and the volume to 256.
    Ok(Sound {
        channel: if (0..256).contains(&channel) { channel } else { 2 },
        volume: volume.min(256),
        path: asset(f[2])?,
    })
}

impl Layout {
    /// Parse rsv_createDirect text. `dynamic.*` generation is rejected.
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let mut keys: BTreeMap<String, &[u8]> = BTreeMap::new();
        let mut in_block = false;
        for line in raw.split(|b| *b == b'\n') {
            let line = line.trim_ascii();
            if line.starts_with(b"<--") {
                in_block = true;
                continue;
            }
            if line.starts_with(b"-->") {
                in_block = false;
                continue;
            }
            if in_block || line.is_empty() {
                continue;
            }
            let Some(eq) = line.iter().position(|b| *b == b'=') else { continue };
            let key = String::from_utf8_lossy(line[..eq].trim_ascii()).to_ascii_lowercase();
            keys.entry(key).or_insert(line[eq + 1..].trim_ascii());
        }
        ensure!(!keys.keys().any(|k| k.starts_with("dynamic.")), "unsupported ExHibit dynamic view items");
        let mut layout = Self::default();
        for key in keys.keys() {
            let known = key == "layers"
                || key == "pages"
                || key.starts_with("page.0.")
                || (key.starts_with("layer.")
                    && [".create", ".items", ".action", ".sound", ".relate"]
                        .iter()
                        .any(|s| key.ends_with(s) || key.contains(".sound.")));
            if !known {
                layout.unsupported.push(key.clone());
            }
        }
        if keys.get("pages").is_some_and(|p| integer2011(p) > 1) {
            layout.unsupported.push("pages".into());
        }
        // cmdPrepareSelectItems text names its layers by their create keys.
        let lids = match keys.get("layers") {
            Some(raw) => id_list(raw)?,
            None => keys
                .keys()
                .filter_map(|k| k.strip_prefix("layer.")?.strip_suffix(".create"))
                .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
                .map(|n| integer2011(n.as_bytes()))
                .collect(),
        };
        for lid in lids.into_iter().filter(|l| *l >= 0) {
            let get = |suffix: &str| keys.get(&format!("layer.{lid}.{suffix}")).copied();
            let create = get("create").with_context(|| format!("ExHibit view layer {lid} has no create record"))?;
            let f = fields(create, 13);
            let n = |i: usize| f.get(i).map_or(0, |v| integer2011(v));
            let (background, origin, level) = match n(0) {
                -1 => (Background::None, [0, 0], f.get(1).filter(|v| !v.is_empty()).map(|v| integer2011(v))),
                1 => {
                    ensure!(f.len() == 12, "short ExHibit view image layer");
                    // Fields 8..11 are the billboard source rectangle.
                    ensure!((8..12).all(|i| n(i) == 0), "unsupported ExHibit view layer source rectangle");
                    (Background::Image(asset(f[3])?), [n(1), n(2)], Some(n(4)))
                }
                2 => {
                    ensure!(f.len() == 11, "short ExHibit view rectangle layer");
                    // byte(field 5) and field 6 select the fill; every
                    // authored rectangle is the transparent container.
                    ensure!(n(5) == 0 && n(6) == 0, "unsupported ExHibit view rectangle fill");
                    (Background::Rect([n(3), n(4)]), [n(1), n(2)], Some(n(7)))
                }
                t => bail!("unsupported ExHibit view layer type {t}"),
            };
            let mut items = Vec::new();
            for id in get("items").map_or(Ok(Vec::new()), id_list)? {
                // The parser admits item ids 1..255 only.
                if !(1..=255).contains(&id) {
                    continue;
                }
                let key = |suffix: &str| keys.get(&format!("layer.{lid}.item.{id}.{suffix}")).copied();
                let (Some(create), Some(action)) = (key("create"), key("action")) else {
                    continue;
                };
                let c = fields(create, 14);
                match integer2011(c[0]) {
                    0 => {}
                    6 => {
                        layout.unsupported.push(format!("layer.{lid}.item.{id} slider"));
                        continue;
                    }
                    t => bail!("unsupported ExHibit view item type {t}"),
                }
                ensure!(c.len() >= 13, "short ExHibit view item");
                let cells = match integer2011(c[9]) {
                    1 => 3,
                    2 => 6,
                    k => bail!("unsupported ExHibit view item cell kind {k}"),
                };
                // 0xf8750 keeps field 3 as the item id; the key only locates it.
                let id = integer2011(c[3]);
                ensure!((1..=255).contains(&id), "unsupported ExHibit view item id {id}");
                ensure!(integer2011(c[8]) >> 28 == 0, "unsupported ExHibit view item text flags");
                let a = fields(action, 6);
                ensure!(a.len() == 6, "short ExHibit view item action");
                let text = (a[5] != b"NULL").then(|| a[5].to_vec());
                let sounds = key("sound").map(|list| {
                    list.split(|b| *b == b',').map(<[u8]>::trim_ascii).filter(|s| !s.is_empty()).collect::<Vec<_>>()
                }).unwrap_or_default();
                let mut enter = None;
                let mut decide = None;
                for name in sounds {
                    let name = String::from_utf8_lossy(name).to_ascii_lowercase();
                    let Some(raw) = key(&format!("sound.{name}")) else { continue };
                    match name.as_bytes().first() {
                        Some(b'e') => enter = Some(sound(raw)?),
                        Some(b'd') => decide = Some(sound(raw)?),
                        _ => bail!("unsupported ExHibit view item sound {name}"),
                    }
                }
                items.push(Item {
                    id: id as u8,
                    origin: [integer2011(c[4]), integer2011(c[5])],
                    atlas: asset(c[6])?,
                    cells,
                    visible: Condition::for_abi(c[1], 3)?,
                    disabled: Condition::for_abi(c[2], 3)?,
                    action: (integer2011(a[0]), std::array::from_fn(|i| integer2011(a[i + 1])), text),
                    enter,
                    decide,
                });
            }
            layout.layers.push(Layer { lid, slot: None, background, origin, level, items });
        }
        Ok(layout)
    }
}

/// rsvFade2fade (late 0x1e54a0): -1 is the window fade, other negatives 16.
fn level(raw: Option<i32>) -> u8 {
    match raw {
        Some(l @ 0..=16) => l as u8,
        _ => 16,
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Command {
    Prepare { view: i32, append: bool, layout: Layout },
    Show { view: i32, ms: i32, wait: bool },
    Select(Select),
    Hide { view: i32, ms: i32 },
    Remove(i32),
    /// cmdCtrlSelectItem (0x5a; late 0x165da0, 2011 0x...): item and
    /// layer expressions, mode bits and a condition.
    /// cmdUserDialog (0x41; late 0x18e490): dialog id, result register
    /// and an optional position (-12345 keeps the defined one).
    UserDialog { id: i32, result: i32, at: [i32; 2] },
    Control { item: Expression, layer: Expression, mode: u32, when: Condition },
    /// cmdPrepareSelectItems (late 0x189140): rsv_prepareSelectItem adds
    /// the layout's items to select group `group` on existing layers.
    Attach { group: u8, layout: Layout },
}

#[derive(Debug, PartialEq)]
pub(super) struct Select {
    /// A userDialog loop: Escape/right button give -1, no item actions.
    pub dialog: bool,
    pub view: i32,
    pub flags: u32,
    pub timeout: i32,
    /// Result registers: id, layer, state, x, y (negative: none).
    pub results: [i32; 5],
}

impl Command {
    pub fn decode(op: u16, flags: u8, words: &[i32], text: Option<&[u8]>) -> Result<Self> {
        let csv = |n: usize| -> Result<Vec<i32>> {
            let raw = text.context("missing ExHibit view record text")?;
            let f = fields(raw, n);
            ensure!(f.len() == n, "short ExHibit view record");
            Ok(f.iter().map(|v| integer2011(v)).collect())
        };
        Ok(match (op, flags, words) {
            (0xcb, 0x11, [view, mode]) => {
                ensure!(mode & 1 != 0, "unsupported ExHibit view file layout");
                Self::Prepare {
                    view: *view,
                    append: mode & 2 != 0,
                    layout: Layout::parse(text.context("missing ExHibit view layout")?)?,
                }
            }
            (0xcc, 0x01, []) => {
                let f = csv(3)?;
                Self::Show { view: f[0], ms: f[1], wait: f[2] & 1 != 0 }
            }
            (0xcd, 0x01, []) => {
                let f = csv(8)?;
                Self::Select(Select { dialog: false, view: f[0], flags: f[1] as u32, timeout: f[2], results: [f[3], f[4], f[5], f[6], f[7]] })
            }
            (0xce, 0x01, []) => {
                let f = csv(2)?;
                Self::Hide { view: f[0], ms: f[1] }
            }
            (0xcf, 0x00, [view]) => Self::Remove(*view),
            (0x41, 0x00, [id, result, x, y, ..]) => Self::UserDialog { id: *id, result: *result, at: [*x, *y] },
            (0x5a, 0x01, []) => {
                let raw = text.context("missing ExHibit select item control")?;
                let f = fields(raw, 4);
                ensure!(f.len() == 4, "short ExHibit select item control");
                let mode = integer2011(f[2]) as u32;
                // Classes 0x10000..0x40000 address every item of a layer or
                // other layers; 0x4000/0x8000 move the focus.
                ensure!(mode & 0xf0000 == 0 && mode & 0xc000 == 0 && mode & !0x10000ff == 0,
                    "unsupported ExHibit select item control mode {mode:#x}");
                Self::Control {
                    item: Expression::parse(f[0])?,
                    layer: Expression::parse(f[1])?,
                    mode,
                    when: Condition::for_abi(f[3], 3)?,
                }
            }
            _ => bail!("unsupported ExHibit view record {op:#06x}/{flags:#x}"),
        })
    }
}

struct LiveItem {
    id: u8,
    layer: usize,
    rect: [i32; 4],
    cells: u32,
    /// The item object's enable and show counters (this[11]/this[12]):
    /// it is drawn while show >= 0 and active while both are.
    enable: i32,
    show: i32,
    /// Item state (vtable +84); a six-cell atlas draws state 1 from its
    /// second row.
    state: u32,
}
impl LiveItem {
    fn disabled(&self) -> bool {
        self.enable < 0
    }
}

struct Fade {
    start: u64,
    ms: u64,
    showing: bool,
}

struct View {
    layout: Layout,
    /// False for a select group: its layers belong to other commands.
    owned: bool,
    shown: bool,
    slots: Vec<u8>,
    live: Vec<LiveItem>,
    fade: Option<Fade>,
}

#[derive(Default)]
pub(super) struct Views {
    /// action268's system option byte (RetouchSaveDataControl config +67).
    pub system_option_67: bool,
    /// A show or hide is fading and the command waits for it.
    pub wait_fade: bool,
    /// The values the last completed selection stored (item id first).
    pub last: Option<[i32; 5]>,
    views: BTreeMap<i32, View>,
    selecting: Option<Selecting>,
    audio: Vec<u64>,
}

struct Selecting {
    select: Select,
    hover: Option<usize>,
    pressed: Option<usize>,
    pointer: Option<[i32; 2]>,
    since: u64,
}

/// What a select pass decided.
pub(super) enum Outcome {
    Waiting,
    /// Result registers written; the select command is complete.
    Done,
    /// A non-result item action for the resident's action table.
    Action(i32, [i32; 4], Option<Vec<u8>>),
}

fn item_id(slot: u8, item: u8) -> u32 {
    ITEM_BASE + u32::from(slot) * 256 + u32::from(item)
}

impl Views {
    /// The (slot, item) pairs of the shown views' live items.
    pub fn live_items(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.views.values().flat_map(|v| v.live.iter().map(|i| (i32::from(v.slots[i.layer]), i32::from(i.id))))
    }
    pub fn selecting(&self) -> bool {
        self.selecting.is_some()
    }

    fn remove_layers(h: &mut dyn HostServices, c: ClientId, panels: &mut Panels, view: &mut View) -> Result<()> {
        let ops: Vec<Value> = view
            .live
            .iter()
            .map(|i| json!({"op":"remove","id":item_id(view.slots[i.layer], i.id)}))
            .collect();
        if !ops.is_empty() {
            h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        for slot in view.slots.drain(..) {
            if view.owned {
                panels.remove(h, c, slot)?;
            }
        }
        if !view.owned {
            view.layout.layers.clear();
        }
        view.live.clear();
        view.shown = false;
        view.fade = None;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        panels: &mut Panels,
        regs: &Registers,
        late: bool,
        dialogs: &[crate::v1_dialog::DialogV3],
        command: Command,
    ) -> Result<bool> {
        match command {
            Command::UserDialog { id, result, at } => {
                // The original stores 0 for an undefined id (0x18e490).
                let dialog = dialogs.iter().find(|d| d.id() == id)
                    .with_context(|| format!("undefined ExHibit dialog {id}"))?;
                let (slot, origin, image, buttons) = dialog.parts();
                let origin = [
                    if at[0] == -12345 { origin[0] } else { at[0] },
                    if at[1] == -12345 { origin[1] } else { at[1] },
                ];
                let mut items = Vec::new();
                for (rid, position, atlas) in buttons {
                    items.push(Item {
                        id: u8::try_from(rid).context("unsupported ExHibit dialog button id")?,
                        origin: position,
                        atlas: asset(atlas)?,
                        cells: 3,
                        visible: Condition::for_abi(b"true", 3)?,
                        disabled: Condition::for_abi(b"false", 3)?,
                        action: (51, [0; 4], None),
                        enter: None,
                        decide: None,
                    });
                }
                let layout = Layout {
                    layers: vec![Layer {
                        lid: -1,
                        slot: Some(u8::try_from(slot).context("unsupported ExHibit dialog layer")?),
                        background: Background::Image(asset(image)?),
                        origin,
                        level: Some(16),
                        items,
                    }],
                    unsupported: Vec::new(),
                };
                let view = DIALOG_VIEW;
                if let Some(mut old) = self.views.remove(&view) {
                    Self::remove_layers(h, c, panels, &mut old)?;
                }
                self.views.insert(view, View { layout, owned: true, shown: false, slots: Vec::new(), live: Vec::new(), fade: None });
                // Fades over sreg 21 in and sreg 22 out (tmFadeEngine).
                let ms = regs.read(crate::registers::Value::System(21))?.max(1);
                self.apply(h, c, panels, regs, late, dialogs, Command::Show { view, ms, wait: true })?;
                self.selecting = Some(Selecting {
                    select: Select { dialog: true, view, flags: 2, timeout: -1, results: [result, -1, -1, -1, -1] },
                    hover: None, pressed: None, pointer: None, since: h.now_ms(),
                });
                return Ok(true);
            }
            Command::Attach { group, layout } => {
                ensure!(layout.unsupported.is_empty(),
                    "unsupported ExHibit select item keys: {}", layout.unsupported.join(", "));
                let view = group_view(group);
                let v = self.views.entry(view).or_insert_with(|| View {
                    layout: Layout::default(), owned: false, shown: true, slots: Vec::new(), live: Vec::new(), fade: None,
                });
                for mut layer in layout.layers {
                    let alias = if late {
                        crate::view_definitions::layer_late(layer.lid)?
                    } else {
                        crate::view_definitions::layer2011(layer.lid)?
                    };
                    let slot = u8::try_from(alias).ok().filter(|s| *s < 0xe9).context("unsupported ExHibit select item layer")?;
                    // The items join the layer the billboard created.
                    let (origin, _) = panels.rect(slot).context("ExHibit select items on an absent layer")?;
                    layer.origin = origin;
                    let index = v.layout.layers.len();
                    let mut ops = Vec::new();
                    for item in &layer.items {
                        if !item.visible.matches(regs)? {
                            continue;
                        }
                        let atlas = h.image_size(c, &item.atlas)?;
                        let columns = if item.cells == 6 { 3 } else { item.cells };
                        let size = [(atlas[0] / columns) as i32, (atlas[1] / (item.cells / columns)) as i32];
                        ensure!(size[0] > 0 && size[1] > 0, "empty ExHibit select item image");
                        v.live.retain(|l| !(v.slots.get(l.layer) == Some(&slot) && l.id == item.id));
                        let live = LiveItem {
                            id: item.id,
                            layer: index,
                            rect: [item.origin[0], item.origin[1], size[0], size[1]],
                            cells: item.cells,
                            enable: -i32::from(item.disabled.matches(regs)?),
                            show: 0,
                            state: 0,
                        };
                        ops.push(put(slot, &live, false, &item.atlas));
                        v.live.push(live);
                    }
                    if !ops.is_empty() {
                        h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
                    }
                    v.layout.layers.push(layer);
                    v.slots.push(slot);
                }
            }
            Command::Prepare { view, append, layout } => {
                if append && let Some(old) = self.views.get_mut(&view) {
                    ensure!(!old.shown, "unsupported ExHibit append to a shown view");
                    old.layout.layers.extend(layout.layers);
                    old.layout.unsupported.extend(layout.unsupported);
                } else {
                    if let Some(mut old) = self.views.remove(&view) {
                        Self::remove_layers(h, c, panels, &mut old)?;
                    }
                    self.views.insert(view, View { layout, owned: true, shown: false, slots: Vec::new(), live: Vec::new(), fade: None });
                }
            }
            Command::Show { view, ms, wait } => {
                let Some(v) = self.views.get_mut(&view) else { return Ok(false) };
                if v.shown {
                    return Ok(false);
                }
                ensure!(v.layout.unsupported.is_empty(),
                    "unsupported ExHibit view {view} keys: {}", v.layout.unsupported.join(", "));
                let fading = ms > 0;
                for (index, layer) in v.layout.layers.iter().enumerate() {
                    let alias = if let Some(slot) = layer.slot {
                        i32::from(slot)
                    } else if late {
                        crate::view_definitions::layer_late(layer.lid)?
                    } else {
                        crate::view_definitions::layer2011(layer.lid)?
                    };
                    let slot = u8::try_from(alias).ok().filter(|s| *s < 0xe9).context("unsupported ExHibit view layer")?;
                    let target = level(layer.level);
                    let start = if fading && layer.level.is_some() { 0 } else { target };
                    match &layer.background {
                        Background::Image(path) => {
                            let size = h.image_size(c, path)?;
                            panels.define_asset(h, c, slot, layer.origin, size, start, path)?;
                        }
                        Background::Rect([w, height]) => {
                            panels.define_group(h, c, slot, layer.origin, [*w as u32, *height as u32], start)?;
                        }
                        Background::None => panels.define_group(h, c, slot, layer.origin, [0, 0], start)?,
                    }
                    v.slots.push(slot);
                    let mut ops = Vec::new();
                    for item in &layer.items {
                        if !item.visible.matches(regs)? {
                            continue;
                        }
                        let atlas = h.image_size(c, &item.atlas)?;
                        let columns = if item.cells == 6 { 3 } else { item.cells };
                        let rows = item.cells / columns;
                        let size = [(atlas[0] / columns) as i32, (atlas[1] / rows) as i32];
                        ensure!(size[0] > 0 && size[1] > 0, "empty ExHibit view item image");
                        let live = LiveItem {
                            id: item.id,
                            layer: index,
                            rect: [item.origin[0], item.origin[1], size[0], size[1]],
                            cells: item.cells,
                            enable: -i32::from(item.disabled.matches(regs)?),
                            show: 0,
                            state: 0,
                        };
                        ops.push(put(slot, &live, false, &item.atlas));
                        v.live.push(live);
                    }
                    if !ops.is_empty() {
                        h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
                    }
                }
                v.shown = true;
                if fading {
                    v.fade = Some(Fade { start: h.now_ms(), ms: ms as u64, showing: true });
                    self.wait_fade = wait;
                    return Ok(wait);
                }
            }
            Command::Hide { view, ms } => {
                let Some(v) = self.views.get_mut(&view) else { return Ok(false) };
                if !v.shown {
                    return Ok(false);
                }
                if ms > 0 {
                    v.fade = Some(Fade { start: h.now_ms(), ms: ms as u64, showing: false });
                    self.wait_fade = true;
                    return Ok(true);
                }
                Self::remove_layers(h, c, panels, v)?;
            }
            Command::Remove(view) => {
                let ids: Vec<i32> = if view == -1 { self.views.keys().copied().collect() } else { vec![view] };
                for id in ids {
                    if let Some(mut v) = self.views.remove(&id) {
                        Self::remove_layers(h, c, panels, &mut v)?;
                    }
                }
            }
            Command::Control { item, layer, mode, when } => {
                if !when.matches(regs)? {
                    return Ok(false);
                }
                let (item, layer) = (item.eval(regs)?, layer.eval(regs)?);
                for v in self.views.values_mut() {
                    for live in v.live.iter_mut() {
                        if i32::from(live.id) != item || v.layout.layers[live.layer].lid != layer {
                            continue;
                        }
                        if mode & 0xf == 0 {
                            live.state = (mode >> 4) & 0xf;
                        }
                        // Bits 0/1 count enable up/down, bits 2/3 show.
                        if mode & 1 != 0 {
                            live.enable += 1;
                        } else if mode & 2 != 0 {
                            live.enable -= 1;
                        }
                        if mode & 4 != 0 {
                            live.show += 1;
                        } else if mode & 8 != 0 {
                            live.show -= 1;
                        }
                        let atlas = &v.layout.layers[live.layer].items.iter().find(|i| i.id == live.id).context("ExHibit view item")?.atlas;
                        let slot = v.slots[live.layer];
                        let op = if live.show < 0 {
                            json!({"op":"remove","id":item_id(slot, live.id)})
                        } else {
                            put(slot, live, false, atlas)
                        };
                        h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":[op]}))?)?;
                    }
                }
            }
            Command::Select(select) => {
                let shown = self.views.get(&select.view).is_some_and(|v| v.shown);
                if !shown {
                    return Ok(false);
                }
                self.selecting = Some(Selecting { select, hover: None, pressed: None, pointer: None, since: h.now_ms() });
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Remove group `group`'s items `ids` on native layer `slot` (sub_10106B90).
    pub fn remove_group_items(&mut self, h: &mut dyn HostServices, c: ClientId, group: u8, slot: u8, ids: &[i32]) -> Result<()> {
        let Some(v) = self.views.get_mut(&group_view(group)) else { return Ok(()) };
        let mut ops = Vec::new();
        v.live.retain(|l| {
            let hit = v.slots[l.layer] == slot && ids.contains(&i32::from(l.id));
            if hit {
                ops.push(json!({"op":"remove","id":item_id(slot, l.id)}));
            }
            !hit
        });
        if !ops.is_empty() {
            h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        Ok(())
    }

    /// Advance view fades; true while one is running.
    pub fn tick(&mut self, h: &mut dyn HostServices, c: ClientId, panels: &mut Panels) -> Result<bool> {
        let now = h.now_ms();
        let mut running = false;
        for v in self.views.values_mut() {
            let Some(fade) = &v.fade else { continue };
            let age = now.saturating_sub(fade.start).min(fade.ms);
            let showing = fade.showing;
            for (index, layer) in v.layout.layers.iter().enumerate() {
                if layer.level.is_none() {
                    continue;
                }
                let target = u64::from(level(layer.level));
                let reached = target * age / fade.ms.max(1);
                let value = if showing { reached } else { target - reached };
                panels.set_values(h, c, v.slots[index], Kind::Fade, [value as i32, 0])?;
            }
            if age >= fade.ms {
                v.fade = None;
                if !showing {
                    Self::remove_layers(h, c, panels, v)?;
                }
            } else {
                running = true;
            }
        }
        Ok(running)
    }

    fn sound(&mut self, h: &mut dyn HostServices, c: ClientId, regs: &Registers, sound: &Sound) -> Result<()> {
        let channel = 14 + u32::try_from(sound.channel.clamp(0, 2))?;
        let gain = crate::sound::packed_stereo(regs, 33, [sound.volume; 2])?;
        let ticket = h.begin_audio(c, AudioRequest::PlayAsset {
            channel,
            source: AudioAsset { path: VfsPath::new(Mount::Asset, &sound.path)?, frame_limit: None },
            intro: None,
            parameters: AudioParameters {
                bus: PcmBus::Sfx,
                pcm16_gain: Some(AudioPcm16Gain { stereo: gain, ..Default::default() }),
                ..Default::default()
            },
        })?;
        for old in self.audio.drain(..) {
            let _ = h.release_audio(c, old);
        }
        self.audio.push(ticket);
        Ok(())
    }

    /// One pass of the select loop (late 0x1ec0e0, 2011 0x1324c0).
    #[allow(clippy::too_many_arguments)]
    pub fn poll(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        regs: &mut Registers,
        input: InputFrame,
        pointer: Option<[i32; 2]>,
        input_blocked: impl Fn(u8) -> bool,
    ) -> Result<Outcome> {
        let mut s = self.selecting.take().context("no ExHibit view selection")?;
        let now = h.now_ms();
        let view = self.views.get(&s.select.view).context("missing ExHibit selected view")?;
        let hit = pointer.and_then(|[x, y]| {
            view.live.iter().enumerate().rev().find(|(_, item)| {
                let slot = view.slots[item.layer];
                let ([ox, oy], _) = (view.layout.layers[item.layer].origin, ());
                let [ix, iy, w, height] = item.rect;
                // userDialog's modal loop hit-tests its own layer, which the
                // caller's cmdInputLayerControl counters do not gate.
                !item.disabled() && item.show >= 0 && (s.select.dialog || !input_blocked(slot))
                    && x >= ox + ix && x < ox + ix + w && y >= oy + iy && y < oy + iy + height
            }).map(|(i, _)| i)
        });
        let atlas = |v: &View, i: usize| -> Result<String> {
            let live = &v.live[i];
            Ok(v.layout.layers[live.layer].items.iter().find(|x| x.id == live.id).context("ExHibit view item")?.atlas.clone())
        };
        if pointer != s.pointer {
            s.pointer = pointer;
            s.since = now;
        }
        if hit != s.hover {
            let mut ops = Vec::new();
            if let Some(i) = s.hover {
                ops.push(put(view.slots[view.live[i].layer], &view.live[i], false, &atlas(view, i)?));
            }
            if let Some(i) = hit {
                ops.push(put(view.slots[view.live[i].layer], &view.live[i], true, &atlas(view, i)?));
            }
            h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
            s.hover = hit;
            if let Some(i) = hit {
                let live = &view.live[i];
                let sound = view.layout.layers[live.layer].items.iter().find(|x| x.id == live.id).and_then(|x| x.enter.as_ref());
                if let Some(sound) = sound {
                    let sound = Sound { channel: sound.channel, volume: sound.volume, path: sound.path.clone() };
                    self.sound(h, c, regs, &sound)?;
                }
            }
        }
        let view = self.views.get(&s.select.view).context("missing ExHibit selected view")?;
        let flags = s.select.flags;
        let mut result: Option<[i32; 5]> = None;
        let pressed = input.buttons_pressed;
        if pressed & buttons::MOUSE_LEFT != 0 {
            s.pressed = hit;
        } else if input.buttons_down & buttons::MOUSE_LEFT == 0 && let Some(i) = s.pressed.take() {
            if Some(i) == hit {
                let live = &view.live[i];
                let item = view.layout.layers[live.layer].items.iter().find(|x| x.id == live.id).context("ExHibit view item")?;
                let decide = item.decide.as_ref().map(|d| Sound { channel: d.channel, volume: d.volume, path: d.path.clone() });
                let (action, args, text) = item.action.clone();
                let point = pointer.unwrap_or_default();
                let picked = [i32::from(live.id), view.layout.layers[live.layer].lid, 0, point[0], point[1]];
                if let Some(d) = decide {
                    self.sound(h, c, regs, &d)?;
                }
                // action051 returns 4103: the loop stores the item result.
                if action != 51 {
                    self.selecting = Some(s);
                    return Ok(Outcome::Action(action, args, text));
                }
                result = Some(picked);
            }
        }
        if result.is_none() && pressed & buttons::MOUSE_RIGHT != 0 && flags & 2 != 0 {
            result = Some([-1, 0, 0, 0, 0]);
        }
        if result.is_none() && s.select.dialog && pressed & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0 {
            result = Some([-1, 0, 0, 0, 0]);
        }
        let keys = [(buttons::ESCAPE, 27), (buttons::ENTER, 13), (buttons::SPACE, 32)];
        if result.is_none() && let Some((_, vk)) = keys.iter().find(|(b, _)| pressed & b != 0) {
            // Class 0x20000: flag 4, or 0x8000 for Escape alone, ends with 1000.
            if flags & 4 != 0 || (flags & 0x8000 != 0 && *vk == 27) {
                result = Some([1000, 0, *vk, 0, 0]);
            }
        }
        if result.is_none() && s.select.timeout >= 0 && now.saturating_sub(s.since) >= s.select.timeout as u64 {
            result = Some([-2, 0, 0, 0, 0]);
        }
        let Some(values) = result else {
            self.selecting = Some(s);
            return Ok(Outcome::Waiting);
        };
        self.last = Some(values);
        for (reg, value) in s.select.results.iter().zip(values) {
            if *reg >= 0 {
                regs.set_normal(*reg, value)?;
            }
        }
        if let Some(i) = s.hover {
            let view = self.views.get(&s.select.view).context("missing ExHibit selected view")?;
            h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":[put(view.slots[view.live[i].layer], &view.live[i], false, &atlas(view, i)?)]}))?)?;
        }
        if s.select.dialog {
            let ms = regs.read(crate::registers::Value::System(22))?.max(1) as u64;
            if let Some(v) = self.views.get_mut(&s.select.view) {
                v.fade = Some(Fade { start: now, ms, showing: false });
                self.wait_fade = true;
            }
        }
        Ok(Outcome::Done)
    }
}

fn put(slot: u8, item: &LiveItem, focused: bool, atlas: &str) -> Value {
    let columns = if item.cells == 6 { 3 } else { item.cells };
    let rows = item.cells / columns;
    let cell = if item.disabled() { 2 } else { u32::from(focused) };
    let row = u32::from(rows == 2 && item.state != 0);
    let (cw, ch) = (1. / columns as f32, 1. / rows as f32);
    let uv = [cell as f32 * cw, row as f32 * ch, (cell + 1) as f32 * cw, (row + 1) as f32 * ch];
    json!({"op":"put","layer":{"id":item_id(slot, item.id),"parent":256 + u32::from(slot),"order":[2,slot],
        "rect":item.rect,"uv":uv,"paint":{"kind":"image","asset":atlas}}})
}

#[cfg(test)]
mod tests {
    use super::*;

    const TITLE: &[u8] = "layer.301.create=2,96,960,1728, 80,0,0,0,-2,0x20000002,0\n\
layer.301.item.10.action=51, 0, 0, 0, 0, NULL\n\
layer.301.item.10.create=0,true,false,10,     0, 0,res\\g\\sy\\00\\00_001.gyu,-2,0x04,1,-1,-1,-1\n\
layer.301.item.10.sound=enter\n\
layer.301.item.10.sound.enter=2,144,res\\s\\e\\993.wav\n\
layer.301.item.11.action=103,1, 0, 0, 0, NULL\n\
layer.301.item.11.create=0,true,L10\u{ff1d}0,11,   288, 0,res\\g\\sy\\00\\00_003.gyu,-2,0x04,1,-1,-1,-1\n\
layer.301.items=10-11\nlayers=301\n".as_bytes();

    #[test]
    fn title_layout_keeps_layers_items_actions_and_sounds() -> Result<()> {
        // The authored text is CP932; U+FF1D stands in for its full-width
        // equals only in this UTF-8 literal, so swap it back.
        let raw = String::from_utf8_lossy(TITLE).replace('\u{ff1d}', "\u{1}");
        let raw: Vec<u8> = raw.bytes().flat_map(|b| if b == 1 { vec![0x81, 0x81] } else { vec![b] }).collect();
        let layout = Layout::parse(&raw)?;
        assert!(layout.unsupported.is_empty());
        let [layer] = &layout.layers[..] else { panic!("one layer") };
        assert_eq!((layer.lid, &layer.background, layer.origin, layer.level), (301, &Background::Rect([1728, 80]), [96, 960], Some(0)));
        assert_eq!(layer.items.len(), 2);
        let start = &layer.items[0];
        assert_eq!((start.id, start.origin, start.cells, start.atlas.as_str()), (10, [0, 0], 3, "res/g/sy/00/00_001.gyu"));
        assert_eq!(start.action.0, 51);
        assert_eq!(start.enter, Some(Sound { channel: 2, volume: 144, path: "res/s/e/993.wav".into() }));
        assert_eq!(layer.items[1].action, (103, [1, 0, 0, 0], None));
        Ok(())
    }

    #[test]
    fn view_records_split_their_native_fields() -> Result<()> {
        assert_eq!(Command::decode(0xcc, 1, &[], Some(b"0,400,1"))?, Command::Show { view: 0, ms: 400, wait: true });
        let Command::Select(s) = Command::decode(0xcd, 1, &[], Some(b"0,3975,2000,1300,-1,1301,-1,-1"))? else { panic!() };
        assert_eq!((s.flags, s.timeout, s.results), (3975, 2000, [1300, -1, 1301, -1, -1]));
        assert_eq!(Command::decode(0xce, 1, &[], Some(b"0,500"))?, Command::Hide { view: 0, ms: 500 });
        assert_eq!(Command::decode(0xcf, 0, &[0], None)?, Command::Remove(0));
        assert!(Command::decode(0xcb, 0x11, &[0, 0], Some(b"x")).is_err());
        assert!(matches!(Command::decode(0x5a, 1, &[], Some(b"R1287+10,611,16777217,*"))?,
            Command::Control { mode: 0x1000001, .. }));
        assert!(Command::decode(0x5a, 1, &[], Some(b"1,2,0x4000,*")).is_err());
        assert!(Layout::parse(b"dynamic.items=3\nlayers=1").is_err());
        let voice = Layout::parse(b"preset=favoriteVoice\nlayers=607\nlayer.607.create=-1")?;
        assert_eq!(voice.unsupported, ["preset"]);
        Ok(())
    }

    mod runtime {
        use super::*;
        use crate::registers::Limits;
        use crysirror_core::{Error, Result as CoreResult, service::FileSystem, state::Command as HostCommand};

        #[derive(Default)]
        struct Host {
            clock: u64,
            ops: Vec<Value>,
            audio: Vec<u32>,
        }
        impl FileSystem for Host {
            fn read(&mut self, _: ClientId, _: &VfsPath) -> CoreResult<Vec<u8>> {
                Err(Error::NotFound)
            }
            fn write_atomic(&mut self, _: ClientId, _: &VfsPath, _: &[u8]) -> CoreResult<()> {
                Err(Error::ReadOnly)
            }
        }
        impl HostServices for Host {
            fn submit(&mut self, _: ClientId, _: &[HostCommand]) -> CoreResult<()> {
                Ok(())
            }
            fn now_ms(&self) -> u64 {
                self.clock
            }
            fn image_size(&mut self, _: ClientId, _: &str) -> CoreResult<[u32; 2]> {
                Ok([864, 80])
            }
            fn submit_engine(&mut self, _: ClientId, _: u32, payload: &[u8]) -> CoreResult<()> {
                let v: Value = serde_json::from_slice(payload).map_err(|e| Error::Io(e.to_string()))?;
                self.ops.extend(v["layers"].as_array().cloned().unwrap_or_default());
                Ok(())
            }
            fn begin_audio(&mut self, _: ClientId, request: AudioRequest) -> CoreResult<u64> {
                if let AudioRequest::PlayAsset { channel, .. } = request {
                    self.audio.push(channel);
                }
                Ok(self.audio.len() as u64)
            }
            fn release_audio(&mut self, _: ClientId, _: u64) -> CoreResult<()> {
                Ok(())
            }
        }

        fn regs() -> Result<Registers> {
            Registers::new(Some(Limits {
                regs: 2048, sys: 4864, cg: 1, sound: 1, scene: 1, strings: 256,
                characters: 0, locals: 20, messages: 64,
            }))
        }
        fn frame(pressed: u64, down: u64) -> InputFrame {
            InputFrame { buttons_pressed: pressed, buttons_down: down, ..Default::default() }
        }

        #[test]
        fn shown_view_items_hover_select_and_follow_select_item_control() -> Result<()> {
            let (mut h, c, mut panels, mut views) = (Host::default(), ClientId(1), Panels::default(), Views::default());
            let mut regs = regs()?;
            let text = "layers=301\nlayer.301.create=2,96,960,1728,80,0,0,16,-2,0x20000002,0\nlayer.301.items=10-11\n\
layer.301.item.10.create=0,true,false,10,0,0,res\\g\\sy\\00\\00_001.gyu,-2,0x04,1,-1,-1,-1\n\
layer.301.item.10.action=51, 0, 0, 0, 0, NULL\nlayer.301.item.10.sound=enter\n\
layer.301.item.10.sound.enter=2,144,res\\s\\e\\993.wav\n\
layer.301.item.11.create=0,true,false,11,288,0,res\\g\\sy\\00\\00_003.gyu,-2,0x04,1,-1,-1,-1\n\
layer.301.item.11.action=103,1, 0, 0, 0, NULL\n";
            let prepare = Command::decode(0xcb, 0x11, &[0, 1], Some(text.as_bytes()))?;
            assert!(!views.apply(&mut h, c, &mut panels, &regs, true, &[], prepare)?);
            assert!(!views.apply(&mut h, c, &mut panels, &regs, true, &[], Command::Show { view: 0, ms: 0, wait: true })?);
            // Late 301 is slot 5; items are its children with 288x80 cells.
            assert_eq!(panels.rect(5), Some(([96, 960], [1728, 80])));
            let item = h.ops.iter().find(|o| o["layer"]["id"] == item_id(5, 10)).cloned().expect("item 10");
            assert_eq!((item["layer"]["parent"].clone(), item["layer"]["rect"].clone()), (json!(261), json!([0, 0, 288, 80])));
            let select = Command::decode(0xcd, 1, &[], Some(b"0,3975,2000,1300,-1,-1,-1,-1"))?;
            assert!(views.apply(&mut h, c, &mut panels, &regs, true, &[], select)?);
            // Hover shows cell 1 and plays the enter sound on lane 16.
            assert!(matches!(views.poll(&mut h, c, &mut regs, frame(0, 0), Some([100, 970]), |_| false)?, Outcome::Waiting));
            assert_eq!(h.ops.last().unwrap()["layer"]["uv"][0], json!(1f32 / 3.));
            assert_eq!(h.audio, [16]);
            views.poll(&mut h, c, &mut regs, frame(buttons::MOUSE_LEFT, buttons::MOUSE_LEFT), Some([100, 970]), |_| false)?;
            assert!(matches!(views.poll(&mut h, c, &mut regs, frame(0, 0), Some([100, 970]), |_| false)?, Outcome::Done));
            assert_eq!(regs.read_normal(1300)?, 10);
            // A non-result item action is handed back to the resident.
            let select = Command::decode(0xcd, 1, &[], Some(b"0,3975,-1,1300,-1,-1,-1,-1"))?;
            views.apply(&mut h, c, &mut panels, &regs, true, &[], select)?;
            views.poll(&mut h, c, &mut regs, frame(buttons::MOUSE_LEFT, buttons::MOUSE_LEFT), Some([400, 970]), |_| false)?;
            assert!(matches!(views.poll(&mut h, c, &mut regs, frame(0, 0), Some([400, 970]), |_| false)?, Outcome::Action(103, [1, 0, 0, 0], None)));
            // Disabling item 11 (mode 2) removes it from hits; right button cancels.
            let control = Command::decode(0x5a, 1, &[], Some(b"11,301,2,*"))?;
            views.apply(&mut h, c, &mut panels, &regs, true, &[], control)?;
            assert_eq!(h.ops.last().unwrap()["layer"]["uv"][0], json!(2f32 / 3.));
            views.poll(&mut h, c, &mut regs, frame(buttons::MOUSE_LEFT, buttons::MOUSE_LEFT), Some([400, 970]), |_| false)?;
            assert!(matches!(views.poll(&mut h, c, &mut regs, frame(buttons::MOUSE_RIGHT, 0), Some([400, 970]), |_| false)?, Outcome::Done));
            assert_eq!(regs.read_normal(1300)?, -1);
            // Timeout gives -2 once the pointer has been still.
            let select = Command::decode(0xcd, 1, &[], Some(b"0,3975,2000,1300,-1,-1,-1,-1"))?;
            h.clock = 2500;
            views.apply(&mut h, c, &mut panels, &regs, true, &[], select)?;
            assert!(matches!(views.poll(&mut h, c, &mut regs, frame(0, 0), None, |_| false)?, Outcome::Waiting));
            h.clock = 4600;
            assert!(matches!(views.poll(&mut h, c, &mut regs, frame(0, 0), None, |_| false)?, Outcome::Done));
            assert_eq!(regs.read_normal(1300)?, -2);
            // A timed hide fades the layer out, then removes items and slot.
            assert!(views.apply(&mut h, c, &mut panels, &regs, true, &[], Command::Hide { view: 0, ms: 100 })?);
            h.clock += 50;
            assert!(views.tick(&mut h, c, &mut panels)?);
            assert_eq!(panels.values(5, Kind::Fade)?, [8, 0]);
            h.clock += 50;
            assert!(!views.tick(&mut h, c, &mut panels)?);
            assert_eq!(panels.rect(5), None);
            assert!(h.ops.iter().any(|o| o == &json!({"op":"remove","id":item_id(5, 11)})));
            Ok(())
        }
    }

}
