// SPDX-License-Identifier: MPL-2.0
//! Foreground reset/preparation receipt for the original in-task HUD.
//! Separate from 27C80 boot art, the package queue, M2V and kiosk stills.
use super::{BACKDROP_LAYER, LoadingBackdrop, MAIN, SCREEN};
use crate::ss::Runtime;
use crysirror_core::state::ClientId;
use crysirror_scene::layer::{LayerCommand, LayerSystem, Paint, Primitive};
use serde_json::{Value, json};

pub(super) const DAGGER_LAYER: u32 = 0x4e44_0007;
const DAGGER_ORDER: [i32; 2] = [-100, 1];
const DAGGER_RECT: [i32; 4] = [1030, 520, 128, 128];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Quad {
    tile: u32,
    byte: u8,
}

impl Quad {
    fn layer(self) -> Value {
        let u = self.tile as f32 / 32.;
        json!({"op":"put","layer":{
            "id": DAGGER_LAYER, "order": DAGGER_ORDER, "rect": DAGGER_RECT,
            "uv": [u, 0., u + 1. / 32., 1.],
            "paint":{"kind":"image", "asset":format!("{MAIN}/boot1/coin.dds"),
                "tint":[self.byte,self.byte,self.byte,255]}
        }})
    }
}

/// Only accepted batches from the ordinary ND screen paths are mirrored.
/// No asset pixels are sampled and no output or renderer is started here.
/// Unknown operation kinds or unexpected composition never qualify.
#[derive(Clone, Default)]
struct Composition {
    retained: LayerSystem,
    last_put: std::collections::HashMap<u32, Value>,
    invalid: bool,
    opaque: Option<Ticket>,
    quad: Option<Quad>,
}

impl Composition {
    fn accepted(&mut self, client: ClientId, active: Option<Ticket>, layers: &[Value]) {
        if self.invalid || layers.is_empty() {
            return;
        }
        let mut commands = Vec::with_capacity(layers.len());
        for v in layers {
            if v["op"] == "put"
                && let Some(id) = v["layer"]["id"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                && id != BACKDROP_LAYER
                && self.last_put.get(&id) == Some(v)
            {
                // Most HUD batches replace transparent placeholders with
                // the identical record. Avoid copying or validating them twice.
                continue;
            }
            let Ok(command) = serde_json::from_value::<LayerCommand>(v.clone()) else {
                self.invalid = true;
                break;
            };
            let id = match &command {
                LayerCommand::Put { layer } => layer.id,
                LayerCommand::Remove { id } | LayerCommand::SetSolidColor { id, .. } => *id,
                _ => {
                    // A state/motion we don't track can influence a later
                    // draw. Fail closed rather than using nominal rects.
                    self.invalid = true;
                    break;
                }
            };
            if id == BACKDROP_LAYER {
                self.opaque = if *v == LoadingBackdrop::Black.layer() {
                    active.filter(|a| a.task.request_blackout)
                } else {
                    None
                };
            }
            if matches!(command, LayerCommand::Put { .. }) {
                self.last_put.insert(id, v.clone());
            } else {
                self.last_put.remove(&id);
            }
            commands.push(command);
        }
        if self.invalid
            || (!commands.is_empty() && self.retained.apply_batch(client, &commands).is_err())
        {
            self.invalid = true;
            self.opaque = None;
        }
    }

    fn transmission(&self, client: ClientId, task: Ticket) -> Option<f32> {
        if self.invalid || self.opaque != Some(task) {
            return None;
        }
        let frame = self.retained.frame(SCREEN).ok()?;
        let cover = frame
            .iter()
            .find(|p| p.id == BACKDROP_LAYER && p.owner == client.0)?;
        if !matches!(
            cover.paint,
            Paint::Solid {
                color: [0, 0, 0, 255]
            }
        ) || cover.opacity != 255
            || cover.order != [-100, 0]
            || cover.clip != Some([0., 0., 1280., 720.])
            || cover.quad
                != [
                    [0., 0., 0., 1.],
                    [1280., 0., 0., 1.],
                    [1280., 720., 0., 1.],
                    [0., 720., 0., 1.],
                ]
            || !plain(cover)
        {
            return None;
        }
        if frame.iter().any(|p| {
            if p.id == DAGGER_LAYER && p.owner == client.0 {
                return false;
            }
            // These cannot be assigned a reliable local alpha bound.
            if !plain(p) || matches!(p.paint, Paint::WorldView) {
                return true;
            }
            // A later draw can obscure the glyph OR change the black
            // underneath it, including a same-order/different-ID layer
            // between the accepted matte and the dagger.
            crysirror_scene::layer::compare_primitives(p, cover).is_gt() && covers_corner(p)
        }) {
            return None;
        }
        Some(0.)
    }
}

fn plain(p: &Primitive) -> bool {
    p.target.is_none()
        && p.output.is_none()
        && p.composite.is_none()
        && p.filter.is_none()
        && p.depth_order.is_none()
        && p.tie_order.is_none()
        && p.puppet.is_none()
        && p.coverage == crysirror_scene::layer::coverage::Operation::None
        && p.blend == crysirror_scene::layer::Blend::Normal
}

fn covers_corner(p: &Primitive) -> bool {
    if p.opacity == 0 {
        return false;
    }
    match &p.paint {
        Paint::Solid { color } if color[3] == 0 => return false,
        Paint::Image { tint, .. } if tint[3] == 0 => return false,
        Paint::Solid { .. } | Paint::Image { .. } => {}
        Paint::Text { text, color, .. } => return !text.is_empty() && color[3] != 0,
        Paint::GlyphRun { glyphs, color, .. } => return !glyphs.is_empty() && color[3] != 0,
        _ => return true,
    }
    let low = [
        p.quad.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min),
        p.quad.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min),
    ];
    let high = [
        p.quad
            .iter()
            .map(|v| v[0])
            .fold(f32::NEG_INFINITY, f32::max),
        p.quad
            .iter()
            .map(|v| v[1])
            .fold(f32::NEG_INFINITY, f32::max),
    ];
    let [x, y, w, h] = DAGGER_RECT.map(|v| v as f32);
    [x, y]
        .into_iter()
        .zip([x + w, y + h])
        .zip(low.into_iter().zip(high))
        .all(|((lo, hi), (a, b))| a < hi && b > lo)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Task {
    at: (usize, usize),
    address: u32,
    timer: bool,
    /// Whether the original also requests an owned blackout. This is
    /// admission, never proof that the setting reached the compositor.
    request_blackout: bool,
}

impl Task {
    pub(super) fn selected(rt: &Runtime) -> anyhow::Result<Option<Self>> {
        rt.inner
            .task
            .map(|at| -> anyhow::Result<Self> {
                let sub = &rt.inner.tasks.nodes[at.0].subnodes[at.1];
                let address = sub.address;
                let cont = rt.dc.mem.u32(address + 0x28)?;
                let m = rt.dc.mem.u32(address + 0x40)?;
                let has_params = m != 0 && rt.dc.mem.u32(m + 0x0c)? != 0;
                // 7DF94C timer predicate is wider than 7DFE08/7DFD2C,
                // which do not use the flag-only case to request a blackout.
                let request_blackout = cont != 0 || has_params;
                Ok(Self {
                    at,
                    address,
                    request_blackout,
                    timer: request_blackout || rt.dc.mem.u32(address + 0x24)? & 0x800 != 0,
                })
            })
            .transpose()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Ticket {
    task: Task,
    serial: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Preparing,
    EarlyRetire,
    LateRetire,
}

#[derive(Clone, Copy, Debug)]
struct Window {
    phase: Phase,
    start: f32,
    end: f32,
}

impl Window {
    fn open(t: f32) -> Self {
        Self {
            phase: Phase::Preparing,
            start: t + 5.,
            end: t + 1_000_000.,
        }
    }

    fn retire(&mut self, now: f32) {
        if self.phase != Phase::Preparing {
            return;
        }
        if now < self.start {
            self.start = now + 10_000.;
            self.phase = Phase::EarlyRetire;
        } else {
            self.end = now + 1.;
            self.phase = Phase::LateRetire;
        }
    }
}

#[derive(Clone, Copy)]
struct Active {
    ticket: Ticket,
    window: Window,
}

#[derive(Default)]
pub(super) struct Preparation {
    epoch_ms: Option<u64>,
    serial: u64,
    active: Option<Active>,
    screen: Composition,
}

impl Preparation {
    fn time(&self, at_ms: u64) -> f32 {
        // Native C62E8/C6170 read E60200+236 as signed ticks × this exact
        // f32 constant. Use the host's monotonic clock, not Stage script time
        // (that resets at a task and may pause) or an assumed frame rate.
        let ms = at_ms.saturating_sub(self.epoch_ms.unwrap_or(at_ms));
        let ticks = (u128::from(ms) * 3 / 10) as i32;
        ticks as f32 * f32::from_bits(0x3b5a740e)
    }

    /// Called after the actual cold-preparation engine transaction succeeds.
    /// The caller passes no candidate for raw viewers or inspection steps.
    pub(super) fn issued(&mut self, task: Option<Task>, now: u64) {
        let serial = self.serial.checked_add(1);
        self.active = None;
        let Some(serial) = serial else { return };
        self.serial = serial;
        self.epoch_ms.get_or_insert(now);
        if let Some(task) = task.filter(|task| task.timer) {
            self.active = Some(Active {
                ticket: Ticket { task, serial },
                window: Window::open(self.time(now)),
            });
        }
    }

    /// Resident task switch, not a request to paint black for a stream.
    pub(super) fn replace_without_preparation(&mut self) {
        self.active = None;
    }

    fn active_ticket(&self) -> Option<Ticket> {
        self.active.map(|a| a.ticket)
    }

    pub(super) fn observe_screen_batch(&mut self, client: ClientId, layers: &[Value]) {
        let active = self.active_ticket();
        self.screen.accepted(client, active, layers);
        if layers.iter().any(|v| *v == Self::remove_quad()) {
            self.screen.quad = None;
        }
    }

    pub(super) fn remove_quad() -> Value {
        json!({"op":"remove","id":DAGGER_LAYER})
    }

    /// Check the exact post-commit commands before permitting a formerly
    /// visible quad to live through the same atomic presentation batch.
    pub(super) fn remove_for_batch(
        &self,
        client: ClientId,
        layers: &[Value],
        replaces: bool,
    ) -> bool {
        if self.screen.quad.is_none() {
            return false;
        }
        if replaces {
            return true;
        }
        if layers.is_empty() {
            return false;
        }
        let Some(ticket) = self.active_ticket() else {
            return true;
        };
        let mut future = self.screen.clone();
        future.accepted(client, Some(ticket), layers);
        future.transmission(client, ticket).is_none()
    }

    /// Desired new quad, if different from the already accepted paint.
    /// It can only use the exact accepted opaque layer already supplied by
    /// ordinary loading for this generation; this never creates a blackout.
    pub(super) fn presentation(&self, client: ClientId, now: u64) -> Option<(Value, Option<Quad>)> {
        let desired = self.active.and_then(|a| {
            let now = self.time(now);
            if now < a.window.start || now > a.window.end {
                return None;
            }
            let transmission = self.screen.transmission(client, a.ticket)?;
            let (tile, strength) = sample(a.window, now, transmission)?;
            Some(Quad {
                tile,
                byte: (strength.clamp(0., 1.) * 255.).round() as u8,
            })
        });
        (self.screen.quad != desired)
            .then(|| (desired.map_or_else(Self::remove_quad, Quad::layer), desired))
    }

    pub(super) fn quad_committed(&mut self, client: ClientId, command: Value, quad: Option<Quad>) {
        self.observe_screen_batch(client, &[command]);
        self.screen.quad = quad;
    }

    /// Pin the current concrete preparation before attempting publication.
    fn ticket(&self, task: Option<Task>) -> Option<Ticket> {
        self.active
            .filter(|a| Some(a.ticket.task) == task)
            .map(|a| a.ticket)
    }

    fn completed(&mut self, ticket: Ticket, now: u64) -> bool {
        let time = self.time(now);
        let Some(a) = self.active.as_mut().filter(|a| a.ticket == ticket) else {
            return false;
        };
        if a.window.phase != Phase::Preparing {
            return false;
        }
        a.window.retire(time);
        true
    }

    /// Only the real startup-world submission retires this request; an
    /// empty queue, asset decode, an admitted movie or a failed submission
    /// is not completion. The closure does not generate a video or draw.
    pub(super) fn publish_prepared_world<E>(
        &mut self,
        task: Option<Task>,
        publish: impl FnOnce() -> Result<u64, E>,
    ) -> Result<(), E> {
        let ticket = self.ticket(task);
        let submitted_ms = publish()?;
        if let Some(ticket) = ticket {
            self.completed(ticket, submitted_ms);
        }
        Ok(())
    }

    pub(super) fn readback(&self) -> serde_json::Value {
        self.active
            .map(|a| {
                serde_json::json!({
                    "task_address": a.ticket.task.address,
                    "generation": a.ticket.serial,
                    "phase": match a.window.phase {
                        Phase::Preparing => "preparing",
                        Phase::EarlyRetire => "retired-before-start",
                        Phase::LateRetire => "retired-after-start",
                    },
                    "timer_start_s": a.window.start,
                    "timer_end_s": a.window.end,
                    "native_would_request_blackout": a.ticket.task.request_blackout,
                    // We do not yet have a corresponding completed, same-owner
                    // loading setting. Never reinterpret the underlay as one.
                    "blackout_publication": "unavailable",
                })
            })
            .unwrap_or_default()
    }
}

/// C6170 gate, before the draw command; admitted scene matte evidence
/// chooses the transmission, not a brightness estimate of arbitrary art.
fn sample(w: Window, now: f32, transmission: f32) -> Option<(u32, f32)> {
    let dark = 1. - transmission;
    if now < w.start || now > w.end || dark < 0.95 {
        return None;
    }
    let age = now - w.start;
    let strength = age.min(1.) * ((dark - 0.95) * 20.);
    if strength < 0.01 {
        return None;
    }
    Some(((age.fract() * 32.) as u32, strength))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exact C6170 evaluation used with the P608 independent PPU oracle.
    /// A controlled sample is not permission to emit a production quad.
    fn original_quad(
        w: Window,
        tick: i32,
        transmitted: Option<f32>,
        scale: f32,
    ) -> Option<(u32, f32, [i32; 4], [f32; 4])> {
        let now = tick as f32 * f32::from_bits(0x3b5a740e);
        let (frame, strength) = sample(w, now, transmitted?)?;
        Some((
            frame,
            strength,
            [1030, 520, 128, (128. * scale) as i32],
            [frame as f32 / 32., 0., 1. / 32., 1.],
        ))
    }

    #[test]
    fn native_loading_hud_publication_retirement_is_owned() {
        let same = Task {
            at: (3, 4),
            address: 0x7038,
            timer: true,
            request_blackout: true,
        };
        let different = Task { at: (4, 4), ..same };
        let side_task = Task {
            timer: false,
            request_blackout: false,
            ..different
        };
        let mut p = Preparation::default();
        p.issued(None, 0);
        p.issued(Some(same), 10_000);
        let old = p.ticket(Some(same)).unwrap();
        assert!(
            p.publish_prepared_world(Some(same), || Err("failure"))
                .is_err()
        );
        p.publish_prepared_world(Some(different), || Ok::<_, ()>(10_250))
            .unwrap();
        assert_eq!(p.active.unwrap().window.phase, Phase::Preparing);
        p.publish_prepared_world(Some(same), || Ok::<_, ()>(10_500))
            .unwrap();
        assert_eq!(p.active.unwrap().window.phase, Phase::EarlyRetire);
        assert!(!p.completed(old, 20_000));
        assert!(original_quad(p.active.unwrap().window, 4700, Some(0.), 1.).is_none());

        p.issued(Some(same), 10_000);
        assert_ne!(old, p.ticket(Some(same)).unwrap());
        assert!(!p.completed(old, 16_000));
        p.publish_prepared_world(Some(same), || Ok::<_, ()>(16_000))
            .unwrap();
        let w = p.active.unwrap().window;
        assert_eq!(w.phase, Phase::LateRetire);
        assert!(original_quad(w, 5100, Some(0.), 1.).is_some());
        assert!(original_quad(w, 5101, Some(0.), 1.).is_none());
        assert!(original_quad(w, 4899, Some(0.10), 1.).is_none());
        assert!(original_quad(w, 4899, None, 1.).is_none());

        p.replace_without_preparation();
        assert!(p.ticket(Some(same)).is_none());
        p.issued(Some(side_task), 20_000);
        assert!(p.readback().is_null());
    }

    #[test]
    fn loading_hud_quad_needs_committed_blackout_and_uncovered_corner() {
        let c = ClientId(1);
        let task = Task {
            at: (1, 2),
            address: 0x7038,
            timer: true,
            request_blackout: true,
        };
        let mut p = Preparation::default();
        let black = LoadingBackdrop::Black.layer();
        let clear = LoadingBackdrop::Clear.layer();
        p.issued(None, 0);
        p.observe_screen_batch(c, &[black.clone()]);
        p.issued(Some(task), 10_000);
        // A previously black scene, old generation, or mere forecast is
        // never accepted as a published matte for the new setup.
        assert!(p.presentation(c, 15_320).is_none());
        p.observe_screen_batch(c, &[clear.clone(), black.clone()]);
        assert!(p.presentation(c, 14_999).is_none());
        assert!(p.presentation(c, 15_000).is_none());

        let (cmd, visible) = p
            .presentation(c, 15_320)
            .expect("same-generation opaque matte");
        p.quad_committed(c, cmd.clone(), visible);
        let frame = p.screen.retained.frame(SCREEN).unwrap();
        let ids: Vec<_> = frame.iter().map(|x| x.id).collect();
        assert_eq!(ids, [BACKDROP_LAYER, DAGGER_LAYER]);
        let glyph = &frame[1];
        let Paint::Image { asset, tint } = &glyph.paint else {
            panic!("not original image")
        };
        assert_eq!(tint, &[82, 82, 82, 255]);
        assert_eq!(asset, &format!("{MAIN}/boot1/coin.dds"));
        assert_eq!(glyph.uv, [10. / 32., 0., 11. / 32., 1.]);
        assert_eq!(glyph.order, DAGGER_ORDER);
        assert_eq!(glyph.quad[0], [1030., 520., 0., 1.]);
        assert_eq!(glyph.quad[2], [1158., 648., 0., 1.]);

        let other = |id, rect, value| {
            json!({"op":"put","layer":{
                "id":id,"rect":rect,"paint":{"kind":"solid","color":value}
            }})
        };
        let fade = super::super::FADE_LAYER;
        assert!(!p.remove_for_batch(c, &[other(fade, [0, 0, 1280, 720], [0, 0, 0, 0])], false));
        assert!(!p.remove_for_batch(c, &[other(fade, [0, 0, 200, 150], [0, 0, 0, 255])], false));
        assert!(p.remove_for_batch(c, &[other(fade, [0, 0, 1280, 720], [0, 0, 0, 255])], false));
        let mut between = other(fade + 30, [1035, 521, 8, 8], [255, 255, 255, 255]);
        between["layer"]["order"] = json!([-100, 0]);
        assert!(p.remove_for_batch(c, &[between], false));
        let media = json!({"op":"put","layer":{"id":super::super::MOVIE_LAYER,
            "rect":[0,0,1280,720],"paint":{"kind":"image","asset":super::super::MOVIE_SURFACE}}});
        assert!(p.remove_for_batch(c, &[media.clone()], false));
        let ui = json!({"op":"put","layer":{"id":super::super::UI_LAYER,
            "rect":[1000,500,240,100],"paint":{"kind":"image","asset":"title"}}});
        assert!(p.remove_for_batch(c, &[ui], false));
        assert!(p.remove_for_batch(
            c,
            &[LoadingBackdrop::DiscImage("boot1/cont.eng.dds").layer()],
            false
        ));
        assert!(p.remove_for_batch(c, &[clear.clone()], false));

        let ticket = p.active_ticket().unwrap();
        assert!(p.completed(ticket, 16_000));
        // Published exact opaque matter survives the preparation receipt;
        // native late retirement permits the timed tail, not a new fade.
        let (tail, q) = p.presentation(c, 16_500).expect("retired but still black");
        p.quad_committed(c, tail, q);
        let (remove, none) = p.presentation(c, 17_004).unwrap();
        assert_eq!(remove, Preparation::remove_quad());
        assert!(none.is_none());
        p.quad_committed(c, remove, none);
        p.issued(Some(task), 18_000);
        assert!(p.presentation(c, 24_000).is_none());
        p.observe_screen_batch(c, &[clear, black.clone()]);
        let ticket = p.active_ticket().unwrap();
        assert!(p.completed(ticket, 18_010));
        assert!(p.presentation(c, 24_000).is_none());
        p.issued(
            Some(Task {
                request_blackout: false,
                ..task
            }),
            24_100,
        );
        p.observe_screen_batch(c, &[black]);
        assert!(p.presentation(c, 30_000).is_none());
    }

    #[cfg(feature = "runtime")]
    #[test]
    #[ignore = "uses installed BCAS20097 atlas and tasks"]
    fn installed_loading_hud_uses_native_task_rules_and_phurba_atlas() -> anyhow::Result<()> {
        let root = std::env::var_os("UNCHARTED2_ROOT")
            .ok_or_else(|| anyhow::anyhow!("UNCHARTED2_ROOT"))?;
        let atlas = std::path::Path::new(&root)
            .join(super::super::MAIN)
            .join("boot1/coin.dds");
        let raw = std::fs::read(atlas)?;
        assert_eq!(&raw[..4], b"DDS ");
        assert_eq!(&raw[84..88], b"DXT1");
        assert_eq!(u32::from_le_bytes(raw[12..16].try_into()?), 128);
        assert_eq!(u32::from_le_bytes(raw[16..20].try_into()?), 4096);
        let data = super::super::tests::installed_archive("p609-loading-hud", "dc1.psarc")?;
        let mut stage = super::super::Stage::default();
        let mut game = crate::game::Game::boot(&data, &mut stage)?;
        let indexes = |rt: &Runtime, chapter: &str, name: &str| {
            let n = rt
                .inner
                .tasks
                .nodes
                .iter()
                .position(|n| n.name == chapter)
                .unwrap();
            let i = rt.inner.tasks.nodes[n]
                .subnodes
                .iter()
                .position(|s| s.name == name)
                .unwrap();
            (n, i)
        };
        let mut p = Preparation::default();
        p.issued(None, 0);
        for (chapter, name, armed, requests) in [
            ("train-wreck-first", "train-wreck-climb", true, true),
            ("museum", "museum-start", true, true),
            ("museum", "museum-tower", true, true),
            ("train-wreck-first", "movie-intro-cliffhanger", true, true),
            ("train-wreck-first", "movie-wrk-find-dagger", true, true),
            ("main-menu", "menu", true, false),
            ("main-menu", "autosave-warning", false, false),
            ("train-wreck-first", "train-wreck-weather", false, false),
            ("train-wreck-first", "load-tw-a-high", false, false),
        ] {
            let at = indexes(&game.rt, chapter, name);
            game.rt.select_task(at)?;
            let task = Task::selected(&game.rt)?.unwrap();
            assert_eq!(
                (task.timer, task.request_blackout),
                (armed, requests),
                "{name}"
            );
            p.issued(Some(task), 10_000);
            assert_eq!(p.ticket(Some(task)).is_some(), armed);
            let Some(active) = p.active else { continue };
            let w = active.window;
            // Use the actual authored ordinary task identities and the real
            // hosted CPU layer extract, independently of the PPU quad samples.
            if matches!(name, "train-wreck-climb" | "museum-start" | "museum-tower") {
                let client = ClientId(1);
                p.observe_screen_batch(
                    client,
                    &[
                        LoadingBackdrop::Clear.layer(),
                        LoadingBackdrop::Black.layer(),
                    ],
                );
                let (op, visible) = p
                    .presentation(client, 15_320)
                    .expect("installed task with same-generation accepted black matte");
                p.quad_committed(client, op, visible);
                let frame = p.screen.retained.frame(SCREEN)?;
                let quad = frame.iter().find(|p| p.id == DAGGER_LAYER).unwrap();
                assert_eq!(quad.uv, [10. / 32., 0., 11. / 32., 1.], "{name}");
                let remove = Preparation::remove_quad();
                assert!(p.remove_for_batch(client, &[LoadingBackdrop::Clear.layer()], false));
                p.quad_committed(client, remove, None);
            }
            for (tick, t, scale, frame, strength) in [
                (4499, 0., 1., None, 0.),
                (4500, 0., 1., None, 0.),
                (4501, 0., 1., None, 0.),
                (4504, 0., 1., Some(0), 0.0133333),
                (4596, 0., 1., Some(10), 0.3200007),
                (4700, 0.04, 1., Some(21), 0.1333333),
                (4799, 0.051, 1., None, 0.),
                (4800, 0.05, 1., None, 0.),
                (4801, 0.049, 1., Some(0), 0.0199997),
                (4801, 0.049, 1.25, Some(0), 0.0199997),
                (5010, 0.02, 1., Some(22), 0.6000006),
            ] {
                let got = original_quad(w, tick, Some(t), scale);
                assert_eq!(got.map(|q| q.0), frame, "{name} tick {tick}");
                if let Some((tile, a, rect, uv)) = got {
                    assert!((a - strength).abs() <= 1e-6, "{name} tick {tick}: {a}");
                    assert_eq!(rect, [1030, 520, 128, (128. * scale) as i32]);
                    assert_eq!(uv, [tile as f32 / 32., 0., 1. / 32., 1.]);
                }
            }
        }
        Ok(())
    }
}
