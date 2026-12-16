//! Kimaten room services. The scenario chooses the map, enabled actions and branch destinations.
use crate::mes::{
    Module,
    machine::{Event, Library, Machine, Value},
};
use crate::profile::{Area, CANVAS, areas, read, resource_name as resource, verify_bytes};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::service::ClientStorage;
use std::collections::BTreeMap;
mod checkpoint;
mod highlight;
pub(crate) mod notebook;
mod surface;
pub(crate) use surface::read_rule;
mod voice;
pub(crate) use highlight::ActiveHighlight;
pub(crate) use voice::VoiceTrack;
#[cfg(test)]
mod tests;
pub(crate) use checkpoint::LIMIT as CHECKPOINT_LIMIT;

pub(crate) struct Maps {
    pub(crate) actions: Vec<Area>,
    pub(crate) hotspot_controls: Vec<Area>,
    pub(crate) notebook_controls: Vec<Area>,
    masks: BTreeMap<String, Vec<u8>>,
    highlights: BTreeMap<(String, u8), highlight::Highlight>,
}

impl Maps {
    pub(crate) fn load(storage: &dyn ClientStorage) -> Result<Self> {
        let actions = areas(
            storage,
            "ACTSELECT",
            "3d06504de37460fd0c7d9b35ec190467051db517505565d9cd58a92289095e54",
        )?;
        let mut masks = BTreeMap::new();
        for (name, sha) in [
            (
                "BG009_03_A.CAREA",
                "2ddad7e823873296114fab2727035570eb0c64001067ab5c38d323f0cc25cdfb",
            ),
            (
                "BG009_A.CAREA",
                "76a6efba88d61730fb7832cdfc36fb062cdd6e349f70d86840a2d3abc27914fa",
            ),
        ] {
            let bytes = read(
                storage,
                &format!("silky/data/{name}"),
                u64::from(CANVAS[0] * CANVAS[1]),
            )?;
            ensure!(
                bytes.len() == (CANVAS[0] * CANVAS[1]) as usize,
                "invalid room map dimensions"
            );
            verify_bytes(&bytes, sha, name)?;
            masks.insert(name.to_owned(), bytes);
        }
        let hotspot_controls = areas(
            storage,
            "AREASELECT",
            "a13617053756e2079b6762834b17bf6f92bb993bd7caa7cf22c6a6086a305d2b",
        )?;
        let mut highlights = BTreeMap::new();
        for (name, mask) in &masks {
            for id in 1..=4 {
                if let Some(region) = highlight::Highlight::from_map(mask, CANVAS, id) {
                    highlights.insert((name.clone(), id), region);
                }
            }
        }
        Ok(Self {
            actions,
            hotspot_controls,
            notebook_controls: areas(storage, "NOTEBOOK", "9d72a66aa13e7de918ff395f6c7d29a12730df3bfc206e9ab815a69de02aef7b")?,
            masks,
            highlights,
        })
    }

    pub(crate) fn at(&self, wait: &Wait, x: i32, y: i32) -> Option<i32> {
        let controls = if matches!(wait, Wait::Hotspot { .. }) {
            &self.hotspot_controls
        } else {
            &self.actions
        };
        let area = controls.iter().find(|a| a.hit(x, y)).map(|a| a.id);
        match wait {
            Wait::Action(enabled) => {
                let i = usize::try_from(area?).ok()?;
                enabled
                    .get(i)
                    .copied()
                    .filter(|&on| on)
                    .map(|_| i as i32 + 1)
            }
            Wait::Hotspot { member, count } => {
                if area == Some(256) {
                    return Some(100);
                }
                if area.is_some_and(|id| id >= 0xf00) {
                    return None;
                }
                let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
                if x >= CANVAS[0] || y >= CANVAS[1] {
                    return None;
                }
                let id = *self.masks.get(member)?.get((y * CANVAS[0] + x) as usize)?;
                (id > 0 && id <= *count).then_some(i32::from(id))
            }
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Wait {
    Dispatch,
    Action([bool; 4]),
    Hotspot { member: String, count: u8 },
    LoadVoice(String),
    LoadModule(String),
    Cover { rgb: u32, reveal: bool, steps: u32, step: u32 },
    Delay(u32),
    PlayEffect { lane: u8, path: String },
    StopEffect { lane: u8, fade_steps: Option<u32> },
    AutoRead,
    ShowNotices,
    NotebookHint,
    Surface,
    Frame,
    Message,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct StandingChange {
    pub source: crate::story::Scene,
    pub pc: usize,
    pub steps: u32,
    pub step: u32,
}

impl StandingChange {
    pub(crate) fn channel(&self, from: u8, to: u8) -> u8 {
        if self.steps == 0 { return to; }
        let delta = i64::from(to) - i64::from(from);
        (i64::from(from) + delta * i64::from(self.step) / i64::from(self.steps)) as u8
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Room {
    scenario: String,
    #[serde(skip)]
    loaded_module: Option<std::sync::Arc<Module>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    previous_reads: BTreeMap<String, std::collections::BTreeSet<i32>>,
    #[serde(default)]
    read_labels: std::collections::BTreeSet<i32>,
    vm: Machine,
    pub(crate) wait: Wait,
    #[serde(skip)]
    pub(crate) hover: Option<i32>,
    pub(crate) scene: crate::story::Scene,
    text: String,
    speaker: Option<String>,
    voice: Option<String>,
    lip_curve: Option<String>,
    #[serde(default)]
    pub(crate) voice_track: Option<VoiceTrack>,
    model: Option<(i32, crate::story::StandingModels)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) standing_change: Option<StandingChange>,
    pending_background: Option<String>,
    staged_background: Option<String>,
    #[serde(skip)]
    surface: surface::SurfaceTask,
    cover: Option<u32>,
    acknowledged: bool,
    pub(crate) page: Option<crate::story::Page>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) notices: Vec<String>,
}

impl Room {
    pub(crate) fn surface_tween(&self) -> Option<(&str, surface::RuleTween)> {
        if let surface::SurfaceTask::Running(tween) = self.surface {
            Some((self.staged_background.as_deref()?, tween))
        } else {
            None
        }
    }

    pub(crate) fn advance_surface(&mut self, skip: bool) -> Result<()> {
        let surface::SurfaceTask::Running(tween) = &mut self.surface else {
            bail!("no surface task is attached");
        };
        tween.advance(skip);
        Ok(())
    }

    pub(crate) fn cover_color(&self) -> Option<[u8; 4]> {
        let (rgb, alpha) = if let Wait::Cover { rgb, reveal, step, steps } = self.wait {
            let progress = (255 * u64::from(step) / u64::from(steps)) as u8;
            (rgb, if reveal { 255 - progress } else { progress })
        } else {
            (self.cover?, 255)
        };
        let [_, r, g, b] = rgb.to_be_bytes();
        Some([r, g, b, alpha])
    }
    pub(crate) fn wait_pc(&self) -> usize {
        self.vm.pc
    }
    pub(crate) fn current_line_read(&self) -> bool {
        self.vm
            .label
            .is_some_and(|label| self.read_labels.contains(&label))
    }
    pub(crate) fn label(&self) -> Option<i32> {
        self.vm.label
    }

    pub(crate) fn diagnostics(&self, script: &Module, library: &Library) -> serde_json::Value {
        let script = self.loaded_module.as_deref().unwrap_or(script);
        let wait = match &self.wait {
            Wait::Dispatch => "dispatch",
            Wait::Frame => "frame",
            Wait::Action(_) => "action",
            Wait::Hotspot { .. } => "hotspot",
            Wait::Message => "message",
            Wait::LoadVoice(_) => "load_voice_events",
            Wait::LoadModule(_) => "load_scenario",
            Wait::Cover { .. } => "screen_fade",
            Wait::Delay(_) => "timer",
            Wait::Surface => "rule_wipe",
            Wait::PlayEffect { .. } | Wait::StopEffect { .. } => "sound_effect",
            Wait::AutoRead => "auto_read_setting",
            Wait::ShowNotices => "show_notices",
            Wait::NotebookHint => "notebook_hint",
        };
        serde_json::json!({
            "module":self.vm.module_name(script,library), "pc":self.vm.pc, "label":self.vm.label,
            "wait":wait, "hover":self.hover, "flags_100_106":(100..=106).map(|i|self.vm.vars.byte(i)).collect::<Vec<_>>(),
            "notebook_acquired":self.notebook_acquired(), "first_six_entries":(0..6).map(|row|self.entry_status(row)).collect::<Vec<_>>(),
            "actions":if let Wait::Action(enabled)=&self.wait {Some(enabled)}else{None},
            "map":if let Wait::Hotspot{member,..}=&self.wait {Some(member)}else{None},
            "background":self.scene.background,"portrait":self.scene.portrait,"music":self.scene.music,
            "standing_change":self.standing_change.as_ref().map(|c| serde_json::json!({
                "pc":c.pc,"step":c.step,"steps":c.steps,"from":c.source.portrait,
                "outgoing_alpha":c.channel(255,0),"incoming_alpha":c.channel(0,255),
                "outgoing_rgb":c.channel(128,255),"incoming_rgb":c.channel(255,128)
            }))
        })
    }
    pub(crate) fn enter(
        script: &Module,
        library: &Library,
        scene: &crate::story::Scene,
    ) -> Result<Self> {
        let mut scene = scene.clone();
        scene.portrait = None;
        let mut room = Self {
            scenario: script.name().to_owned(),
            loaded_module: None,
            previous_reads: Default::default(),
            read_labels: Default::default(),
            vm: Machine::new(script.label(crate::story::MESSAGES)?),
            wait: Wait::Frame,
            hover: None,
            scene,
            text: String::new(),
            speaker: None,
            voice: None,
            lip_curve: None,
            voice_track: None,
            model: None,
            standing_change: None,
            pending_background: None,
            staged_background: None,
            surface: Default::default(),
            cover: None,
            acknowledged: false,
            page: None,
            notices: Vec::new(),
        };
        room.drive(script, library)?;
        Ok(room)
    }

    pub(crate) fn reply(
        &mut self,
        script: &Module,
        library: &Library,
        answer: Option<i32>,
    ) -> Result<()> {
        let count = match (&self.wait, answer) {
            (Wait::Action(enabled), Some(n)) if n >= 1 && n <= 4 && enabled[n as usize - 1] => 2,
            (Wait::Hotspot { count, .. }, Some(n))
                if n == 100 || (1..=i32::from(*count)).contains(&n) =>
            {
                3
            }
            (Wait::Frame, None) => 2,
            (Wait::ShowNotices | Wait::NotebookHint, None) => 2,
            (Wait::Cover { rgb, reveal, steps, step }, None) if steps == step => {
                self.cover = (!reveal).then_some(*rgb);
                if *reveal { 2 } else { 3 }
            }
            (Wait::Delay(_), None) => 2,
            (Wait::Surface, None) if self.surface_tween().is_some_and(|(_, t)| t.done()) => 3,
            (Wait::PlayEffect { .. } | Wait::StopEffect { fade_steps: Some(_), .. }, None) => 3,
            (Wait::StopEffect { fade_steps: None, .. }, None) => 2,
            (Wait::AutoRead, Some(0 | 1)) => 3,
            (Wait::Message, None) => 1,
            _ => bail!("invalid input for MES wait {:?}", self.wait),
        };
        self.acknowledged = matches!(self.wait, Wait::Message);
        if self.acknowledged {
            self.finish_voice_track()?;
        }
        if self.acknowledged
            && let Some(label) = self.vm.label
        {
            self.read_labels.insert(label);
        }
        self.vm.complete(count, answer.map(Value::Int))?;
        self.page = None;
        self.hover = None;
        self.drive(script, library)
    }

    fn drive(&mut self, script: &Module, library: &Library) -> Result<()> {
        use Value::{Bytes, Int};
        let loaded = self.loaded_module.clone();
        let script = loaded.as_deref().unwrap_or(script);
        ensure!(
            self.scenario == script.name(),
            "missing active MES module {}",
            self.scenario
        );
        let mut budget = 65_536;
        self.wait = Wait::Dispatch;
        let mut replaced_standing = None;
        loop {
            match self.vm.run(script, library, &mut budget)? {
                Event::End => bail!(
                    "room script ended at {:#x} before module transfer",
                    self.vm.pc
                ),
                Event::Text { compact, bytes } => {
                    ensure!(self.text.len() < 8192, "room dialogue exceeds limit");
                    self.text.push_str(&crate::story::decode(bytes, compact)?);
                }
                Event::Newline(0) => self.text.push('\n'),
                Event::Newline(n) => bail!("unhandled MES newline {n} at {:#x}", self.vm.pc),
                Event::System(id) => {
                    let args = self.vm.arguments();
                    let mut result = None;
                    match (id, args) {
                        (21, [Bytes(file), Int(0)]) => {
                            let member = resource(file, "script", ".MES")?;
                            self.wait = Wait::LoadModule(member);
                            return Ok(());
                        }
                        (29, [Bytes(member), Int(0), Int(1007)]) => {
                            self.wait = Wait::LoadVoice(resource(member, "data", ".VO")?);
                            return Ok(());
                        }
                        (29, [Int(1), Int(1007)]) => self.voice_track = None,
                        (29, [Int(mode), Int(42)]) if *mode == 1 => {
                            self.wait =
                                Wait::Action(std::array::from_fn(|i| self.vm.vars.byte(i) != 0));
                            return Ok(());
                        }
                        (29, [Int(count), Bytes(name), Int(41)]) => {
                            let count = u8::try_from(*count)?;
                            ensure!((1..255).contains(&count), "invalid hotspot count");
                            let member = std::str::from_utf8(name)?.to_ascii_uppercase();
                            ensure!(
                                matches!(member.as_str(), "BG009_03_A.CAREA" | "BG009_A.CAREA"),
                                "unreviewed room hit map {member}"
                            );
                            self.wait = Wait::Hotspot { member, count };
                            return Ok(());
                        }
                        (25, [Int(default), Bytes(key), Int(0)]) if key == b"/Config/SceneSkip" => {
                            result = Some(Int(*default))
                        }
                        (25, [Int(_), Bytes(key), Int(0)]) if key == b"/Config/AutoRead" => {
                            self.wait = Wait::AutoRead;
                            return Ok(());
                        }
                        (15, [Int(0), Int(_duration), Int(3)]) => self.scene.music = None,
                        (15, [Int(0), Bytes(file), Int(1)]) => {
                            let name = std::str::from_utf8(file)?.to_ascii_uppercase();
                            let track = name
                                .strip_prefix("KIMA_")
                                .and_then(|s| s.strip_suffix(".WAV"))
                                .context("unknown room music")?;
                            self.scene.music = Some(track.parse()?);
                        }
                        (16, [Int(lane @ (0..=2 | 4)), Bytes(file), Int(1)]) => {
                            self.wait = Wait::PlayEffect { lane: *lane as u8, path: resource(file, "effect", ".WAV")? };
                            return Ok(());
                        }
                        (16, [Int(lane @ 0..=2), Int(2)]) => {
                            self.wait = Wait::StopEffect { lane: *lane as u8, fade_steps: None };
                            return Ok(());
                        }
                        (16, [Int(lane @ 0..=2), Int(steps), Int(3)]) if *steps >= 0 => {
                            self.wait = Wait::StopEffect { lane: *lane as u8, fade_steps: Some(*steps as u32) };
                            return Ok(());
                        }
                        (29, [Int(4), Int(10)]) => {
                            self.text.clear();
                            self.speaker = None;
                        }
                        (29, [Int(3), Int(44)]) => self.notices.clear(),
                        (29, [Bytes(text), Int(0), Int(44)]) => {
                            ensure!(self.notices.len() < 32 && text.len() <= 512, "oversized notebook notification list");
                            self.notices.push(crate::story::decode(text, false)?);
                        }
                        (29, [Int(1), Int(44)]) => {
                            self.wait = Wait::ShowNotices;
                            return Ok(());
                        }
                        (29, [Int(15), Int(10)]) => {
                            self.wait = Wait::NotebookHint;
                            return Ok(());
                        }
                        (29, [Int(14)]) => {
                            self.page = None;
                        }
                        (2, [Int(0), Int(2)]) => {
                            self.wait = Wait::Frame;
                            return Ok(());
                        }
                        (2, [Int(_mask), Int(0), Int(3)]) if self.acknowledged => {
                            result = Some(Int(0));
                            self.acknowledged = false;
                        }
                        (20, [Int(4)]) => result = Some(Int(i32::from(self.cover.is_some()))),
                        (20, [Int(duration), Int(rgb), Int(0)])
                            if *duration >= 0 && (0..=0xffffff).contains(rgb) =>
                        {
                            if *duration > 0 {
                                self.wait = Wait::Cover { rgb: *rgb as u32, reveal: false, steps: *duration as u32, step: 0 };
                                return Ok(());
                            }
                            self.cover = Some(*rgb as u32);
                        }
                        (20, [Int(duration), Int(1)]) if *duration >= 0 => {
                            if let Some(rgb) = self.cover && *duration > 0 {
                                self.wait = Wait::Cover { rgb, reveal: true, steps: *duration as u32, step: 0 };
                                return Ok(());
                            }
                            self.cover = None;
                        }
                        (26, [Int(ms), Int(0)]) if *ms >= 0 => {
                            if *ms > 0 {
                                self.wait = Wait::Delay(*ms as u32);
                                return Ok(());
                            }
                        }
                        // LIB's room reset dismisses all three object controllers, even
                        // when none has created an object. Active CGs require their own
                        // fade and release. Group 13 and 1006 creators remain unsupported.
                        (29, [Int(duration), Int(3), Int(48)])
                            if *duration >= 0 && self.scene.cg_load_pc.is_none() => {}
                        (29, [Int(duration), Int(4), Int(13)]) if *duration >= 0 => {}
                        (29, [Int(2), Int(13)] | [Int(11), Int(1006)]) => {}
                        (
                            19,
                            [
                                Int(1),
                                Int(2),
                                Int(0),
                                Int(0),
                                Int(dest @ (0 | 6)),
                                Int(720),
                                Int(1280),
                                Int(0),
                                Int(0),
                                Int(3),
                            ],
                        ) => {
                            // LIB 28 copies the whole source surface. In the reviewed room
                            // path the load preceding the copy supplied its background.
                            let source = self
                                .pending_background
                                .as_ref()
                                .unwrap_or(&self.scene.background);
                            if *dest == 6 {
                                self.staged_background = Some(source.clone());
                            } else {
                                self.scene.background = source.clone();
                            }
                        }
                        (19, [Int(0), Int(6), Int(0), Int(0), Int(0), Int(720), Int(1280), Int(0), Int(0), Int(3)])
                            if matches!(self.surface, surface::SurfaceTask::Released) => {
                            self.scene.background = self.staged_background.clone().context("missing surface 6")?;
                        }
                        (19, _) if self.staged_background.is_some() => {
                            result = self.surface.command(args).with_context(|| format!(
                                "{}:{:#x} label {:?}", self.vm.module_name(script, library), self.vm.pc, self.vm.label
                            ))?;
                            if matches!(self.surface, surface::SurfaceTask::Running(_)) {
                                self.wait = Wait::Surface;
                                return Ok(());
                            }
                            if matches!(self.surface, surface::SurfaceTask::Empty) {
                                self.staged_background = None;
                            }
                        }
                        (29, [Bytes(name), Int(11)]) => {
                            self.speaker = Some(crate::story::decode(name, false)?)
                        }
                        (29, [Bytes(file), Int(0), Int(12)]) => {
                            self.pending_background = Some(resource(file, "layer", ".AKB")?)
                        }
                        // Finish the background preparation. In this path its full
                        // surface has already been copied by 19/3 under the cover.
                        (29, [Int(11), Int(12)]) if self.pending_background.as_ref()
                            .is_none_or(|path| path == &self.scene.background) => {
                            self.pending_background = None;
                        }
                        (29, [Int(2), Int(12)]) => {
                            // A copy to the auxiliary surface leaves the displayed
                            // surface intact until the task is joined and copied back.
                            if self.staged_background.is_none()
                                && let Some(name) = self.pending_background.clone() {
                                self.scene.background = name;
                            }
                        }
                        (29, [Int(_duration), Int(3), Int(12)]) => {
                            if let Some(name) = self.pending_background.take() {
                                self.scene.background = name;
                            }
                        }
                        (
                            29,
                            [
                                Int(_duration),
                                Int(scale),
                                Bytes(second),
                                Bytes(first),
                                Int(plane),
                                Int(0),
                                Int(40),
                            ],
                        ) => {
                            ensure!((0..4).contains(plane), "invalid standing plane");
                            replaced_standing = self.scene.portrait.as_ref().map(|_| self.scene.clone());
                            let model = crate::story::StandingModels::new([
                                resource(first, "data", ".PSB")?,
                                resource(second, "data", ".PSB")?,
                            ]);
                            self.scene.scale = u8::try_from(*scale)?;
                            self.scene.standing_plane = *plane as u8;
                            self.scene.pose = None;
                            self.scene.idle = None;
                            self.scene.pose_pc = None;
                            self.scene.idle_pc = None;
                            model.publish(&mut self.scene);
                            self.model = Some((*plane, model));
                        }
                        (29, [Int(plane), Int(steps), Int(100), Int(40)]) => {
                            ensure!(self.model.as_ref().is_some_and(|(p, _)| p == plane),
                                "standing change at {:#x} targets an unloaded plane {plane}", self.vm.pc);
                            let source = replaced_standing.take().with_context(||
                                format!("missing outgoing standing object at {:#x}", self.vm.pc))?;
                            self.standing_change = Some(StandingChange {
                                source, pc: self.vm.pc, steps: u32::try_from(*steps)?, step: 0,
                            });
                        }
                        (29, [Int(plane), Int(blush), Int(face), Int(1), Int(40)]) => {
                            if let Some((_, m)) = self.model.as_mut().filter(|(p, _)| p == plane) {
                                m.expression(*face, *blush)?;
                                m.publish(&mut self.scene);
                            }
                        }
                        (29, [Int(arm), Int(plane), Int(14), Int(40)]) => {
                            if let Some((_, m)) = self.model.as_mut().filter(|(p, _)| p == plane) {
                                m.arm(*arm)?;
                                m.publish(&mut self.scene);
                            }
                        }
                        (29, [Int(action), Int(plane), Int(kind @ (13 | 15)), Int(40)]) => {
                            if self.model.as_ref().is_some_and(|(p, _)| p == plane) {
                                let value = usize::try_from(*action).ok();
                                if *kind == 13 {
                                    self.scene.idle = value;
                                    self.scene.idle_pc = Some(self.vm.pc);
                                } else {
                                    self.scene.pose = value;
                                    self.scene.pose_pc = Some(self.vm.pc);
                                    self.scene.idle = None;
                                    self.scene.idle_pc = None;
                                }
                            }
                        }
                        (29, [Int(2), Int(40)]) => {
                            if let Some((_, m)) = &self.model {
                                m.publish(&mut self.scene);
                            }
                        }
                        (29, [Int(_duration), Int(plane), Int(3), Int(40)]) => {
                            if self.model.as_ref().is_some_and(|(p, _)| p == plane) {
                                self.model = None;
                                self.scene.portrait = None;
                            }
                        }
                        (29, [Int(_duration), Int(4), Int(40)]) => {
                            self.model = None;
                            self.scene.portrait = None;
                        }
                        (29, [Bytes(file), Int(16), Int(40)]) => {
                            self.lip_curve = Some(resource(file, "data", ".CSV")?)
                        }
                        (18, [Int(0), Bytes(member), Int(5)]) => {
                            self.voice = Some(resource(member, "voice", ".OGG")?)
                        }
                        (22, [Int(2)]) => {
                            self.text.clear();
                            self.speaker = None;
                        }
                        (22, [Int(3)]) => {
                            ensure!(!self.text.is_empty(), "message wait without text");
                            self.page = Some(crate::story::Page {
                                scene: self.scene.clone(),
                                voice: self.voice.take(),
                                lip_curve: self.lip_curve.take(),
                                mouth: Vec::new(),
                                effect: None,
                                stop_effect: false,
                                pc: self.vm.pc,
                                text: std::mem::take(&mut self.text),
                                speaker: self.speaker.take(),
                            });
                            self.wait = Wait::Message;
                            return Ok(());
                        }
                        _ => bail!(
                            "{}:{:#x} label {:?}: unsupported syscall {id}, arguments {args:?}",
                            self.vm.module_name(script, library),
                            self.vm.pc,
                            self.vm.label
                        ),
                    }
                    self.vm.complete(args.len(), result)?;
                }
            }
        }
    }

    pub(crate) fn voice_loaded(
        &mut self,
        script: &Module,
        library: &Library,
        track: VoiceTrack,
    ) -> Result<()> {
        ensure!(
            matches!(&self.wait, Wait::LoadVoice(member) if member == track.member()),
            "unexpected room VO completion"
        );
        self.voice_track = Some(track);
        self.vm.complete(3, None)?;
        self.drive(script, library)
    }

    pub(crate) fn read_module(storage: &dyn ClientStorage, path: &str) -> Result<Module> {
        ensure!(
            path == "silky/script/01_02.MES",
            "unreviewed Kimaten transfer target {path}"
        );
        let bytes = read(storage, path, 2 << 20)?;
        verify_bytes(
            &bytes,
            "f59a46dfb45072fca36d5acd0804080c7e42790817307fcde437e232e5a21175",
            path,
        )?;
        Module::parse("01_02.MES", bytes)
    }

    pub(crate) fn module_loaded(
        &mut self,
        opening: &Module,
        library: &Library,
        module: Module,
    ) -> Result<()> {
        let Wait::LoadModule(path) = &self.wait else {
            bail!("unexpected scenario completion")
        };
        ensure!(
            path.strip_prefix("silky/script/") == Some(module.name()),
            "loaded a different scenario"
        );
        self.vm.transfer(&module)?;
        let reads = self
            .previous_reads
            .remove(module.name())
            .unwrap_or_default();
        self.previous_reads.insert(
            self.scenario.clone(),
            std::mem::replace(&mut self.read_labels, reads),
        );
        self.scenario = module.name().to_owned();
        self.loaded_module = Some(std::sync::Arc::new(module));
        self.acknowledged = false;
        self.drive(opening, library)
    }
}
