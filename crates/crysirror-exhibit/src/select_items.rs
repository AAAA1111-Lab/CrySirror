// SPDX-License-Identifier: MPL-2.0
//! RLD v1 image select items. Binding copies the idle cell into the parent
//! bitmap's colour plane, preserving its independent alpha. A button atlas
//! contains three horizontal cells. The v1 selection wait consumes primary
//! pointer activations for the attached, unmasked image-item profile.
use super::{branch::number, panel_animation::Kind, surfaces::Surface};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    image_processing::{
        ImageCompositeLayer, ImageCompositeMath, ImageInput, ImageJob, ImageProcessState,
    },
    path::{Mount, VfsPath},
    service::{AssetReader, HostServices, InputFrame, buttons},
    state::ClientId,
};
use crysirror_tasks::{Task, TaskPool};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Button {
    enable_count: i32,
    group: u8,
    parent: u8,
    id: u8,
    pos: [i32; 2],
    extent: [u32; 2],
    atlas: VfsPath,
}
impl Button {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let f: Vec<_> = raw.splitn(25, |b| *b == b',').collect();
        ensure!(f.len() == 25, "short ExHibit select item record");
        let n = |i: usize| number(f[i]);
        let (group, parent) = (n(0)?, n(2)?);
        ensure!(
            (0..8).contains(&group) && (0..127).contains(&parent) && n(1)? == 1,
            "unsupported ExHibit select item group, parent, or kind"
        );
        ensure!(
            n(7)? == -2 && n(9)? == 0 && n(10)? == -1 && n(11)? == -1,
            "unsupported ExHibit select item key, flags, sound or tooltip"
        );
        let pos = [n(4)?, n(5)?];
        ensure!(
            pos.iter().all(|v| (-32768..=32767).contains(v)),
            "unsupported ExHibit select item coordinates"
        );
        Ok(Self {
            enable_count: 0,
            group: group as u8,
            parent: parent as u8,
            id: u8::try_from(n(3)?)?,
            pos,
            extent: [0; 2], // Published together with the composed button.
            atlas: VfsPath::new(Mount::Asset, &std::str::from_utf8(f[6])?.replace('\\', "/"))?,
        })
    }
}

pub(super) struct Selection {
    group: u8,
    pub destination: i32,
    pressed: Option<(u8, u8)>,
    /// The 2011 loop (cmdExecSelectItem 0x131b30): flags, the five result
    /// registers (result, layer, state, x, y) and the timeout.
    pub extended: Option<([i32; 5], u32, Option<u64>, u64)>,
}
impl Button {
    /// The 2011 format-3 record (cmdPrepareSelectItem 0x1236a0): the v1
    /// fields with a condition inserted as field 6 and the parent as a
    /// layer id. Flag 0x1000 (one tooltip part) is admitted when the
    /// tooltip layer is -1.
    pub fn parse_2011(raw: &[u8]) -> Result<(crate::branch::Condition, Self)> {
        let f: Vec<&[u8]> = raw.splitn(26, |b| *b == b',').collect();
        ensure!(f.len() == 26, "short ExHibit 2011 select item record");
        // A bare number is a constant condition (nonzero holds).
        let condition = match number(f[6]) {
            Ok(n) => crate::branch::Condition::for_abi(if n != 0 { b"true" } else { b"false" }, 3)?,
            Err(_) => crate::branch::Condition::for_abi(f[6], 3)?,
        };
        let parent = crate::view_definitions::layer2011(number(f[2])?)?.to_string();
        let flags = number(f[10])?;
        let tooltip = number(f[14])?;
        ensure!(flags & !0x1000 == 0 && (flags == 0 || tooltip == -1), "unsupported ExHibit 2011 select item flags {flags:#x}");
        let mut v1: Vec<&[u8]> = Vec::with_capacity(25);
        for (i, field) in f.iter().enumerate() {
            match i {
                6 => {}
                2 => v1.push(parent.as_bytes()),
                10 => v1.push(b"0"),
                _ => v1.push(field),
            }
        }
        v1.truncate(25);
        while v1.len() < 25 {
            v1.push(b"0");
        }
        Ok((condition, Self::parse(&v1.join(&b","[..]))?))
    }
}
impl Selection {
    pub fn new(group: u8, destination: i32) -> Self {
        Self { group, destination, pressed: None, extended: None }
    }

    /// One pass of the 2011 loop; Some(values for the result registers)
    /// once it ends. Flag 1 reports an item click, 2 the right button
    /// (-1), 4 Escape/Enter/Space (1000 with the key code), 0x10 the wheel
    /// (1002, +-1), 0x80 the timeout (-2).
    pub fn poll_2011(&mut self, panels: &Panels, input: InputFrame, pointer: Option<[i32; 2]>, now: u64) -> Option<[i32; 5]> {
        let (_, flags, timeout, since) = self.extended?;
        let point = pointer.unwrap_or([0, 0]);
        let hit = pointer.and_then(|p| panels.hit(self.group, p));
        if flags & 1 != 0 && let Some(id) = self.poll(panels, input, pointer) {
            let layer = hit.map_or(-1, |(slot, _)| i32::from(slot));
            return Some([i32::from(id), layer, 0, point[0], point[1]]);
        }
        let p = input.buttons_pressed;
        if flags & 2 != 0 && p & buttons::MOUSE_RIGHT != 0 {
            let (layer, id) = hit.map_or((-1, -1), |(s, i)| (i32::from(s), i32::from(i)));
            return Some([-1, layer, id, point[0], point[1]]);
        }
        if flags & 4 != 0 {
            for (button, vk) in [(buttons::ESCAPE, 27), (buttons::ENTER, 13), (buttons::SPACE, 32)] {
                if p & button != 0 {
                    return Some([1000, 0, vk, 0, 0]);
                }
            }
        }
        if flags & 0x10 != 0 {
            if p & buttons::WHEEL_UP != 0 {
                return Some([1002, 0, 1, 0, 0]);
            }
            if p & buttons::WHEEL_DOWN != 0 {
                return Some([1002, 0, -1, 0, 0]);
            }
        }
        if flags & 0x80 != 0 && timeout.is_some_and(|t| now.saturating_sub(since) >= t) {
            return Some([-2, 0, 0, point[0], point[1]]);
        }
        None
    }

    /// The native normal-item result is the low byte of the layer/item
    /// result (cmdExecSelectItem, RVA 0x66570). A host primary activation
    /// captures an item and completes only when the pointer releases on it.
    /// Do not translate other native event classes into ordinary item IDs.
    pub fn poll(
        &mut self,
        panels: &Panels,
        input: InputFrame,
        pointer: Option<[i32; 2]>,
    ) -> Option<u8> {
        let hit = pointer.and_then(|p| panels.hit(self.group, p));
        let down = input.buttons_down & buttons::MOUSE_LEFT != 0;
        if input.buttons_pressed & buttons::MOUSE_LEFT != 0 {
            self.pressed = hit;
        } else if self.pressed != hit {
            self.pressed = None;
        }
        if down {
            None
        } else {
            self.pressed.take().map(|(_, id)| id)
        }
    }
}
fn button_cell(
    pos: [i32; 2],
    atlas: ImageInput,
    [w, h]: [u32; 2],
    enabled: bool,
) -> Result<ImageCompositeLayer> {
    ensure!(w >= 3 && h > 0, "empty ExHibit select item");
    Ok(ImageCompositeLayer {
        input: Box::new(atlas),
        source: [
            if enabled { 0 } else { 2 * (w / 3) as i32 },
            0,
            (w / 3) as i32,
            h as i32,
        ],
        destination: pos,
        clip: None,
        opacity: 255,
        math: ImageCompositeMath::CopyRgb,
    })
}
/// The size and, for an indexed bitmap, the palette of a GYU header.
fn header(reader: &dyn AssetReader) -> Result<([u32; 2], Option<[u8; 1024]>)> {
    let mut header = [0; 36];
    crysirror_resource::read_exact_at(reader, 0, &mut header)?;
    let word = |o: usize| u32::from_le_bytes(header[o..o + 4].try_into().expect("header field"));
    ensure!(header.starts_with(b"GYU\x1a"), "unsupported ExHibit select item bitmap");
    if word(12) == 8 {
        return palette(reader).map(|(size, p)| (size, Some(p)));
    }
    let size = [word(16), word(20)];
    ensure!(
        size.iter().all(|n| (1..=8192).contains(n)),
        "invalid ExHibit select bitmap dimensions"
    );
    Ok((size, None))
}
pub(super) fn palette(reader: &dyn AssetReader) -> Result<([u32; 2], [u8; 1024])> {
    let mut header = [0; 36];
    crysirror_resource::read_exact_at(reader, 0, &mut header)?;
    let word = |o: usize| u32::from_le_bytes(header[o..o + 4].try_into().expect("header field"));
    ensure!(
        header.starts_with(b"GYU\x1a") && word(12) == 8 && word(32) == 256,
        "unsupported ExHibit select item bitmap palette"
    );
    let size = [word(16), word(20)];
    ensure!(
        size.iter().all(|n| (1..=8192).contains(n)),
        "invalid ExHibit select bitmap dimensions"
    );
    let mut palette = [0; 1024];
    crysirror_resource::read_exact_at(reader, 36, &mut palette)?;
    Ok((size, palette))
}

struct Layer {
    surface: Surface,
    size: [u32; 2],
    published: Option<String>,
    /// The published bitmap, kept for compositions such as still.
    image: Option<Arc<dyn crysirror_core::image_processing::ImageResource>>,
    /// enterStill hid the layer after baking it into the viewport.
    hidden: bool,
    clear_rgb: [u8; 3],
    items: BTreeMap<u8, Button>,
}
impl Layer {
    fn publish(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        image: Arc<dyn crysirror_core::image_processing::ImageResource>,
    ) -> Result<()> {
        let upload = h.publish_image_resource(c, 256 + u32::from(self.surface.slot), image.clone())?;
        self.image = Some(image);
        let path = upload.path.relative();
        if let Err(e) = self.surface.put(h, c, self.size, path) {
            h.release_image_resource(c, path)?;
            return Err(e);
        }
        if let Some(old) = self.published.replace(path.to_owned()) {
            h.release_image_resource(c, &old)?;
        }
        Ok(())
    }
}
enum Pending {
    Preparing(Task<(ImageJob, [u32; 2], [u8; 3])>),
    Composing(ImageJob),
}
#[derive(Default)]
pub(super) struct Panels {
    layers: BTreeMap<u8, Layer>,
    character_layers: Vec<Option<u8>>,
    input_blocks: BTreeMap<u8, i32>,
    pending: Option<(Button, Pending)>,
    erase: VecDeque<(u8, Vec<u8>, ImageJob)>,
    /// Size and origin of the viewport surface (the scene layer), which a
    /// tmPrepareMove lane addresses as layer -1.
    view: ([u32; 2], [i32; 2]),
    /// RLD v3 numbers layers through cmdLid2lid's 2011 table.
    v3_layers: bool,
    late_layers: bool,
}
/// Animation pseudo-slot for layer -1, the scobjLayerViewport itself.
pub(super) const VIEW_SLOT: u8 = 255;
impl Panels {
    fn hit(&self, group: u8, point: [i32; 2]) -> Option<(u8, u8)> {
        use crysirror_core::region_map::contains_rect;
        let point = point.map(i64::from);
        for (&slot, layer) in self.layers.iter().rev() {
            if (61..=71).contains(&slot)
                || layer.hidden
                || layer.surface.level == 0
                || self.input_blocks.get(&slot).copied().unwrap_or(0) != 0
            {
                continue;
            }
            let [x, y] = layer.surface.origin.map(i64::from);
            let [w, h] = layer.size.map(i64::from);
            if !contains_rect([x, y, w, h], point) {
                continue;
            }
            for (&id, button) in layer.items.iter().rev() {
                let [dx, dy] = button.pos.map(i64::from);
                let [bw, bh] = button.extent.map(i64::from);
                if id != 0 && button.group == group && button.enable_count >= 0
                    && contains_rect([x + dx, y + dy, bw, bh], point)
                {
                    return Some((slot, id));
                }
            }
        }
        None
    }
    pub fn for_characters(count: usize) -> Result<Self> {
        ensure!(count <= 1_000_000, "ExHibit character layer count");
        // RetouchAdvCharacter's constructor initializes the layer field to -1.
        // enterEngine changes it when a character is actually put on a layer.
        Ok(Self {
            character_layers: vec![None; count],
            ..Self::default()
        })
    }

    pub fn set_v3_layers(&mut self, v3: bool) {
        self.v3_layers = v3;
    }
    /// Late residents resolve layer aliases with their own table.
    pub fn set_late_layers(&mut self, late: bool) {
        self.late_layers = late;
    }
    pub fn resolve_slot(&self, layer: i32) -> Option<u8> {
        if self.v3_layers && (0..1000).contains(&layer) {
            let alias = if self.late_layers {
                crate::view_definitions::layer_late(layer)
            } else {
                crate::view_definitions::layer2011(layer)
            };
            return alias.ok()
                .and_then(|slot| u8::try_from(slot).ok())
                .filter(|&slot| slot < VIEW_SLOT);
        }
        if layer >= 1000 {
            self.character_layers
                .get((layer - 1000) as usize)
                .copied()
                .flatten()
        } else {
            u8::try_from(layer).ok().filter(|&slot| slot < 127)
        }
    }
    /// cmdInputLayerControl's single-layer range or its complement. These
    /// counters belong to all 127 native slots even before a bitmap is bound.
    pub fn control_input(&mut self, selected: i32, enable: bool, complement: bool) {
        self.control_inputs(|slot| (slot == selected) != complement, enable);
    }
    /// cmdInputLayerControl (0x67000) with distinct bounds. The native
    /// helpers compare each layer's order value, which equals its slot for
    /// every layer this adapter creates; -1 opens a bound.
    pub fn control_input_range(&mut self, first: i32, last: i32, enable: bool, complement: bool) {
        let (first, last) = if (first, last) == (-1, -1) { (0, -1) } else { (first, last) };
        match (first, last, complement) {
            (-1, b, true) => self.control_inputs(|s| s > b + 1, enable),
            (-1, b, false) => self.control_inputs(|s| s < b, enable),
            (a, -1, true) => self.control_inputs(|s| s < a - 1, enable),
            (a, -1, false) => self.control_inputs(|s| s > a, enable),
            (a, b, true) => self.control_inputs(|s| s < a || s > b, enable),
            (a, b, false) => self.control_inputs(|s| s >= a && s <= b, enable),
        }
    }
    fn control_inputs(&mut self, selected: impl Fn(i32) -> bool, enable: bool) {
        for slot in 0..127_u8 {
            if selected(i32::from(slot)) {
                let count = self.input_blocks.entry(slot).or_default();
                if enable {
                    if *count > 0 {
                        *count -= 1;
                    }
                } else {
                    *count = count.wrapping_add(1);
                }
            }
        }
    }
    /// (slot, item) of every bound select item.
    pub fn item_ids(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.layers.iter().flat_map(|(slot, l)| l.items.keys().map(move |id| (i32::from(*slot), i32::from(*id))))
    }
    pub fn input_blocked(&self, slot: u8) -> bool {
        self.input_blocks.get(&slot).copied().unwrap_or(0) != 0
    }
    pub fn scene_empty(&self) -> bool {
        self.layers.is_empty() && self.pending.is_none()
            && self.character_layers.iter().all(Option::is_none)
    }
    pub fn is_bound(&self, slot: u8) -> bool {
        self.layers.contains_key(&slot)
    }
    pub fn erase_items(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        group: i32,
        layer: Option<i32>,
        first: i32,
        last: i32,
    ) -> Result<()> {
        // 0x792e0 bounds the inclusive item range before deleting matches
        // from this group's list. Only opcode 0x5d selects every parent.
        let first = first.max(0);
        let last = if (0..=255).contains(&last) { last } else { 255 };
        let mut jobs = VecDeque::new();
        for (&slot, parent) in &self.layers {
            if layer.is_some_and(|v| v != i32::from(slot)) {
                continue;
            }
            let mut ids = Vec::new();
            let mut fills = Vec::new();
            for (&id, item) in &parent.items {
                if i32::from(item.group) != group || !(first..=last).contains(&i32::from(id)) {
                    continue;
                }
                // The admitted unmasked kind-1 destructor hides the button
                // through 0xb1b40/0xb0f80. 0x98940 fills its colour plane
                // with the parent's clear index, leaving alpha intact.
                let [r, g, b] = parent.clear_rgb;
                let [w, height] = item.extent;
                ids.push(id);
                fills.push(ImageCompositeLayer {
                    input: Box::new(ImageInput::Solid {
                        size: item.extent,
                        color: [r, g, b, 255],
                    }),
                    source: [0, 0, w as i32, height as i32],
                    destination: item.pos,
                    clip: None,
                    opacity: 255,
                    math: ImageCompositeMath::CopyRgb,
                });
            }
            if ids.is_empty() {
                continue;
            }
            let name = parent
                .published
                .as_deref()
                .context("ExHibit select parent not published")?;
            let image = h
                .published_image_resource(c, name)?
                .context("missing ExHibit select parent pixels")?;
            let input = ImageInput::Composite {
                base: Box::new(ImageInput::Resource(image)),
                layers: fills,
            };
            let job = h
                .image_metadata(c)?
                .begin_process(input, Arc::from(&b"[]"[..]))?;
            jobs.push_back((slot, ids, job));
        }
        self.erase.extend(jobs);
        Ok(())
    }
    /// Copy an image onto a bound layer's surface at `pos` (cmdExHIBIT 51:
    /// sub_1016D620 copies colour, flag 2 also the alpha plane). A
    /// non-positive size takes the image's.
    #[allow(clippy::too_many_arguments)]
    pub fn paste(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        slot: u8,
        asset: &str,
        pos: [i32; 2],
        size: [i32; 2],
        alpha: bool,
    ) -> Result<()> {
        let image = h.image_size(c, asset)?;
        let [w, height] = [
            if size[0] > 0 { size[0] } else { image[0] as i32 },
            if size[1] > 0 { size[1] } else { image[1] as i32 },
        ];
        let input = ImageInput::Asset { path: asset.to_owned(), size: image, fingerprint: None };
        let math = if alpha { ImageCompositeMath::Copy } else { ImageCompositeMath::CopyRgb };
        self.compose(h, c, slot, input, [0, 0, w, height], pos, math)
    }
    /// A bound layer's current pixels as an image input.
    pub fn surface_input(&self, h: &mut dyn HostServices, c: ClientId, slot: u8) -> Result<Option<(ImageInput, [u32; 2])>> {
        let Some(layer) = self.layers.get(&slot) else { return Ok(None) };
        let input = if let Some(path) = &layer.published {
            ImageInput::Resource(h.published_image_resource(c, path)?.context("missing ExHibit layer pixels")?)
        } else if let Some(image) = &layer.image {
            ImageInput::Resource(image.clone())
        } else if layer.surface.asset.is_empty() {
            let [r, g, b] = layer.clear_rgb;
            ImageInput::Solid { size: layer.size, color: [r, g, b, if layer.hidden { 0 } else { 255 }] }
        } else {
            ImageInput::Asset { path: layer.surface.asset.clone(), size: layer.size, fingerprint: None }
        };
        Ok(Some((input, layer.size)))
    }
    /// Compose `input`'s `source` rectangle onto a bound layer at `pos` and
    /// republish it; jobs run in order, each over the previous result.
    #[allow(clippy::too_many_arguments)]
    pub fn compose(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        slot: u8,
        input: ImageInput,
        source: [i32; 4],
        pos: [i32; 2],
        math: ImageCompositeMath,
    ) -> Result<()> {
        ensure!(!self.pending(), "ExHibit surface composition while a select bitmap is pending");
        let Some((base, _)) = self.surface_input(h, c, slot)? else { return Ok(()) };
        let input = ImageInput::Composite {
            base: Box::new(base),
            layers: vec![ImageCompositeLayer { input: Box::new(input), source, destination: pos, clip: None, opacity: 255, math }],
        };
        let job = h.image_metadata(c)?.begin_process(input, Arc::from(&b"[]"[..]))?;
        self.erase.push_back((slot, Vec::new(), job));
        Ok(())
    }
    pub fn remove(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        slot: u8,
    ) -> Result<()> {
        let Some(layer) = self.layers.get(&slot) else {
            return Ok(());
        };
        ensure!(layer.items.is_empty(), "unsupported ExHibit removal with attached controls");
        let id = 256 + u32::from(slot);
        h.submit_engine(
            c,
            1,
            &serde_json::to_vec(&serde_json::json!({"layers":[{"op":"remove","id":id}]}))?,
        )?;
        let layer = self.layers.remove(&slot).expect("removed layer");
        if let Some(path) = layer.published {
            h.release_image_resource(c, &path)?;
        }
        Ok(())
    }
    /// Bind a worker-composed image (a character body) to a native slot.
    pub fn define_image(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        slot: u8,
        origin: [i32; 2],
        level: u8,
        size: [u32; 2],
        image: Arc<dyn crysirror_core::image_processing::ImageResource>,
    ) -> Result<()> {
        ensure!(
            self.layers.get(&slot).is_none_or(|p| p.items.is_empty()),
            "unsupported ExHibit rebind of attached controls"
        );
        let upload = h.publish_image_resource(c, 256 + u32::from(slot), image.clone())?;
        let path = upload.path.relative().to_owned();
        let surface = Surface { slot, asset: path.clone(), origin, level };
        if let Err(e) = surface.put(h, c, size, &path) {
            h.release_image_resource(c, &path)?;
            return Err(e);
        }
        let previous = self.layers.insert(
            slot,
            Layer { surface, size, published: Some(path), image: Some(image), hidden: false, clear_rgb: [0; 3], items: BTreeMap::new() },
        );
        if let Some(old) = previous.and_then(|layer| layer.published) {
            h.release_image_resource(c, &old)?;
        }
        Ok(())
    }
    /// Bind a solid-colour surface (cmdBillboard source 1).
    pub fn define_solid(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        slot: u8,
        origin: [i32; 2],
        size: [u32; 2],
        rgb: [u8; 3],
        level: u8,
    ) -> Result<()> {
        ensure!(
            self.layers.get(&slot).is_none_or(|p| p.items.is_empty()),
            "unsupported ExHibit rebind of attached controls"
        );
        let [r, g, b] = rgb;
        h.submit_engine(c, 1, &serde_json::to_vec(&serde_json::json!({"layers":[{"op":"put","layer":{
            "id":256 + u32::from(slot),"order":[2,slot],"rect":[origin[0],origin[1],size[0],size[1]],
            "opacity":level.saturating_mul(16),"paint":{"kind":"solid","color":[r,g,b,255]}}}]}))?)?;
        let surface = Surface { slot, asset: String::new(), origin, level };
        let previous = self.layers.insert(
            slot,
            Layer { surface, size, published: None, image: None, hidden: false, clear_rgb: rgb, items: BTreeMap::new() },
        );
        if let Some(old) = previous.and_then(|layer| layer.published) {
            h.release_image_resource(c, &old)?;
        }
        Ok(())
    }
    /// Bind an asset image to a slot (a script-view image layer).
    #[allow(clippy::too_many_arguments)]
    pub fn define_asset(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        slot: u8,
        origin: [i32; 2],
        size: [u32; 2],
        level: u8,
        asset: &str,
    ) -> Result<()> {
        ensure!(
            self.layers.get(&slot).is_none_or(|p| p.items.is_empty()),
            "unsupported ExHibit rebind of attached controls"
        );
        let surface = Surface { slot, asset: asset.to_owned(), origin, level };
        surface.put(h, c, size, asset)?;
        let previous = self.layers.insert(
            slot,
            Layer { surface, size, published: None, image: None, hidden: false, clear_rgb: [0; 3], items: BTreeMap::new() },
        );
        if let Some(old) = previous.and_then(|layer| layer.published) {
            h.release_image_resource(c, &old)?;
        }
        Ok(())
    }
    /// Bind a paintless container slot whose children carry the pixels
    /// (script-view rectangle and itemless layers).
    pub fn define_group(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        slot: u8,
        origin: [i32; 2],
        size: [u32; 2],
        level: u8,
    ) -> Result<()> {
        ensure!(
            self.layers.get(&slot).is_none_or(|p| p.items.is_empty()),
            "unsupported ExHibit rebind of attached controls"
        );
        h.submit_engine(c, 1, &serde_json::to_vec(&serde_json::json!({"layers":[{"op":"put","layer":{
            "id":256 + u32::from(slot),"order":[2,slot],"rect":[origin[0],origin[1],size[0],size[1]],
            "opacity":level.saturating_mul(16),"paint":{"kind":"group"}}}]}))?)?;
        let surface = Surface { slot, asset: String::new(), origin, level };
        let previous = self.layers.insert(
            slot,
            Layer { surface, size, published: None, image: None, hidden: true, clear_rgb: [0; 3], items: BTreeMap::new() },
        );
        if let Some(old) = previous.and_then(|layer| layer.published) {
            h.release_image_resource(c, &old)?;
        }
        Ok(())
    }
    /// Register a layer another owner already put on the host (same id
    /// scheme) together with its published image.
    pub fn adopt_published(&mut self, slot: u8, origin: [i32; 2], size: [u32; 2], level: u8, path: String) {
        let surface = Surface { slot, asset: path.clone(), origin, level };
        self.layers.insert(slot, Layer { surface, size, published: Some(path), image: None, hidden: false, clear_rgb: [0; 3], items: BTreeMap::new() });
    }
    /// Origin and size of a bound slot.
    pub fn rect(&self, slot: u8) -> Option<([i32; 2], [u32; 2])> {
        self.layers.get(&slot).map(|l| (l.surface.origin, l.size))
    }
    /// The layer alias `1000 + id` of a character placed by enterEngine.
    pub fn set_character_layer(&mut self, id: usize, slot: Option<u8>) {
        if let Some(entry) = self.character_layers.get_mut(id) {
            *entry = slot;
        }
    }
    /// A bound slot as a composite layer over the view at its origin and
    /// level (still/enterStill, 0x7fdb0).
    pub fn still_layer(&self, slot: u8) -> Result<Option<ImageCompositeLayer>> {
        let Some(l) = self.layers.get(&slot) else { return Ok(None) };
        if l.hidden {
            return Ok(None);
        }
        let input = match (&l.image, &l.published) {
            (Some(image), _) => ImageInput::Resource(image.clone()),
            (None, None) if l.surface.asset.is_empty() => {
                let [r, g, b] = l.clear_rgb;
                ImageInput::Solid { size: l.size, color: [r, g, b, 255] }
            }
            (None, None) => ImageInput::Asset { path: l.surface.asset.clone(), size: l.size, fingerprint: None },
            (None, Some(_)) => bail!("unsupported ExHibit still of an adopted surface"),
        };
        Ok(Some(ImageCompositeLayer {
            input: Box::new(input),
            source: [0, 0, l.size[0] as i32, l.size[1] as i32],
            destination: l.surface.origin,
            clip: None,
            opacity: l.surface.level.saturating_mul(16).min(255),
            math: ImageCompositeMath::MaskHoldAlphaScalar256,
        }))
    }
    /// A bound slot's own image, origin, size and level (a surface an
    /// effect reads and redraws, as TmAsyncGlitch does).
    pub fn slot_input(&self, slot: u8) -> Result<Option<(ImageInput, [i32; 2], [u32; 2], u8)>> {
        let Some(l) = self.layers.get(&slot) else { return Ok(None) };
        let input = match (&l.image, &l.published) {
            (Some(image), _) => ImageInput::Resource(image.clone()),
            (None, None) if l.surface.asset.is_empty() => {
                let [r, g, b] = l.clear_rgb;
                ImageInput::Solid { size: l.size, color: [r, g, b, 255] }
            }
            (None, None) => ImageInput::Asset { path: l.surface.asset.clone(), size: l.size, fingerprint: None },
            (None, Some(_)) => bail!("unsupported ExHibit effect over an adopted surface"),
        };
        Ok(Some((input, l.surface.origin, l.size, l.surface.level)))
    }
    /// enterStill keeps a baked layer bound but invisible (0x80ea0).
    pub fn hide(&mut self, h: &mut dyn HostServices, c: ClientId, slot: u8) -> Result<()> {
        if let Some(l) = self.layers.get_mut(&slot) {
            l.hidden = true;
            let op = serde_json::json!({"op":"set_visible","id":256 + u32::from(slot),"visible":false});
            h.submit_engine(c, 1, &serde_json::to_vec(&serde_json::json!({"layers":[op]}))?)?;
        }
        Ok(())
    }
    pub fn set_view_size(&mut self, size: [u32; 2]) {
        self.view.0 = size;
    }
    /// A move lane's slot: -1 selects the viewport (TmAsyncMove::prepare
    /// records the viewport origin for it), others resolve as usual.
    /// In v3, -2 addresses the whole screen; the scene layer stands for it.
    pub fn resolve_move_slot(&self, layer: i32) -> Option<u8> {
        if layer == -1 || (self.v3_layers && layer == -2) { Some(VIEW_SLOT) } else { self.resolve_slot(layer) }
    }
    pub fn values(&self, slot: u8, kind: Kind) -> Result<[i32; 2]> {
        if slot == VIEW_SLOT {
            ensure!(kind == Kind::Move, "ExHibit viewport has no fade level");
            return Ok(self.view.1);
        }
        let surface = &self
            .layers
            .get(&slot)
            .with_context(|| format!("unavailable ExHibit animation surface {slot}"))?
            .surface;
        Ok(match kind {
            Kind::Fade => [i32::from(surface.level), 0],
            Kind::Move => surface.origin,
        })
    }
    pub fn set_values(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        slot: u8,
        kind: Kind,
        value: [i32; 2],
    ) -> Result<()> {
        if self.values(slot, kind)? == value {
            return Ok(());
        }
        if slot == VIEW_SLOT {
            let [w, height] = self.view.0;
            let op = serde_json::json!({"op":"set_rect","id":1,"rect":[value[0],value[1],w,height]});
            h.submit_engine(c, 1, &serde_json::to_vec(&serde_json::json!({"layers":[op]}))?)?;
            self.view.1 = value;
            return Ok(());
        }
        let layer = self
            .layers
            .get_mut(&slot)
            .context("missing ExHibit animation surface")?;
        let id = 256 + u32::from(slot);
        let op = match kind {
            Kind::Fade => {
                serde_json::json!({"op":"set_opacity","id":id,"opacity":u8::try_from(value[0])?.saturating_mul(16)})
            }
            Kind::Move => {
                serde_json::json!({"op":"set_rect","id":id,"rect":[value[0],value[1],layer.size[0],layer.size[1]]})
            }
        };
        h.submit_engine(
            c,
            1,
            &serde_json::to_vec(&serde_json::json!({"layers":[op]}))?,
        )?;
        match kind {
            Kind::Fade => layer.surface.level = value[0] as u8,
            Kind::Move => layer.surface.origin = value,
        }
        Ok(())
    }

    pub fn disable(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        pool: &TaskPool,
        layer: i32,
        item: i32,
    ) -> Result<()> {
        let slot = self.resolve_slot(layer);
        let Some(button) = slot
            .and_then(|slot| self.layers.get_mut(&slot))
            .and_then(|l| u8::try_from(item).ok().and_then(|id| l.items.get_mut(&id)))
        else {
            return Ok(());
        };
        let count = button.enable_count.wrapping_sub(1);
        if count != -1 {
            button.enable_count = count;
            return Ok(());
        }
        // Only the 0 -> -1 crossing redraws. Commit that count with its pixels.
        let mut next = button.clone();
        next.enable_count = count;
        self.prepare_cell(h, c, pool, next)
    }

    pub fn pending(&self) -> bool {
        self.pending.is_some() || !self.erase.is_empty()
    }
    pub fn define(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        surface: Surface,
    ) -> Result<()> {
        let size = h.image_size(c, &surface.asset)?;
        self.define_sized(h, c, surface, size)
    }

    pub fn define_sized(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        surface: Surface,
        size: [u32; 2],
    ) -> Result<()> {
        ensure!(
            self.layers
                .get(&surface.slot)
                .is_none_or(|p| p.items.is_empty()),
            "unsupported ExHibit rebind of attached controls"
        );
        surface.put(h, c, size, &surface.asset)?;
        let previous = self.layers.insert(
            surface.slot,
            Layer {
                surface,
                size,
                published: None,
                image: None,
                hidden: false,
                clear_rgb: [0; 3],
                items: BTreeMap::new(),
            },
        );
        if let Some(path) = previous.and_then(|layer| layer.published) {
            h.release_image_resource(c, &path)?;
        }
        Ok(())
    }
    pub fn bind(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        pool: &TaskPool,
        button: Button,
    ) -> Result<()> {
        let layer = self
            .layers
            .get(&button.parent)
            .context("unavailable ExHibit select item parent")?;
        ensure!(
            !layer.items.contains_key(&button.id),
            "unsupported ExHibit select item replacement"
        );
        self.prepare_cell(h, c, pool, button)
    }
    fn prepare_cell(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        pool: &TaskPool,
        button: Button,
    ) -> Result<()> {
        let layer = self
            .layers
            .get(&button.parent)
            .context("missing ExHibit select item parent")?;
        let orig = VfsPath::new(Mount::Asset, &layer.surface.asset)?;
        let base = if let Some(path) = &layer.published {
            ImageInput::Resource(
                h.published_image_resource(c, path)?
                    .context("missing ExHibit parent image")?,
            )
        } else {
            ImageInput::Asset {
                path: layer.surface.asset.clone(),
                size: layer.size,
                fingerprint: None,
            }
        };
        let meta = h.image_metadata(c)?;
        let storage = h.storage(c)?;
        let atlas = button.atlas.clone();
        let pos = button.pos;
        let enabled = button.enable_count >= 0;
        let task = pool.spawn(move |cancel| {
            cancel.check()?;
            let parent_reader = storage.open_read(&orig)?;
            let atlas_reader = storage.open_read(&atlas)?;
            let (_, parent_palette) = header(parent_reader.as_ref())?;
            let (size, atlas_palette) = header(atlas_reader.as_ref())?;
            // The native attachment copies indices, never RGB. Expand those
            // indices through the parent's palette in the shared GYU decoder.
            // A direct-colour atlas or parent (CG mode thumbnails) copies RGB.
            let (Some(parent_palette), Some(atlas_palette)) = (parent_palette, atlas_palette) else {
                let source = ImageInput::ScopedAsset { path: atlas, size, fingerprint: None };
                let cell = button_cell(pos, source, size, enabled)?;
                let clear = parent_palette.map_or([0; 3], |p| [p[2], p[1], p[0]]);
                return Ok((
                    meta.begin_process(base.with_composite_layer(cell), Arc::from(&b"[]"[..]))?,
                    [size[0] / 3, size[1]],
                    clear,
                ));
            };
            let source = if parent_palette == atlas_palette {
                ImageInput::ScopedAsset {
                    path: atlas,
                    size,
                    fingerprint: None,
                }
            } else {
                let mut encoded = crysirror_resource::read_all(atlas_reader.as_ref(), 64 << 20)?;
                encoded
                    .get_mut(36..1060)
                    .context("truncated select item palette")?
                    .copy_from_slice(&parent_palette);
                cancel.check()?;
                ImageInput::Encoded {
                    name: atlas.relative().to_owned(),
                    bytes: encoded.into(),
                    size,
                }
            };
            let cell = button_cell(pos, source, size, enabled)?;
            Ok((
                meta.begin_process(base.with_composite_layer(cell), Arc::from(&b"[]"[..]))?,
                [size[0] / 3, size[1]],
                [parent_palette[2], parent_palette[1], parent_palette[0]],
            ))
        })?;
        self.pending = Some((button, Pending::Preparing(task)));
        Ok(())
    }
    pub fn poll(&mut self, h: &mut dyn HostServices, c: ClientId) -> Result<bool> {
        if let Some((slot, ids, job)) = self.erase.front_mut() {
            let image = match job.poll()? {
                ImageProcessState::Pending => return Ok(false),
                ImageProcessState::Failed(e) => bail!("ExHibit select erase: {e}"),
                ImageProcessState::Ready(image) => image,
            };
            let parent = self
                .layers
                .get_mut(slot)
                .context("lost ExHibit select parent")?;
            parent.publish(h, c, image)?;
            for id in ids.iter() {
                parent.items.remove(id);
            }
            self.erase.pop_front();
            return Ok(self.erase.is_empty());
        }
        let Some((button, pending)) = &mut self.pending else {
            return Ok(true);
        };
        if let Pending::Preparing(task) = pending {
            let Some((job, extent, clear_rgb)) = task.try_take()? else {
                return Ok(false);
            };
            self.layers
                .get_mut(&button.parent)
                .context("lost ExHibit select parent")?
                .clear_rgb = clear_rgb;
            button.extent = extent;
            *pending = Pending::Composing(job);
        }
        let Pending::Composing(job) = pending else {
            unreachable!()
        };
        let image = match job.poll()? {
            ImageProcessState::Pending => return Ok(false),
            ImageProcessState::Failed(e) => bail!("ExHibit select bitmap: {e}"),
            ImageProcessState::Ready(image) => image,
        };
        let parent = self
            .layers
            .get_mut(&button.parent)
            .context("lost ExHibit select item parent")?;
        parent.publish(h, c, image)?;
        let (button, _) = self.pending.take().expect("completed button job");
        parent.items.insert(button.id, button);
        Ok(true)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn layer_input_control_nests_across_slots_and_preserves_the_selected_parent() {
        let mut panels = Panels::default();
        panels.control_input(42, false, true);
        panels.control_input(42, false, true);
        assert_eq!(panels.input_blocks.len(), 126);
        assert_eq!(panels.input_blocks.get(&42), None);
        assert_eq!(panels.input_blocks[&126], 2);
        panels.control_input(42, true, true);
        assert_eq!(panels.input_blocks[&0], 1);
        panels.control_input(42, true, false);
        assert_eq!(panels.input_blocks[&42], 0);
    }
    pub(crate) fn bitmap(indices: &[u8], alpha: &[u8]) -> Vec<u8> {
        let stride = indices.len().next_multiple_of(4);
        let mut b = b"GYU\x1a\x03\x00\x00\x01".to_vec();
        for word in [
            u32::MAX,
            8,
            indices.len() as u32,
            1,
            stride as u32,
            if alpha.is_empty() { 0 } else { stride as u32 },
            256,
        ] {
            b.extend(word.to_le_bytes());
        }
        for i in 0..=255 {
            b.extend([1, 2, i, 0]);
        }
        b.extend(indices);
        b.resize(b.len() + stride - indices.len(), 0);
        if !alpha.is_empty() {
            b.extend(alpha);
            b.resize(b.len() + stride - indices.len(), 0);
        }
        b
    }

    #[test]
    fn binding_two_buttons_publishes_idle_pixels_with_original_parent_alpha() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "crysirror-exhibit-buttons-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir(&dir)?;
        let result = (|| -> Result<()> {
            let assets = dir.join("assets");
            fs::create_dir(&assets)?;
            fs::write(
                assets.join("panel.gyu"),
                bitmap(&[1, 1, 1, 1], &[9, 15, 80, 255]),
            )?;
            let mut atlas = bitmap(&[4, 5, 6, 7, 8, 9], &[]);
            fs::write(assets.join("atlas.gyu"), &atlas)?;
            atlas[36 + 4 * 4..36 + 4 * 6].fill(191);
            fs::write(assets.join("other.gyu"), atlas)?;
            let project = dir.join("project.json");
            fs::write(&project,br#"{"schema":2,"name":"buttons","content_revision":"1","canvas":[8,8],"assets":"assets","clients":[{"name":"app","adapter":"crysirror-script-v1","game":"test"}]}"#)?;
            let mut rt = crysirror_runtime::Runtime::load(&project, &dir.join("state"))?;
            let c = ClientId(1);
            let pool = TaskPool::new("exhibit-button-test", 1, 1)?;
            let mut panels = Panels::default();
            panels.define(
                &mut rt.host,
                c,
                Surface {
                    slot: 42,
                    asset: "panel.gyu".into(),
                    origin: [0, 0],
                    level: 16,
                },
            )?;
            for (id, x, atlas) in [(10, 0, "atlas.gyu"), (11, 2, "other.gyu")] {
                let csv =
                    format!("0,1,42,{id},{x},0,{atlas},-2,1,0,-1,-1,,0,0,0,0,0,0,0,0,0,0,0,0");
                panels.bind(&mut rt.host, c, &pool, Button::parse(csv.as_bytes())?)?;
                let deadline = Instant::now() + Duration::from_secs(10);
                while !panels.poll(&mut rt.host, c)? {
                    ensure!(Instant::now() < deadline, "button job timed out");
                    std::thread::yield_now();
                }
            }
            let layer = &panels.layers[&42];
            assert_eq!(layer.items[&10].group, 0);
            assert_eq!(layer.items[&11].pos, [2, 0]);
            let image = rt
                .host
                .published_image_resource(c, layer.published.as_deref().unwrap())?
                .unwrap();
            assert_eq!(
                &*image.rgba(),
                &[4, 2, 1, 9, 5, 2, 1, 15, 4, 2, 1, 80, 5, 2, 1, 255]
            );
            panels.character_layers = vec![Some(42), None];
            panels.disable(&mut rt.host, c, &pool, 1001, 10)?;
            panels.disable(&mut rt.host, c, &pool, 42, 999)?;
            assert!(!panels.pending());
            panels.disable(&mut rt.host, c, &pool, 1000, 11)?;
            let deadline = Instant::now() + Duration::from_secs(10);
            while !panels.poll(&mut rt.host, c)? {
                ensure!(Instant::now() < deadline, "disabled button job timed out");
                std::thread::yield_now();
            }
            let layer = &panels.layers[&42];
            assert_eq!(layer.items[&11].enable_count, -1);
            let image = rt
                .host
                .published_image_resource(c, layer.published.as_deref().unwrap())?
                .unwrap();
            assert_eq!(
                &*image.rgba(),
                &[4, 2, 1, 9, 5, 2, 1, 15, 8, 2, 1, 80, 9, 2, 1, 255]
            );
            let mut selection = Selection::new(0, 1300);
            let press = InputFrame {
                buttons_down: buttons::MOUSE_LEFT,
                buttons_pressed: buttons::MOUSE_LEFT,
                ..InputFrame::default()
            };
            let release = InputFrame::default();
            assert_eq!(selection.poll(&panels, release, Some([1, 0])), None);
            assert_eq!(selection.poll(&panels, press, Some([2, 0])), None);
            assert_eq!(selection.poll(&panels, release, Some([2, 0])), None);
            assert_eq!(selection.poll(&panels, press, Some([1, 0])), None);
            assert_eq!(selection.poll(&panels, release, Some([4, 0])), None);
            assert_eq!(selection.poll(&panels, press, Some([1, 0])), None);
            assert_eq!(selection.poll(&panels, release, None), None);
            panels.control_input(42, false, false);
            assert_eq!(selection.poll(&panels, press, Some([1, 0])), None);
            assert_eq!(selection.poll(&panels, release, Some([1, 0])), None);
            panels.control_input(42, true, false);
            assert_eq!(selection.poll(&panels, press, Some([1, 0])), None);
            assert_eq!(selection.poll(&panels, release, Some([1, 0])), Some(10));
            panels.disable(&mut rt.host, c, &pool, 42, 11)?;
            assert!(!panels.pending());
            assert_eq!(panels.layers[&42].items[&11].enable_count, -2);
            // Animate the composed parent and verify the shared render state
            // still points at the same image throughout the move and fade.
            use crate::panel_animation::{Animations, Spec};
            let mut animations = Animations::default();
            let fade = format!("0,1,42,0,800,0{}", ",-1,0,0,0".repeat(7));
            let movement = format!("0,800,0,0,42,80,40,0{}", ",-1,0,0,0".repeat(5));
            animations.begin(
                Spec::parse(Kind::Fade, fade.as_bytes())?,
                &panels,
                100,
                false,
            )?;
            animations.begin(
                Spec::parse(Kind::Move, movement.as_bytes())?,
                &panels,
                100,
                false,
            )?;
            assert!(animations.waiting());
            animations.tick(&mut panels, &mut rt.host, c, 500)?;
            let scene = rt.inspect();
            let shown = &scene["engine"]["layers"]["clients"]["1"]["298"];
            assert_eq!(shown["opacity"], 128);
            assert_eq!(shown["rect"], serde_json::json!([40.0, 20.0, 4.0, 1.0]));
            assert_eq!(
                shown["paint"]["asset"].as_str(),
                panels.layers[&42].published.as_deref()
            );
            animations.tick(&mut panels, &mut rt.host, c, 901)?;
            animations.leave(Kind::Fade, 0, true);
            assert!(!animations.waiting());
            assert_eq!(
                rt.inspect()["engine"]["layers"]["clients"]["1"]["298"]["opacity"],
                0
            );
            panels.set_values(&mut rt.host, c, 42, Kind::Fade, [16, 0])?;
            let tail = ",-1,0,0,0".repeat(6);
            let mut exact = Animations::default();
            // An unbound slot's lane draws nothing in any form (async,
            // other timing, nonzero target).
            for accepted in [
                "0,1,42,0,500,0,44,0,500,0",
                "0,0,42,0,499,0,44,0,500,0",
                "0,0,42,0,500,0,44,1,500,0",
            ] {
                let spec = Spec::parse(Kind::Fade, format!("{accepted}{tail}").as_bytes())?;
                let mut fresh = Animations::default();
                assert!(fresh.begin(spec, &panels, 1000, false).is_ok());
            }
            let spec = Spec::parse(
                Kind::Fade,
                format!("0,0,42,0,500,0,44,0,500,0{tail}").as_bytes(),
            )?;
            exact.begin(spec, &panels, 1000, false)?;
            exact.tick(&mut panels, &mut rt.host, c, 1468)?;
            assert!(exact.waiting());
            assert_eq!(panels.values(42, Kind::Fade)?, [1, 0]);
            exact.tick(&mut panels, &mut rt.host, c, 1469)?;
            assert!(!exact.waiting());
            assert_eq!(panels.values(42, Kind::Fade)?, [0, 0]);
            assert!(!panels.is_bound(44));
            assert!(panels.remove(&mut rt.host, c, 42).is_err());
            panels.erase_items(&mut rt.host, c, 7, None, 0, 255)?;
            assert!(!panels.pending());
            panels.erase_items(&mut rt.host, c, 0, Some(42), 11, -1)?;
            let deadline = Instant::now() + Duration::from_secs(10);
            while !panels.poll(&mut rt.host, c)? {
                ensure!(Instant::now() < deadline, "range erase did not complete");
                std::thread::yield_now();
            }
            let layer = &panels.layers[&42];
            assert_eq!(layer.items.keys().copied().collect::<Vec<_>>(), vec![10]);
            let image = rt
                .host
                .published_image_resource(c, layer.published.as_deref().unwrap())?
                .unwrap();
            assert_eq!(
                &*image.rgba(),
                &[4, 2, 1, 9, 5, 2, 1, 15, 0, 2, 1, 80, 0, 2, 1, 255]
            );
            panels.erase_items(&mut rt.host, c, 0, None, 0, 255)?;
            while !panels.poll(&mut rt.host, c)? {
                ensure!(Instant::now() < deadline, "group erase did not complete");
                std::thread::yield_now();
            }
            assert!(panels.layers[&42].items.is_empty());
            panels.remove(&mut rt.host, c, 42)?;
            panels.remove(&mut rt.host, c, 42)?;
            assert!(!panels.is_bound(42));
            assert!(rt.inspect()["engine"]["layers"]["clients"]["1"]["298"].is_null());
            Ok(())
        })();
        fs::remove_dir_all(dir)?;
        result
    }
}
