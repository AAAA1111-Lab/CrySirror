// SPDX-License-Identifier: MPL-2.0
//! Authored RLD v1 local controls; native layer/action identities stay scoped.
use crate::{Script, branch::number, cstring, word};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    image_processing::{
        ImageCompositeLayer, ImageCompositeMath, ImageInput, ImageJob, ImageProcessState,
    },
    path::{Mount, VfsPath},
    region_map::contains_rect,
    service::{HostServices, ImageMetadata, InputFrame, buttons},
    state::ClientId,
};
use crysirror_tasks::{Task, TaskPool};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

const FIRST_SLOT: u8 = 61;
const FADE_MS: u64 = 300;
const COUNT: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Picture {
    asset: VfsPath,
    origin: [i32; 2],
}

impl Picture {
    pub fn new(asset: VfsPath, origin: [i32; 2]) -> Self {
        Self { asset, origin }
    }
}

/// One instantiated 2011/late UxLocalCtrl panel: a parent image with an
/// atlas of 3 (button) or 6 (toggle) cells on its native layer.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativePart {
    pub background: Picture,
    pub atlas: Picture,
    pub cells: u32,
    pub layer: u32,
    pub action: ToolbarAction,
    /// Control slot and the button/alternate packet modes.
    pub slot: u32,
    pub modes: [i32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Part {
    background: Picture,
    atlas: Picture,
    menu: Option<Picture>,
    header: Option<Picture>,
    options: [Option<Picture>; 6],
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Definition {
    Part(u8, Part),
    Sounds([Option<i32>; COUNT]),
    MenuBackgrounds([Option<Picture>; COUNT]),
}

impl Definition {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let fields: Vec<_> = raw.splitn(34, |&b| b == b',').collect();
        let n = |i| number(fields[i]);
        let picture = |i: usize| -> Result<Option<Picture>> {
            let raw: &[u8] = fields[i];
            if raw == b"-1" {
                return Ok(None);
            }
            let path = std::str::from_utf8(raw)?.replace('\\', "/");
            ensure!(!path.is_empty(), "empty ExHibit toolbar image path");
            let origin = [n(i + 1)?, n(i + 2)?];
            ensure!(
                origin.iter().all(|v| (-32768..=32767).contains(v)),
                "invalid ExHibit toolbar coordinates"
            );
            Ok(Some(Picture {
                asset: VfsPath::new(Mount::Asset, &path)?,
                origin,
            }))
        };
        match (n(0)?, fields.len()) {
            (0, 33) => {
                let part = u8::try_from(n(1)?)?;
                ensure!(
                    usize::from(part) < COUNT && fields[11] == b"-1",
                    "unsupported ExHibit toolbar part or second menu background"
                );
                let background = picture(2)?.context("missing ExHibit toolbar parent")?;
                let atlas = picture(5)?.context("missing ExHibit toolbar control atlas")?;
                ensure!(
                    atlas.origin == [0, 0],
                    "unsupported ExHibit control atlas origin"
                );
                let mut options: [Option<Picture>; 6] = Default::default();
                for (i, item) in options.iter_mut().enumerate() {
                    *item = picture(15 + i * 3)?;
                }
                Ok(Self::Part(
                    part,
                    Part {
                        background,
                        atlas,
                        menu: picture(8)?,
                        header: picture(12)?,
                        options,
                    },
                ))
            }
            (2, 9) => {
                let mut out = [None; COUNT];
                for (i, entry) in out.iter_mut().enumerate() {
                    let id = n(i + 1)?;
                    ensure!(id >= -1, "unsupported ExHibit control sound ID");
                    *entry = (id >= 0).then_some(id);
                }
                Ok(Self::Sounds(out))
            }
            (3, 25) => {
                let mut out: [Option<Picture>; COUNT] = Default::default();
                for (i, entry) in out.iter_mut().enumerate() {
                    *entry = picture(1 + i * 3)?;
                }
                Ok(Self::MenuBackgrounds(out))
            }
            _ => bail!("unsupported ExHibit toolbar definition layout"),
        }
    }
    fn identity(&self) -> u8 {
        match self {
            Self::Part(id, _) => *id,
            Self::Sounds(_) => 8,
            Self::MenuBackgrounds(_) => 9,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Catalog {
    definitions: BTreeMap<u8, Definition>,
}

impl Catalog {
    pub fn from_v1_definition(bytes: Vec<u8>) -> Result<Self> {
        let script = Script::new(bytes, 1)?;
        let mut at = script.pc;
        let mut first = BTreeMap::new();
        let mut result = Self::default();
        for _ in 0..script.remaining {
            let header = word(&script.bytes, at)?;
            let flags = (header >> 24) as u8;
            let arity = ((header >> 16) & 255) as usize;
            at += 4 + 4 * arity;
            ensure!(
                at <= script.bytes.len(),
                "truncated ExHibit toolbar definition"
            );
            let start = at;
            for _ in 0..(flags & 15) {
                at = cstring(&script.bytes, at)?.1;
            }
            if header as u16 == 0x2c {
                ensure!(
                    arity == 0 && flags == 1,
                    "unsupported ExHibit toolbar record"
                );
                let (raw, _) = cstring(&script.bytes, start)?;
                let definition = Definition::parse(raw)?;
                if let Some(previous) = first.insert(definition.identity(), raw) {
                    ensure!(
                        previous == raw,
                        "branch-dependent ExHibit toolbar definition"
                    );
                }
                result.define(definition);
            }
        }
        ensure!(
            at == script.bytes.len(),
            "trailing ExHibit toolbar definition bytes"
        );
        ensure!(result.has_parts(), "missing ExHibit authored toolbar parts");
        Ok(result)
    }
    fn merge_missing(&mut self, other: Self) {
        for (id, d) in other.definitions {
            self.definitions.entry(id).or_insert(d);
        }
    }
    fn define(&mut self, d: Definition) {
        self.definitions.insert(d.identity(), d);
    }
    fn has_parts(&self) -> bool {
        (0..COUNT as u8).all(|i| self.definitions.contains_key(&i))
    }
    fn parts(&self) -> Result<Vec<Part>> {
        (0..COUNT as u8)
            .map(|i| match self.definitions.get(&i) {
                Some(Definition::Part(_, p)) => Ok(p.clone()),
                _ => bail!("missing ExHibit toolbar part {i}"),
            })
            .collect()
    }
    #[cfg(test)]
    pub fn audit_ids(&self) -> Vec<u8> {
        self.definitions.keys().copied().collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToolbarAction {
    Help,
    SystemDialog,
    Save,
    Load,
    Configure,
    Auto,
    Skip,
    History,
    /// A 2011/late button packet mode dispatched through RetouchAction.
    Native(i32),
}
impl ToolbarAction {
    pub fn native_id(self) -> i32 {
        match self {
            Self::Native(id) => id,
            Self::Help => 210,
            Self::SystemDialog => 211,
            Self::Save => 212,
            Self::Load => 213,
            Self::Configure => 214,
            Self::Auto => 215,
            Self::Skip => 216,
            Self::History => 217,
        }
    }
    fn from_part(index: usize) -> Self {
        [
            Self::Help,
            Self::SystemDialog,
            Self::Save,
            Self::Load,
            Self::Configure,
            Self::Auto,
            Self::Skip,
            Self::History,
        ][index]
    }
}

struct PreparePart {
    layer: u32,
    action: ToolbarAction,
    origin: [i32; 2],
    size: [u32; 2],
    base: ImageInput,
    atlas: ImageInput,
    cells: u32,
}

struct Preparation {
    parts: Vec<PreparePart>,
    meta: Arc<dyn ImageMetadata>,
    images: Vec<PartImages>,
    active: Option<ImageJob>,
}

impl Preparation {
    fn advance(&mut self, h: &mut dyn HostServices, c: ClientId) -> Result<bool> {
        while self.images.len() < self.parts.len()
            || self
                .images
                .last()
                .zip(self.parts.last())
                .is_some_and(|(i, p)| i.paths.len() < p.cells as usize)
        {
            // Finish all cells of the last part before moving to the next.
            let index = if let Some(last) = self
                .images
                .len()
                .checked_sub(1)
                .filter(|&i| self.images[i].paths.len() < self.parts[i].cells as usize)
            {
                last
            } else {
                let index = self.images.len();
                let part = &self.parts[index];
                self.images.push(PartImages {
                    layer: part.layer,
                    action: part.action,
                    cells: part.cells,
                    origin: part.origin,
                    size: part.size,
                    paths: Vec::with_capacity(part.cells as usize),
                });
                index
            };
            let part = &self.parts[index];
            let cell = self.images[index].paths.len() as u32;
            if self.active.is_none() {
                let size = part.size;
                let layer = ImageCompositeLayer {
                    input: Box::new(part.atlas.clone()),
                    source: [(cell * size[0]) as i32, 0, size[0] as i32, size[1] as i32],
                    destination: [0, 0],
                    clip: None,
                    opacity: 255,
                    math: ImageCompositeMath::CopyRgb,
                };
                // One scheduled image per VM, including decoder scratch; don't
                // let a 33-cell toolbar reserve all compressed-decode memory.
                self.active = Some(self.meta.begin_process(
                    part.base.clone().with_composite_layer(layer),
                    Arc::from(&b"[]"[..]),
                )?);
            }
            let image = match self
                .active
                .as_mut()
                .context("missing toolbar job")?
                .poll()?
            {
                ImageProcessState::Pending => return Ok(false),
                ImageProcessState::Ready(resource) => resource,
                ImageProcessState::Failed(error) => bail!("ExHibit toolbar image: {error}"),
            };
            self.active = None;
            let result = h.publish_image_resource(c, 4096 + index as u32 * 6 + cell, image)?;
            self.images[index]
                .paths
                .push(result.path.relative().to_owned());
        }
        Ok(true)
    }
}
struct PartImages {
    layer: u32,
    action: ToolbarAction,
    cells: u32,
    origin: [i32; 2],
    size: [u32; 2],
    paths: Vec<String>,
}

fn cell_count(part: usize) -> u32 {
    if part < 5 { 3 } else { 6 }
}
fn atlas_cell(cells: u32, on: bool, hovered: bool) -> usize {
    usize::from(cells == 6 && on) * 3 + usize::from(hovered)
}
fn layer_id(layer: u32) -> u32 {
    256 + layer
}
fn opacity(level: u8) -> u8 {
    level.saturating_mul(16)
}

#[derive(Default)]
struct Pointer {
    hovered: Option<usize>,
    pressed: Option<usize>,
}
impl Pointer {
    fn step(&mut self, input: InputFrame, hit: Option<usize>) -> (bool, Option<usize>) {
        let was_armed = self.pressed.is_some();
        let down = input.buttons_down & buttons::MOUSE_LEFT != 0;
        if input.buttons_pressed & buttons::MOUSE_LEFT != 0 {
            self.pressed = hit;
        } else if self.pressed != hit {
            self.pressed = None;
        }
        self.hovered = hit;
        let action = if down { None } else { self.pressed.take() };
        (hit.is_some() || was_armed, action)
    }
}

struct Fade {
    start: u64,
    showing: bool,
}

pub(super) struct Toolbar {
    catalog: Catalog,
    /// Native 2011/late panels from cmdDefCtrl2; replaces the v1 catalog.
    native: Vec<NativePart>,
    /// Show/hide fade time (v1 fixed; 2011 sreg 19/20 per transition).
    fade_ms: u64,
    prepare: Option<Task<(Catalog, Vec<PreparePart>)>>,
    jobs: Option<Preparation>,
    images: Vec<PartImages>,
    fade: Option<Fade>,
    depth: u32,
    level: u8,
    pointer: Pointer,
    bank: Vec<bool>,
    pending_open: bool,
    render_skip: bool,
}

impl Default for Toolbar {
    fn default() -> Self {
        Self {
            catalog: Catalog::default(),
            native: Vec::new(),
            fade_ms: FADE_MS,
            prepare: None,
            jobs: None,
            images: vec![],
            fade: None,
            depth: 1,
            level: 0,
            pointer: Pointer::default(),
            bank: Vec::new(),
            pending_open: false,
            render_skip: false,
        }
    }
}

impl Toolbar {
    pub fn define(&mut self, definition: Definition) -> Result<()> {
        ensure!(
            self.images.is_empty() && self.prepare.is_none() && self.jobs.is_none(),
            "unsupported ExHibit toolbar redefinition after preparation"
        );
        self.catalog.define(definition);
        Ok(())
    }

    /// Retains a native panel (cmdDefCtrl2 createControl_1). The original
    /// constructs it hidden; enter/leave fade the whole bar.
    pub fn define_native(&mut self, part: NativePart) -> Result<()> {
        ensure!(
            self.images.is_empty() && self.prepare.is_none() && self.jobs.is_none(),
            "unsupported ExHibit local-control redefinition after preparation"
        );
        if let Some(old) = self.native.iter_mut().find(|p| p.layer == part.layer) {
            *old = part;
        } else {
            self.native.push(part);
        }
        Ok(())
    }

    /// UxLocalCtrl's positive hide depth.
    pub fn hidden(&self) -> bool {
        self.depth > 0
    }

    pub fn has_native(&self) -> bool {
        !self.native.is_empty()
    }

    /// Part index of the control bound to `action`, if instantiated.
    fn index_of(&self, action: ToolbarAction) -> Option<usize> {
        if self.native.is_empty() {
            (0..COUNT).find(|&i| ToolbarAction::from_part(i) == action)
        } else {
            self.native.iter().position(|p| p.action == action)
        }
    }

    /// `auto_on`/`skip_on` are the bank states of the two native toggles.
    #[allow(clippy::too_many_arguments)]
    pub fn change_scope(
        &mut self,
        open: bool,
        skip: bool,
        auto_on: bool,
        skip_on: bool,
        fade_ms: Option<u64>,
        h: &mut dyn HostServices,
        c: ClientId,
        worker: &TaskPool,
    ) -> Result<()> {
        let was_open = self.depth == 0;
        self.depth = if open {
            self.depth.saturating_sub(1)
        } else {
            self.depth
                .checked_add(1)
                .context("ExHibit toolbar scope overflow")?
        };
        let showing = self.depth == 0;
        if was_open == showing {
            return Ok(());
        }
        self.pointer = Pointer::default();
        self.fade_ms = fade_ms.unwrap_or(FADE_MS);
        let count = if self.native.is_empty() { COUNT } else { self.native.len() };
        self.bank = vec![false; count];
        for (action, on) in [(ToolbarAction::Auto, auto_on), (ToolbarAction::Skip, skip_on)] {
            if let Some(i) = self.index_of(action) {
                self.bank[i] = on;
            }
        }
        if showing && self.images.is_empty() {
            self.pending_open = true;
            self.render_skip = skip;
            let storage = h.storage(c)?;
            let authored = self.catalog.clone();
            let native = self.native.clone();
            self.prepare = Some(worker.spawn(move |cancel| {
                let mut catalog = authored;
                let parts = if native.is_empty() {
                    if !catalog.has_parts() {
                        let reader = storage.open_read(&crate::script_path("def")?)?;
                        let bytes = crysirror_resource::read_all(reader.as_ref(), 8 << 20)?;
                        catalog.merge_missing(Catalog::from_v1_definition(bytes)?);
                    }
                    catalog
                        .parts()?
                        .into_iter()
                        .enumerate()
                        .map(|(i, p)| NativePart {
                            background: p.background,
                            atlas: p.atlas,
                            cells: cell_count(i),
                            layer: u32::from(FIRST_SLOT) + i as u32,
                            action: ToolbarAction::from_part(i),
                            slot: i as u32,
                            modes: [-1; 2],
                        })
                        .collect()
                } else {
                    native
                };
                let mut out = Vec::with_capacity(parts.len());
                for part in parts {
                    cancel.check()?;
                    let parent_reader = storage.open_read(&part.background.asset)?;
                    let atlas_reader = storage.open_read(&part.atlas.asset)?;
                    let (size, parent_palette) =
                        crate::select_items::palette(parent_reader.as_ref())?;
                    let (atlas_size, atlas_palette) =
                        crate::select_items::palette(atlas_reader.as_ref())?;
                    let cells = part.cells;
                    ensure!(
                        atlas_size[0] == size[0] * cells && atlas_size[1] == size[1],
                        "unsupported ExHibit toolbar parent/atlas geometry"
                    );
                    let source = if parent_palette == atlas_palette {
                        ImageInput::ScopedAsset {
                            path: part.atlas.asset,
                            size: atlas_size,
                            fingerprint: None,
                        }
                    } else {
                        let mut bytes =
                            crysirror_resource::read_all(atlas_reader.as_ref(), 64 << 20)?;
                        bytes
                            .get_mut(36..1060)
                            .context("short ExHibit toolbar atlas palette")?
                            .copy_from_slice(&parent_palette);
                        ImageInput::Encoded {
                            name: part.atlas.asset.relative().to_owned(),
                            bytes: bytes.into(),
                            size: atlas_size,
                        }
                    };
                    let base = ImageInput::ScopedAsset {
                        path: part.background.asset,
                        size,
                        fingerprint: None,
                    };
                    out.push(PreparePart {
                        layer: part.layer,
                        action: part.action,
                        origin: part.background.origin,
                        size,
                        base,
                        atlas: source,
                        cells,
                    });
                }
                Ok((catalog, out))
            })?);
        } else {
            self.transition(showing, skip, h, c)?;
        }
        Ok(())
    }

    fn put(&self, index: usize) -> Value {
        let part = &self.images[index];
        let on = self.bank.get(index).copied().unwrap_or(false);
        let cell = atlas_cell(part.cells, on, self.pointer.hovered == Some(index));
        json!({"op":"put","layer":{"id":layer_id(part.layer),"order":[2,part.layer],
            "paint":{"kind":"image","asset":part.paths[cell]},
            "rect":[part.origin[0],part.origin[1],part.size[0],part.size[1]],
            "opacity":opacity(self.level)}})
    }

    fn submit(h: &mut dyn HostServices, c: ClientId, layers: Vec<Value>) -> Result<()> {
        if !layers.is_empty() {
            h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":layers}))?)?;
        }
        Ok(())
    }

    fn transition(
        &mut self,
        showing: bool,
        skip: bool,
        h: &mut dyn HostServices,
        c: ClientId,
    ) -> Result<()> {
        self.level = if showing == skip { 16 } else { 0 };
        if showing {
            Self::submit(h, c, (0..self.images.len()).map(|i| self.put(i)).collect())?;
        } else if skip {
            Self::submit(
                h,
                c,
                self.images
                    .iter()
                    .map(|p| json!({"op":"remove","id":layer_id(p.layer)}))
                    .collect(),
            )?;
        } else {
            Self::submit(h, c, (0..self.images.len()).map(|i| self.put(i)).collect())?;
        }
        self.fade = (!skip && self.fade_ms > 0).then_some(Fade {
            start: h.now_ms(),
            showing,
        });
        Ok(())
    }

    pub fn busy(&self) -> bool {
        self.pending_open || self.fade.is_some()
    }
    pub fn open(&self) -> bool {
        self.depth == 0 && !self.busy()
    }

    pub fn present(&mut self, h: &mut dyn HostServices, c: ClientId) -> Result<bool> {
        if let Some(task) = &mut self.prepare {
            let Some((catalog, parts)) = task.try_take()? else {
                return Ok(false);
            };
            self.prepare = None;
            self.catalog.merge_missing(catalog);
            self.jobs = Some(Preparation {
                parts,
                meta: h.image_metadata(c)?,
                images: Vec::with_capacity(COUNT),
                active: None,
            });
        }
        if let Some(prep) = &mut self.jobs {
            match prep.advance(h, c) {
                Ok(false) => return Ok(false),
                Ok(true) => self.images = std::mem::take(&mut prep.images),
                Err(error) => {
                    for part in std::mem::take(&mut prep.images) {
                        for path in part.paths {
                            let _ = h.release_image_resource(c, &path);
                        }
                    }
                    return Err(error);
                }
            }
            self.jobs = None;
            self.pending_open = false;
            self.transition(true, self.render_skip, h, c)?;
        }
        if let Some(fade) = &self.fade {
            let age = h.now_ms().saturating_sub(fade.start);
            let level = fade_level(age, fade.showing, self.fade_ms);
            let complete = level == if fade.showing { 16 } else { 0 };
            if complete && !fade.showing {
                Self::submit(
                    h,
                    c,
                    self.images
                        .iter()
                        .map(|p| json!({"op":"remove","id":layer_id(p.layer)}))
                        .collect(),
                )?;
            } else if self.level != level {
                Self::submit(h, c, self.images.iter().map(|p| json!({"op":"set_opacity","id":layer_id(p.layer),"opacity":opacity(level)})).collect())?;
            }
            self.level = level;
            if complete {
                self.fade = None;
            }
        }
        Ok(!self.busy())
    }

    pub fn pointer(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        input: InputFrame,
        point: Option<[i32; 2]>,
        blocked: impl Fn(u8) -> bool,
    ) -> Result<(bool, Option<ToolbarAction>)> {
        if !self.open() {
            return Ok((false, None));
        }
        let hit = point.and_then(|p| {
            self.images
                .iter()
                .enumerate()
                .rev()
                .find(|(_, part)| {
                    if u8::try_from(part.layer).is_ok_and(&blocked) {
                        return false;
                    }
                    let [x, y] = part.origin.map(i64::from);
                    let [w, height] = part.size.map(i64::from);
                    contains_rect([x, y, w, height], p.map(i64::from))
                })
                .map(|(i, _)| i)
        });
        let old = self.pointer.hovered;
        let (consumed, action) = self.pointer.step(input, hit);
        if old != hit {
            Self::submit(
                h,
                c,
                [old, hit]
                    .into_iter()
                    .flatten()
                    .map(|i| self.put(i))
                    .collect(),
            )?;
        }
        Ok((consumed, action.map(|i| self.images[i].action)))
    }

    /// UxLocalCtrl::notify 1/0x100: toggles whose packet mode is `mode`
    /// return to their off state (one slot, or -1 for all).
    pub fn reset_toggles(&mut self, h: &mut dyn HostServices, c: ClientId, mode: i32, slot: i32) -> Result<()> {
        let targets: Vec<usize> = self
            .native
            .iter()
            .enumerate()
            .filter(|(i, p)| p.cells == 6 && p.modes.contains(&mode) && (slot == -1 || p.slot == slot as u32) && *i < self.bank.len())
            .map(|(i, _)| i)
            .collect();
        for i in targets {
            if self.bank[i] {
                self.bank[i] = false;
                if self.open() {
                    Self::submit(h, c, vec![self.put(i)])?;
                }
            }
        }
        Ok(())
    }

    /// Updates the toggle bound to `action` (auto/skip) when instantiated.
    pub fn set_bank(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        action: ToolbarAction,
        active: bool,
    ) -> Result<()> {
        let Some(i) = self.index_of(action).filter(|&i| i < self.bank.len()) else {
            return Ok(());
        };
        if self.bank[i] != active {
            self.bank[i] = active;
            if self.open() {
                Self::submit(h, c, vec![self.put(i)])?;
            }
        }
        Ok(())
    }
}

fn fade_level(age: u64, showing: bool, total: u64) -> u8 {
    if total == 0 {
        return if showing { 16 } else { 0 };
    }
    let age = age.min(total);
    ((if showing { age } else { total - age }) * 16 / total) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::{Error, Result as CoreResult, service::FileSystem, state::Command};

    #[derive(Default)]
    struct Host {
        clock: u64,
        submissions: Vec<Value>,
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
        fn submit(&mut self, _: ClientId, _: &[Command]) -> CoreResult<()> {
            Ok(())
        }
        fn now_ms(&self) -> u64 {
            self.clock
        }
        fn submit_engine(&mut self, _: ClientId, _: u32, payload: &[u8]) -> CoreResult<()> {
            self.submissions
                .push(serde_json::from_slice(payload).map_err(|e| Error::Io(e.to_string()))?);
            Ok(())
        }
    }

    #[test]
    fn toolbar_definition_captures_each_authored_subtype() -> Result<()> {
        let mut fields = vec![
            "0",
            "2",
            "ui\\parent.gyu",
            "500",
            "560",
            "ui\\atlas.gyu",
            "0",
            "0",
            "ui\\menu.gyu",
            "300",
            "400",
            "-1",
            "ui\\header.gyu",
            "4",
            "18",
        ];
        for _ in 0..6 {
            fields.extend(["-1", "0", "0"]);
        }
        let Definition::Part(2, part) = Definition::parse(fields.join(",").as_bytes())? else {
            bail!("missing local control part");
        };
        assert_eq!(part.background.origin, [500, 560]);
        assert_eq!(part.atlas.asset.relative(), "ui/atlas.gyu");
        assert_eq!(part.menu.unwrap().origin, [300, 400]);
        assert_eq!(part.header.unwrap().origin, [4, 18]);
        assert!(part.options.iter().all(Option::is_none));
        let Definition::Sounds(sounds) = Definition::parse(b"2,999,998,999,-1,-1,-1,-1,-1")? else {
            bail!("missing sound definition");
        };
        assert_eq!(sounds[1], Some(998));
        assert_eq!(sounds[5], None);
        let inherited = format!("3,ui/menu.gyu,506,424{}", ",-1,0,0".repeat(7));
        let Definition::MenuBackgrounds(bg) = Definition::parse(inherited.as_bytes())? else {
            bail!("missing menu backgrounds");
        };
        assert_eq!(bg[0].as_ref().unwrap().origin, [506, 424]);
        assert!(bg[1..].iter().all(Option::is_none));
        assert!(Definition::parse(b"0,1,ui/part.gyu").is_err());
        Ok(())
    }

    #[test]
    fn toolbar_image_worker_copies_parent_palette_and_alpha_before_presentation() -> Result<()> {
        use crate::select_items::tests::bitmap;
        use std::{
            fs,
            time::{Duration, Instant, SystemTime, UNIX_EPOCH},
        };
        let dir = std::env::temp_dir().join(format!(
            "crysirror-toolbar-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        let assets = dir.join("assets");
        fs::create_dir_all(&assets)?;
        let run = (|| -> Result<()> {
            fs::write(assets.join("panel.gyu"), bitmap(&[1, 1], &[11, 97]))?;
            for (name, pixels) in [
                ("small.gyu", (2..8).collect::<Vec<u8>>()),
                ("large.gyu", (2..14).collect::<Vec<u8>>()),
            ] {
                let mut encoded = bitmap(&pixels, &[]);
                encoded[36 + 8..36 + 56].fill(171);
                fs::write(assets.join(name), encoded)?;
            }
            let project = dir.join("project.json");
            fs::write(&project, br#"{"schema":2,"name":"toolbar","content_revision":"1","canvas":[20,8],"assets":"assets","clients":[{"name":"app","adapter":"crysirror-script-v1","game":"test"}]}"#)?;
            let mut rt = crysirror_runtime::Runtime::load(&project, &dir.join("state"))?;
            let worker = TaskPool::new("toolbar-resource-test", 1, 1)?;
            let c = ClientId(1);
            let mut toolbar = Toolbar::default();
            for index in 0..COUNT as u8 {
                let asset = |name| -> Result<VfsPath> { Ok(VfsPath::new(Mount::Asset, name)?) };
                toolbar.define(Definition::Part(
                    index,
                    Part {
                        background: Picture {
                            asset: asset("panel.gyu")?,
                            origin: [2 * i32::from(index), 0],
                        },
                        atlas: Picture {
                            asset: asset(if index < 5 { "small.gyu" } else { "large.gyu" })?,
                            origin: [0, 0],
                        },
                        menu: None,
                        header: None,
                        options: Default::default(),
                    },
                ))?;
            }
            toolbar.change_scope(true, true, false, false, None, &mut rt.host, c, &worker)?;
            let until = Instant::now() + Duration::from_secs(10);
            while !toolbar.present(&mut rt.host, c)? {
                ensure!(Instant::now() < until, "toolbar image worker timed out");
                std::thread::yield_now();
            }
            let layer = &toolbar.images[5];
            let asset = rt
                .host
                .published_image_resource(c, &layer.paths[4])?
                .context("missing toggled toolbar image")?;
            assert_eq!(&*asset.rgba(), &[10, 2, 1, 11, 11, 2, 1, 97]);
            assert_eq!(
                toolbar.images.iter().map(|p| p.paths.len()).sum::<usize>(),
                33
            );
            assert!(toolbar.open());
            Ok(())
        })();
        fs::remove_dir_all(dir)?;
        run
    }

    #[test]
    fn toolbar_scope_fade_pointer_and_toggle_atlas_stay_separate() -> Result<()> {
        let (mut host, client) = (Host::default(), ClientId(1));
        let worker = TaskPool::new("v1-toolbar-test", 1, 1)?;
        let mut toolbar = Toolbar::default();
        toolbar.images = (0..COUNT)
            .map(|i| PartImages {
                layer: u32::from(FIRST_SLOT) + i as u32,
                action: ToolbarAction::from_part(i),
                cells: cell_count(i),
                origin: [(i * 40) as i32, 0],
                size: [40, 31],
                paths: (0..cell_count(i))
                    .map(|cell| format!("part{i}-cell{cell}"))
                    .collect(),
            })
            .collect();
        toolbar.change_scope(false, false, false, false, None, &mut host, client, &worker)?;
        assert!(!toolbar.busy());
        toolbar.change_scope(true, false, false, false, None, &mut host, client, &worker)?;
        assert!(!toolbar.busy());
        toolbar.change_scope(true, false, false, false, None, &mut host, client, &worker)?;
        assert!(toolbar.busy());
        host.clock = 150;
        assert!(!toolbar.present(&mut host, client)?);
        assert_eq!(
            host.submissions.last().unwrap()["layers"][0]["opacity"],
            128
        );
        host.clock = 300;
        assert!(toolbar.present(&mut host, client)?);
        assert!(toolbar.open());

        let press = InputFrame {
            buttons_down: buttons::MOUSE_LEFT,
            buttons_pressed: buttons::MOUSE_LEFT,
            ..Default::default()
        };
        let release = InputFrame::default();
        assert_eq!(
            toolbar.pointer(&mut host, client, press, Some([202, 0]), |_| false)?,
            (true, None)
        );
        assert_eq!(
            host.submissions.last().unwrap()["layers"][0]["layer"]["paint"]["asset"],
            "part5-cell1"
        );
        assert_eq!(
            toolbar.pointer(&mut host, client, release, Some([202, 0]), |_| false)?,
            (true, Some(ToolbarAction::Auto))
        );
        toolbar.set_bank(&mut host, client, ToolbarAction::Auto, true)?;
        assert_eq!(
            host.submissions.last().unwrap()["layers"][0]["layer"]["paint"]["asset"],
            "part5-cell4"
        );
        assert_eq!(
            toolbar.pointer(&mut host, client, press, Some([242, 0]), |_| false)?,
            (true, None)
        );
        assert_eq!(
            toolbar.pointer(&mut host, client, release, Some([242, 31]), |_| false)?,
            (true, None)
        );
        assert_eq!(
            toolbar.pointer(&mut host, client, press, Some([242, 0]), |slot| slot == 67)?,
            (false, None)
        );
        assert_eq!(ToolbarAction::Skip.native_id(), 216);

        toolbar.change_scope(false, false, false, false, None, &mut host, client, &worker)?;
        host.clock = 581;
        assert!(!toolbar.present(&mut host, client)?);
        host.clock = 582;
        assert!(toolbar.present(&mut host, client)?);
        assert!(!toolbar.open());
        assert_eq!(
            host.submissions.last().unwrap()["layers"][7],
            json!({"op":"remove","id":324})
        );
        Ok(())
    }

    #[test]
    fn native_parts_use_their_layers_cells_roles_and_fade_time() -> Result<()> {
        let (mut host, client) = (Host::default(), ClientId(1));
        let worker = TaskPool::new("v3-toolbar-test", 1, 1)?;
        let mut toolbar = Toolbar::default();
        let picture = |name: &str, x| Picture::new(VfsPath::new(Mount::Asset, name).unwrap(), [x, 440]);
        for (layer, cells, action, x) in [
            (153, 6, ToolbarAction::Auto, 681),
            (154, 6, ToolbarAction::Skip, 724),
            (156, 3, ToolbarAction::Native(111), 810),
        ] {
            toolbar.define_native(NativePart {
                background: picture("bg.gyu", x),
                atlas: picture("atlas.gyu", 0),
                cells,
                layer,
                action,
                slot: layer - 153,
                modes: [-1; 2],
            })?;
        }
        toolbar.images = toolbar
            .native
            .iter()
            .map(|p| PartImages {
                layer: p.layer,
                action: p.action,
                cells: p.cells,
                origin: p.background.origin,
                size: [41, 23],
                paths: (0..p.cells).map(|cell| format!("{}-{cell}", p.layer)).collect(),
            })
            .collect();
        toolbar.change_scope(true, false, false, true, Some(200), &mut host, client, &worker)?;
        let shown = host.submissions.last().unwrap()["layers"].clone();
        assert_eq!(shown[0]["layer"]["id"], 256 + 153);
        assert_eq!(shown[0]["layer"]["order"], json!([2, 153]));
        assert_eq!(shown[1]["layer"]["paint"]["asset"], "154-3");
        host.clock = 100;
        assert!(!toolbar.present(&mut host, client)?);
        assert_eq!(host.submissions.last().unwrap()["layers"][0]["opacity"], 128);
        host.clock = 200;
        assert!(toolbar.present(&mut host, client)?);
        let press = InputFrame {
            buttons_down: buttons::MOUSE_LEFT,
            buttons_pressed: buttons::MOUSE_LEFT,
            ..Default::default()
        };
        toolbar.pointer(&mut host, client, press, Some([815, 450]), |_| false)?;
        assert_eq!(
            toolbar.pointer(&mut host, client, InputFrame::default(), Some([815, 450]), |_| false)?,
            (true, Some(ToolbarAction::Native(111)))
        );
        toolbar.set_bank(&mut host, client, ToolbarAction::Auto, true)?;
        assert_eq!(host.submissions.last().unwrap()["layers"][0]["layer"]["paint"]["asset"], "153-3");
        toolbar.change_scope(false, true, true, false, Some(0), &mut host, client, &worker)?;
        assert_eq!(host.submissions.last().unwrap()["layers"][2], json!({"op":"remove","id":256 + 156}));
        Ok(())
    }
}
