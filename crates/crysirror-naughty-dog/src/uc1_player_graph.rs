// SPDX-License-Identifier: MPL-2.0
//! UC1 OldPlayer's on-disc GRAF v4 locomotion graph, not the sequel DC table.
//! The stock neutral idle parser proves both authored leaves, blend
//! inputs and the initial phase mode independently of the sequel runtime.
//! Graph ownership and projected controller transitions stay separate from body motion.
use crate::dc::sid;
use anyhow::{Context, Result, ensure};
use std::collections::HashSet;

pub(crate) const PATH: &str = "PS3_GAME/USRDIR/prog/animation/proto/ps3/proto.bin";

#[path="uc1_pickup_graph.rs"]
mod pickup;
#[path="uc1_climb_short_graph.rs"]
mod climb_short;
#[cfg(feature="runtime")]
pub(crate) use climb_short::{MediumClimbGraph, MediumClimbEntry, MediumClimbPlant};
#[cfg(test)]
pub(crate) use climb_short::{MediumClimbMirror, MediumClimbOpeningClock, MediumKneeAp,
    MediumCloseTrackFit, MediumTransitionWorldClock};
#[cfg(all(test, feature="runtime"))]
pub(crate) use climb_short::{medium_first_body_step,medium_attach_ap};
pub(crate) use climb_short::{ClimbSphere,MediumClimbFit};
pub(crate) use pickup::{LowPickup,RaisedPickup,RaisedPickupPlayback};

#[derive(Clone)]
pub(crate) struct NeutralIdle {
    pub(crate) selector: u32,
    pub(crate) base: String,
    pub(crate) delta: String,
    pub(crate) overlay_weight: f32,
    /// The first evaluation uses the original player graph's stagger
    /// counter, not a random sample or a continuously running offset.
    pub(crate) stagger_overlay: bool,
    // The original ordinary *idle* graph is a steering owner too;
    // its appearance alone cannot authorize the physical receiver.
    turn_probe_authored: bool,
    pub(crate) preserves_move_bind_phase: bool,
}

impl NeutralIdle {
    /// Original idle MoveControl group1 word12 is +128=1 with no
    /// overwriting edge. 284650/54 resolves phase 1 from this exact
    /// current head, not from a historical origin or rendered idle.
    /// This does not admit the caller as the original active Move.
    pub(crate) fn admits_authored_completed_move_phase(&self,
        active:GroundGraphOwner)->bool {
        self.turn_probe_authored && active.selector==self.selector
    }
}

struct PlayerGraph<'a> {
    blob: &'a [u8],
    end: usize,
    relocations: HashSet<usize>,
}

fn word(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(bytes.get(at..at + 4).context("truncated UC1 GRAF word")?.try_into()?))
}

impl<'a> PlayerGraph<'a> {
    fn read(blob: &'a [u8]) -> Result<Self> {
        ensure!(blob.len() <= 4 << 20 && word(blob, 0)? == u32::from_be_bytes(*b"GRAF")
            && word(blob, 4)? == 4 && word(blob, 0x0c)? == 0, "expected UC1 GRAF v4");
        let end = word(blob, 8)? as usize;
        ensure!((0x1c..blob.len()).contains(&end), "bad UC1 GRAF data boundary");
        let fix_count = word(blob, end)? as usize;
        ensure!(fix_count.checked_mul(4).and_then(|n| n.checked_add(end + 4)) == Some(blob.len()),
            "bad UC1 GRAF relocations extent");
        let mut relocations = HashSet::with_capacity(fix_count);
        for at in 0..fix_count {
            let slot = word(blob, end + 4 + at * 4)? as usize;
            ensure!(slot % 4 == 0 && slot <= end - 4 && relocations.insert(slot), "bad UC1 GRAF relocation slot");
        }
        let graph = Self { blob, end, relocations };
        ensure!(graph.name(0x10)? == "proto", "expected its original player graph");
        Ok(graph)
    }

    fn word(&self, at: usize) -> Result<u32> { word(&self.blob[..self.end], at) }

    fn ptr(&self, slot: usize) -> Result<usize> {
        ensure!(self.relocations.contains(&slot), "UC1 GRAF field is not relocated: {slot:#x}");
        let p = self.word(slot)? as usize;
        ensure!((0x1c..self.end).contains(&p), "UC1 GRAF pointer outside data");
        Ok(p)
    }

    fn name(&self, slot: usize) -> Result<&'a str> {
        let off = self.ptr(slot)?;
        let s = &self.blob[off..(off + 128).min(self.end)];
        let size = s.iter().position(|b| *b == 0).context("unterminated UC1 GRAF name")?;
        let s = std::str::from_utf8(&s[..size])?;
        ensure!(!s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic()), "invalid UC1 GRAF name");
        Ok(s)
    }

    fn export(&self, name: &str) -> Result<usize> {
        let index = self.ptr(0x18)?;
        let records = self.ptr(0x14)?;
        let count = self.word(index)? as usize;
        ensure!((1..=2048).contains(&count) && index + 4 + count * 8 <= records,
            "bad UC1 GRAF export table");
        let mut found = None;
        for i in 0..count {
            let row = index + 4 + i * 8;
            if self.word(row)? == sid(name) {
                ensure!(found.replace(self.ptr(row + 4)?).is_none(), "duplicate UC1 {name} export");
            }
        }
        found.with_context(|| format!("missing UC1 {name} export"))
    }

    fn state(&self, name: &str, logical: &str) -> Result<usize> {
        let index = self.ptr(0x18)?;
        let records = self.ptr(0x14)?;
        let count = self.word(index)? as usize;
        ensure!((1..=2048).contains(&count) && index + 4 + count * 8 <= records, "bad UC1 GRAF export table");
        let record_count = self.word(records + 4)? as usize;
        ensure!(record_count + 1 == count && records + 8 + record_count * 24 <= self.end, "bad UC1 GRAF state index");
        let mut state = None;
        let hash = sid(name);
        for i in 0..count {
            let slot = index + 4 + i * 8;
            if self.word(slot)? == hash {
                ensure!(state.replace(self.ptr(slot + 4)?).is_none(), "duplicate UC1 {name} export");
            }
        }
        let at = state.with_context(|| format!("UC1 {name} export"))?;
        let mut admitted = 0;
        for i in 0..record_count {
            let row = records + 8 + i * 24;
            if self.word(row)? == hash {
                ensure!(self.word(row + 4)? == sid(logical) && self.ptr(row + 20)? == at,
                    "UC1 {name} logical state mismatch");
                admitted += 1;
            }
        }
        ensure!(admitted == 1 && self.name(at + 0x18)? == name, "UC1 {name} state not admitted");
        Ok(at)
    }
}

/// The four real controllers are registered in the player base graph,
/// not distinct GRAF state exports, and not any of the pose clips.
#[derive(Debug)]
pub(crate) struct AimControllers([AimControl; 4]);

#[derive(Clone, Copy, Debug)]
pub(crate) struct AimControl {
    id: u32,
    pub(crate) name: &'static str,
    /// The initial word at native object +0x194, after original
    /// GRAF constant application. It isn't ammo or a live handle.
    pub(crate) aim_word: u32,
}

impl AimControl {
    pub(crate) fn admits_initial_aim(self) -> bool {
        // 31df18 uses a raw word comparison, not fcmpu.
        self.aim_word != 0
    }
}

impl AimControllers {
    const LABELS: [&'static str; 4] = ["*pistol-ctrl*", "*longgun-ctrl*", "*shotgun-ctrl*", "*grenade-ctrl*"];

    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let file = PlayerGraph::read(bytes)?;
        let at = file.export("*player-base*")?;
        ensure!(file.name(at + 0x18)? == "*player-base*", "UC1 aim controllers belong to player-base");
        let count = file.word(at)? as usize;
        let nodes = file.ptr(at + 8)?;
        let edges = file.ptr(at + 12)?;
        let constants = file.ptr(at + 16)?;
        let bindings = file.ptr(at + 20)?;
        let wire = file.word(at + 4)?;
        let edges_count = (wire >> 16) as usize;
        let constant_count = (wire & 0xffff) as usize;
        ensure!((12..=96).contains(&count) && constant_count <= 512
            && nodes + 24 * count <= edges && edges + edges_count * 12 <= constants
            && constants + constant_count * 8 <= bindings && bindings + constant_count * 4 <= file.end,
            "bad UC1 player-base node spans");
        let mut controls = [None; 4];
        for index in 0..count {
            let row = nodes + 24 * index;
            let id = file.word(row + 12)?;
            if let Some(kind) = Self::LABELS.iter().position(|label| sid(label) == id) {
                ensure!(controls[kind].is_none() && file.word(row)? == 0xf8a8_35e3
                    && file.name(row + 8)? == Self::LABELS[kind],
                    "wrong/duplicate UC1 weapon controller node");
                let mut count = 0;
                // 315880 registers this type's factory 311aa0. The
                // constructor stores 0.5f at interface+0x194 (311cb8),
                // then the GRAF binder at 57d98..57ddc copies authored
                // words to the indicated interface and four-byte index.
                let mut word = 0.5f32.to_bits();
                for i in 0..constant_count {
                    let entry = constants + i * 8;
                    let tag = file.word(entry)?;
                    if (tag >> 16) as usize == index {
                        let slot = (tag & 0xffff) as usize;
                        ensure!(slot < constant_count, "UC1 weapon controller constant outside parameters");
                        let port = file.word(entry + 4)?;
                        if port.to_be_bytes()[1..] == [0, 0, 0x65] {
                            ensure!(port == 0x0100_0065, "wrong UC1 aim control field size");
                            word = file.word(bindings + slot * 4)?;
                        }
                        count += 1;
                    }
                }
                ensure!(count > 0, "UC1 weapon controller has no input bindings");
                controls[kind] = Some(AimControl { id, name: Self::LABELS[kind], aim_word: word });
            }
        }
        let [Some(pistol), Some(long), Some(shotgun), Some(grenade)] = controls else {
            anyhow::bail!("UC1 weapon controller node missing");
        };
        Ok(Self([pistol, long, shotgun, grenade]))
    }

    pub(crate) fn control(&self, id: u32) -> Option<AimControl> {
        self.0.iter().find(|n| n.id == id).copied()
    }
}

impl NeutralIdle {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let file = PlayerGraph::read(bytes)?;
        let (end, word, ptr, name) = (
            file.end, |at| file.word(at), |at| file.ptr(at), |at| file.name(at),
        );
        // GroundMoveController::GoIdle at 28d2b4 submits the logical ID.
        let at = file.state("*idle*", "idle")?;
        let selector=file.word(at+40)?;
        ensure!(selector==sid("*idle*") && file.word(at+44)?==sid("idle"),
            "UC1 GRAF neutral selector/request mismatch");

        // ComputableContext at 57bbc uses a 24-byte node record and
        // 57be0 indexes its initializer in the parameter words via node+16.
        let header = word(at)?;
        let count = (header & 0xffff) as usize;
        let nodes = ptr(at + 8)?;
        let connections = ptr(at + 12)?;
        let constants = ptr(at + 16)?;
        let bindings = ptr(at + 20)?;
        let root_ports = word(at + 28)?;
        let root_context_and_children = word(at + 32)?;
        let children = ptr(at + 52)?;
        let wiring = word(at + 4)?;
        let connection_count = (wiring >> 16) as usize;
        let constant_count = (wiring & 0xffff) as usize;
        ensure!(header >> 16 == 0 && (5..=64).contains(&count)
            && nodes + 24 * count <= connections
            && connections + 12 * connection_count <= constants
            && constants + 8 * constant_count <= children && children + 16 <= bindings
            && bindings + 52 <= end, "bad UC1 GRAF idle node/parameter spans");
        // LocoStateContext 381d24-381e60 builds the native child list
        // (two +52 records, in order) before selecting the +28 root in
        // context +32. Without these edges the named nodes alone prove
        // nothing about which clip feeds the rendered body.
        ensure!(root_ports >> 16 == 4 && root_context_and_children >> 24 == 1
            && root_context_and_children & 0xffff == 2
            && word(children)? == (4 << 16) | 2 && word(children + 4)? == 0x0000_0101
            && word(children + 8)? == (4 << 16) | 3 && word(children + 12)? == 0x0000_0101,
            "unsupported UC1 neutral idle root or child edges");
        // The first two rows are the incoming/outgoing connectors. The
        // three following rows must be idle, additive and motiontree, not
        // transition animator rows that coincidentally name the same clip.
        for (i, tag, label) in [
            (2, "LocoAnimNode", "idle"), (3, "LocoAnimNodeIdleMode", "additive"),
            (4, "LocoBlendNode", "motiontree"),
        ] {
            let node = nodes + i * 24;
            ensure!(word(node)? == sid(tag) && name(node + 8)? == label,
                "unsupported UC1 GRAF neutral idle topology");
        }
        let initializer = |index| -> Result<usize> {
            let i = (word(nodes + index * 24 + 16)? >> 16) as usize;
            let slot = bindings + i * 4;
            ensure!(slot < end, "UC1 GRAF initializer outside data");
            Ok(slot)
        };
        let base_at = initializer(2usize)?;
        let delta_at = initializer(3usize)?;
        let blend_at = initializer(4usize)?;
        ensure!(base_at < delta_at && delta_at < blend_at,
            "UC1 GRAF neutral idle leaves overlap");
        // 3768d8 copies the initializer to +92, not the sampled
        // +96 blend factor. ComputableContext (57d50–57ddc) then copies
        // each constant into the constructor's indexed input pointers:
        // Blend [84,96,108] (377320), IdleMode [84,96,128,156] (1a0fc).
        let constant = |table: u8, node: u16, input: u8, field: u8| -> Result<u32> {
            let mut selected = None;
            for i in 0..constant_count {
                let row = constants + i * 8;
                let id = word(row)?;
                let target = word(row + 4)?.to_be_bytes();
                if id >> 16 == u32::from(node)
                    && target[1..] == [table, input, field]
                {
                    ensure!(target[0] == 1 && selected.is_none(),
                        "unsupported/multiple UC1 idle input constants");
                    let slot = bindings + ((id & 0xffff) as usize) * 4;
                    ensure!(slot <= blend_at, "UC1 idle input constant outside parameters");
                    selected = Some(word(slot)?);
                }
            }
            selected.context("required UC1 idle input constant")
        };
        ensure!(word(blend_at)? == 0, "unsupported UC1 idle initial blend goal");
        let overlay_weight = f32::from_bits(constant(1, 4, 1, 0)?);
        let additive = constant(1, 4, 1, 1)?;
        let stagger = constant(1, 3, 2, 1)?;
        ensure!(overlay_weight == 1. && additive == 1 && stagger == 1,
            "unsupported UC1 idle weight, blend mode or phase method");
        let mut turn_probe_authored=matches!((constant(0,1,1,11),constant(0,1,1,12)),(Ok(1),Ok(1)));
        let mut preserves_move_bind_phase=true;
        for i in 0..constant_count {
            let at=constants+8*i;
            let dest=word(at+4)?.to_be_bytes();
            if word(at)?>>16==1 && dest[1..]==[0,0,8] {preserves_move_bind_phase=false;}
        }
        // 57c9c routing: no external edge may overwrite the static
        // blend factor/mode, or the IdleMode phase-control input port.
        for i in 0..connection_count {
            let row = connections + i * 12;
            let id = word(row)?;
            let path = word(row + 4)?.to_be_bytes();
            let ports = word(row + 8)?.to_be_bytes();
            let destination = id & 0xffff;
            if path[1]==0 && destination==1 && ports[0]==0 && ports[1]<=8
                && usize::from(ports[1])+usize::from(ports[2])>8 {preserves_move_bind_phase=false;}
            if path[1]==0 && destination==1 && ports[0]==1 && ports[2]>0
                && (ports[1]..ports[1].saturating_add(ports[2])).any(|port| matches!(port,11|12))
            {
                turn_probe_authored=false;
            }
            ensure!(path[1] != 1 || ports[2] == 0
                || !((destination == 4 && ports[0] == 1 && ports[1] <= 1)
                    || (destination == 3 && matches!(ports[0], 1 | 2))),
                "UC1 steady idle inputs cannot be overwritten by this route");
        }
        let base = name(base_at)?;
        let delta = name(delta_at)?;
        ensure!(base != delta && delta == name(nodes + 2 * 24 + 8)?, "UC1 GRAF idle leaf mismatch");
        Ok(Self { selector, base: base.into(), delta: delta.into(), overlay_weight,
            stagger_overlay: stagger != 0,turn_probe_authored,preserves_move_bind_phase })
    }
}

/// Original AimingMoveController::SetState(2) submits +4 = 0x513fc087
/// (1eb67c); the authored aim-idle graph selects three clip leaves by the
/// same variant slot over an independent no-arms base. This projection
/// retains slot order. No caller may infer a weight or live mode from it.
#[derive(Debug)]
pub(crate) struct AimIdle {
    pub(crate) base: String,
    lanes: [[String; 3]; 4],
    neutral_weight: f32,
}

#[derive(Debug, PartialEq)]
pub(crate) struct AimIdleLayers<'a> {
    pub(crate) base: &'a str,
    pub(crate) additive: [(&'a str, f32); 3],
}

impl AimIdle {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let graph = PlayerGraph::read(bytes)?;
        let at = graph.export("*aim-idle*")?;
        ensure!(graph.name(at + 0x18)? == "*aim-idle*" && graph.word(at + 0x28)? == 0x513f_c087
            && graph.word(at)? == 11 && graph.word(at + 4)? == 0x0005_003f,
            "wrong UC1 aim-idle state header");
        let nodes = graph.ptr(at + 8)?;
        let edges = graph.ptr(at + 12)?;
        let constants = graph.ptr(at + 16)?;
        let params = graph.ptr(at + 20)?;
        let children = graph.ptr(at + 0x34)?;
        ensure!(nodes + 11 * 24 <= edges && edges + 5 * 12 <= constants
            && constants + 63 * 8 <= children && children + 6 * 8 <= params
            && graph.word(at + 0x1c)? == 0x0008_ffff && graph.word(at + 0x20)? == 0x01ff_0006,
            "wrong UC1 aim-idle topology");
        for (slot, (parent, child)) in [(4, 2), (4, 3), (6, 4), (6, 5), (8, 6), (8, 7)].into_iter().enumerate() {
            ensure!(graph.word(children + slot * 8)? == (parent << 16) | child
                && graph.word(children + slot * 8 + 4)? == 0x0000_0101,
                "wrong UC1 aim-idle child route");
        }
        // 57c9c resolves these external source records against the base
        // graph. Its node 16 is the separate *aim-ctrl* class constructed
        // by 1e53f0, not the four WeaponController lookups above.
        let base_graph = graph.export("*player-base*")?;
        ensure!(graph.word(base_graph)? > 16, "UC1 aim input producer slot missing");
        let source = graph.ptr(base_graph + 8)? + 24 * 16;
        ensure!(graph.word(source)? == 0x2292_6720 && graph.name(source + 8)? == "*aim-ctrl*"
            && graph.word(source + 12)? == sid("*aim-ctrl*"), "UC1 aim input producer changed");
        let mut routed = [false; 2];
        for i in 0..5 {
            let row = edges + 12 * i;
            let (endpoints, src, dst) = (graph.word(row)?, graph.word(row + 4)?, graph.word(row + 8)?);
            if endpoints == 0x0010_0006 && src == 0x0001_0000 && dst == 0x0100_0100 {
                routed[0] = true;
            } else if endpoints == 0x0010_0008 && src == 0x0001_0009 && dst == 0x0100_0100 {
                routed[1] = true;
            } else {
                ensure!(!(matches!(endpoints & 0xffff, 4 | 6 | 8) && dst.to_be_bytes()[2] == 1),
                    "unverified UC1 aim-idle blend input edge");
            }
        }
        ensure!(routed == [true; 2], "UC1 aim-idle dynamic blend inputs missing");
        let mut weights = [None; 3];
        let mut modes = [false; 3];
        for i in 0..63 {
            let row = constants + i * 8;
            let cell = graph.word(row)?;
            let Some(index) = [4, 6, 8].into_iter().position(|n| n == cell >> 16) else { continue; };
            let target = graph.word(row + 4)?;
            if matches!(target, 0x0101_0100 | 0x0101_0101) {
                let i = (cell & 0xffff) as usize;
                ensure!(i < 63, "UC1 aim-idle factor or mode outside parameters");
                let v = graph.word(params + i * 4)?;
                if target == 0x0101_0100 {
                    ensure!(weights[index].replace(v).is_none(), "duplicate UC1 aim-idle blend weight");
                } else {
                    ensure!(v == 1 && !modes[index], "wrong/duplicate UC1 aim-idle additive mode");
                    modes[index] = true;
                }
            }
        }
        ensure!(modes == [true; 3] && weights == [Some(1.0f32.to_bits()), None, None],
            "UC1 aim-idle additive factor wiring differs");
        let init = |index: usize, class: u32, label: &str| -> Result<usize> {
            let row = nodes + index * 24;
            ensure!(graph.word(row)? == class && graph.name(row + 8)? == label
                && graph.word(row + 12)? == sid(label), "wrong UC1 aim-idle leaf");
            let n = (graph.word(row + 16)? >> 16) as usize;
            ensure!(n <= 0x51, "UC1 aim-idle clip initializer outside parameters");
            Ok(params + 4 * n)
        };
        let base = graph.name(init(2, sid("LocoAnimNode"), "base")?)?.to_owned();
        let variant = [init(3, sid("LocoAnimNodeWeapon"), "additive")?, init(5, sid("LocoAnimNodeWeapon"), "up-anim")?,
            init(7, sid("LocoAnimNodeWeapon"), "down-anim")?];
        ensure!(base == "idle-base-noarms", "unexpected UC1 aim-idle base");
        let mut lanes = std::array::from_fn(|_| std::array::from_fn(|_| String::new()));
        for (index, slot) in lanes.iter_mut().enumerate() {
            for (out, init) in slot.iter_mut().zip(variant) {
                *out = graph.name(init + 4 * (index + 1))?.to_owned();
            }
        }
        Ok(Self { base, lanes, neutral_weight: f32::from_bits(weights[0].unwrap()) })
    }

    /// Consume real controller output slots, in graph order. The caller
    /// owns native Aiming's state and phase. Neither slot comes from
    /// the raw right-stick angle or the camera's zoom interpolation.
    pub(crate) fn layers(&self, slot: usize, aim_ctrl_outputs: [f32; 2]) -> Option<AimIdleLayers<'_>> {
        if !aim_ctrl_outputs.into_iter().all(f32::is_finite) { return None; }
        let [neutral, up, down] = self.lane(slot)?;
        Some(AimIdleLayers { base: &self.base,
            additive: [(neutral, self.neutral_weight), (up, aim_ctrl_outputs[0]), (down, aim_ctrl_outputs[1])] })
    }

    pub(crate) fn lane(&self, slot: usize) -> Option<[&str; 3]> {
        self.lanes.get(slot).map(|triple| [&*triple[0], &*triple[1], &*triple[2]])
    }
}

/// State requests submitted to lane 0 of the original MoveSequencer by
/// AimingMoveController (1eb2e8). This is not the weapon action lane or
/// a predicate for entering Aiming from ordinary movement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AimMove {
    Forward,
    Backward,
    Idle,
}

impl AimMove {
    fn name(self) -> &'static str {
        match self {
            Self::Forward => "*aim-run-forward*",
            Self::Backward => "*aim-run-backward*",
            Self::Idle => "*aim-idle*",
        }
    }

    /// Initial native selection (1ee138..1ee194). The input is the
    /// controller's stored movement vector at +0x18, not a raw stick.
    pub(crate) fn initial(local_motion: [f32; 3]) -> Option<Self> {
        let [x, y, z] = local_motion;
        if !local_motion.into_iter().all(f32::is_finite) {
            return None;
        }
        let squared = z.mul_add(z, x.mul_add(x, y * y));
        Some(if squared <= f32::from_bits(0x3e80_0000) { Self::Idle } else { Self::Forward })
    }

    /// 1ec99c..1ecc28: selected lane 0 (or lane 2 if lane 0 is
    /// absent) chooses by the old state's signed alignment. Starting
    /// from Idle/no lane uses the original ±60-degree entry sectors;
    /// once moving the switch is instead the signed dot's zero crossing.
    /// A sleeping controller never requeues the unchanged selection.
    pub(crate) fn refresh(previous: Option<Self>, movement: f32, alignment: f32, rearm: bool) -> Option<Self> {
        if !movement.is_finite() { return None; }
        let next = if movement == 0. {
            Some(Self::Idle)
        } else if !(-1. ..=1.).contains(&alignment) {
            return None;
        } else {
            match previous {
                Some(Self::Forward | Self::Backward) =>
                    Some(if alignment > 0. { Self::Forward } else { Self::Backward }),
                _ => {
                    let degrees = f32::from_bits(0x4265_2ee1);
                    let before = original_ground_acos(alignment)? * degrees;
                    let after = original_ground_acos(-alignment)? * degrees;
                    if before < 60. { Some(Self::Forward) }
                    else if after < 60. { Some(Self::Backward) }
                    else { previous }
                }
            }
        };
        if next == previous && !rearm { None } else { next }
    }
}

/// Authored aiming directional branches. An apparent left/right reversal
/// here is stock data: the move-left operand holds the right authored
/// sequence and move-right holds the left. Do not swap graph operands to
/// match their names before the original signed blend input is known.
#[derive(Debug)]
pub(crate) struct AimRun {
    lanes: [[String; 5]; 4],
}

impl AimRun {
    fn read(graph: &PlayerGraph<'_>, mode: AimMove) -> Result<Self> {
        let name = mode.name();
        let at = graph.export(name)?;
        ensure!(mode != AimMove::Idle && graph.name(at + 24)? == name && graph.word(at + 40)? == sid(name)
            && graph.word(at)? == 18 && graph.word(at + 4)? == 0x000c_0040
            && graph.word(at + 28)? == 0x000d_ffff && graph.word(at + 32)? == 0x01ff_000a,
            "wrong UC1 aim-run header");
        let nodes = graph.ptr(at + 8)?;
        let edges = graph.ptr(at + 12)?;
        let constants = graph.ptr(at + 16)?;
        let params = graph.ptr(at + 20)?;
        let children = graph.ptr(at + 52)?;
        let labels = graph.ptr(at + 24)?;
        ensure!(nodes + 18 * 24 <= edges && edges + 12 * 12 <= constants
            && constants + 64 * 8 <= children && children + 10 * 8 <= params
            && params + 199 * 4 <= labels, "wrong UC1 aim-run spans");
        for (slot, (parent, child)) in [(5, 3), (5, 4), (8, 6), (8, 7), (9, 5), (9, 8),
            (11, 9), (11, 10), (13, 11), (13, 12)].into_iter().enumerate() {
            let row = children + slot * 8;
            ensure!(graph.word(row)? == parent << 16 | child && graph.word(row + 4)? == 0x101,
                "wrong UC1 aim-run child route");
        }
        let leaf = |i: usize, label: &str, expected: usize| -> Result<_> {
            let row = nodes + i * 24;
            let init = (graph.word(row + 16)? >> 16) as usize;
            ensure!(init == expected && graph.word(row)? == sid("LocoAnimNodeWeapon")
                && graph.name(row + 8)? == label && graph.word(row + 12)? == sid(label),
                "wrong UC1 aim-run leaf {label}");
            Ok(init)
        };
        let center = if mode == AimMove::Forward { "move-front" } else { "move-back" };
        let primary = leaf(3, center, 64)?;
        let secondary = leaf(6, center, 75)?;
        let source = [primary, leaf(4, "move-left", 69)?, leaf(7, "move-right", 80)?,
            leaf(10, "up-anim", 87)?, leaf(12, "down-anim", 93)?];
        let mut lanes = std::array::from_fn(|_| std::array::from_fn(|_| String::new()));
        for (slot, row) in lanes.iter_mut().enumerate() {
            ensure!(graph.name(params + 4 * (primary + slot + 1))?
                == graph.name(params + 4 * (secondary + slot + 1))?, "UC1 aim-run paired center differs");
            for (value, init) in row.iter_mut().zip(source) {
                *value = graph.name(params + 4 * (init + slot + 1))?.to_owned();
            }
        }
        let other = if mode == AimMove::Forward { AimMove::Backward } else { AimMove::Forward };
        for (index, target) in [AimMove::Idle.name(), other.name(), "*idle*", "*run*"].into_iter().enumerate() {
            let row = nodes + (14 + index) * 24;
            let init = (graph.word(row + 16)? >> 16) as usize;
            ensure!(graph.word(row)? == 0x82eb_1db2 && init == 99 + 25 * index
                && graph.word(params + init * 4)? == sid(target), "wrong UC1 aim-run transition target");
        }
        Ok(Self { lanes })
    }

    pub(crate) fn lane(&self, slot: usize) -> Option<[&str; 5]> {
        self.lanes.get(slot).map(|row| row.each_ref().map(String::as_str))
    }
}

#[derive(Debug)]
pub(crate) struct AimLocomotion {
    pub(crate) idle: AimIdle,
    pub(crate) forward: AimRun,
    pub(crate) backward: AimRun,
}

impl AimLocomotion {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let graph = PlayerGraph::read(bytes)?;
        Ok(Self { idle: AimIdle::read(bytes)?, forward: AimRun::read(&graph, AimMove::Forward)?,
            backward: AimRun::read(&graph, AimMove::Backward)? })
    }

    pub(crate) fn initial_graph(&self, local_motion: [f32; 3]) -> Option<&'static str> {
        Some(AimMove::initial(local_motion)?.name())
    }

    pub(crate) fn refresh_graph(&self, previous: Option<AimMove>, movement: f32, alignment: f32,
        rearm: bool) -> Option<&'static str> {
        Some(AimMove::refresh(previous, movement, alignment, rearm)?.name())
    }
}

#[test]
fn uc1_aim_locomotion_initial_native_threshold_keeps_equality_idle() {
    assert_eq!(AimMove::initial([0.25, 0.0, 0.0]), Some(AimMove::Idle));
    assert_eq!(AimMove::initial([f32::from_bits(0x3eff_ffff), 0.0, 0.0]), Some(AimMove::Idle));
    assert_eq!(AimMove::initial([0.5, 0.0, 0.0]), Some(AimMove::Idle));
    assert_eq!(AimMove::initial([f32::from_bits(0x3f00_0001), 0.0, 0.0]), Some(AimMove::Forward));
    assert_eq!(AimMove::initial([0.0, -0.6, 0.0]), Some(AimMove::Forward));
    assert_eq!(AimMove::initial([0.4, 0.0, 0.4]), Some(AimMove::Forward));
    assert_eq!(AimMove::initial([0.0, f32::NAN, 0.0]), None);
}

#[test]
fn uc1_aim_locomotion_refresh_original_forward_backward_idle_sectors() {
    use AimMove::*;
    for (previous, movement, alignment, rearm, request) in [
        (None, 0., 0., false, Some(Idle)),
        (None, 0.5, 0., false, None),
        (Some(Idle), 0.5, 0.49, false, None),
        (Some(Idle), 0.5, 0.51, false, Some(Forward)),
        (Some(Idle), 0.5, -0.49, false, None),
        (Some(Idle), 0.5, -0.51, false, Some(Backward)),
        (Some(Forward), 0.5, 0.01, false, None),
        (Some(Forward), 0.5, 0.01, true, Some(Forward)),
        (Some(Forward), 0.5, -0.0, false, Some(Backward)),
        (Some(Backward), 0.5, 0.01, false, Some(Forward)),
        (Some(Forward), 0., f32::NAN, false, Some(Idle)),
        (Some(Idle), 0.5, f32::INFINITY, false, None),
    ] {
        assert_eq!(AimMove::refresh(previous, movement, alignment, rearm), request,
            "{previous:?} {movement} {alignment} {rearm}");
    }
}

/// These are distinct assets referenced by original player GRAF exports.
/// They are not the controller's state-selection policy. In particular,
/// 31bca4..31be60 consults the current MoveSequencer action and requires
/// its tag at +8 to be 2 before the attach branch. The tag is written
/// by f8948/f88b8 independently of its +4 lifecycle state. A clip name
/// or duration alone cannot replace that action transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum PistolPose {
    GrabFastAdd,
    GrabFastPartial,
    GrabPartialMoving,
    DrawTwoArms,
    GrabTwoArms,
    DrawAddMoving,
    DrawAddTwoArms,
}

#[allow(dead_code)]
impl PistolPose {
    pub(crate) const STOCK: [Self; 7] = [Self::GrabFastAdd, Self::GrabFastPartial,
        Self::GrabPartialMoving, Self::DrawTwoArms, Self::GrabTwoArms, Self::DrawAddMoving, Self::DrawAddTwoArms];

    const fn names(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::GrabFastAdd => ("*idle-pistol-grab-fast-add*", "idle-pistol-grab-fast-add", "idle^p-grab-add"),
            Self::GrabFastPartial => ("*idle-pistol-grab-fast-part*", "idle-pistol-grab-fast-part", "idle^p-grab-arm-r"),
            Self::GrabPartialMoving => ("*idle-pistol-grab-part-m*", "idle-pistol-grab-part-m", "idle^p-grab-arm-r-m"),
            Self::DrawTwoArms => ("*idle-pistol-draw-twoarms*", "idle-pistol-draw-twoarms", "p-grab^idle-gunout-twoarms"),
            Self::GrabTwoArms => ("*idle-pistol-grab-twoarms*", "idle-pistol-grab-twoarms", "idle^p-grab-twoarms"),
            Self::DrawAddTwoArms => ("*idle-pistol-draw-add-twoarms*", "idle-pistol-draw-add-twoarms", "p-grab^idle-gunout-add-m"),
            Self::DrawAddMoving => ("*idle-pistol-draw-add-m*", "idle-pistol-draw-add-m", "p-grab^idle-gunout-add"),
        }
    }

    pub(crate) fn stock_motion(self, blob: &[u8]) -> Result<&str> {
        let g = PlayerGraph::read(blob)?;
        let (export, logical, expected) = self.names();
        let state = g.state(export, logical)?;
        let roots = g.ptr(state + 8)?;
        let params = g.ptr(state + 20)?;
        ensure!(g.word(state)? == 3 && g.word(state + 4)? == 0
            && g.word(state + 28)? == 0x0002_ffff && g.word(state + 32)? == 0x01ff_0000
            && g.name(roots + 8)? == "*incoming*" && g.name(roots + 24 + 8)? == "*outgoing*",
            "unsupported UC1 pistol motion state graph");
        let leaf = roots + 48;
        ensure!(g.word(leaf)? == sid("LocoAnimNode") && g.name(leaf + 8)? == "motiontree"
            && g.word(leaf + 12)? == sid("motiontree"), "UC1 pistol motiontree not found");
        // 57be0 reads the upper u16 as the leaf's parameter-word base.
        let index = (g.word(leaf + 16)? >> 16) as usize;
        let motion = g.name(params + index * 4)?;
        ensure!(motion == expected, "UC1 pistol motion asset variant mismatch");
        Ok(motion)
    }
}

/// The original stationary Aiming lane's body-animation selectors. Slot
/// switching and these motion-tree layers are separate timelines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StationaryPistolDraw<'a> {
    pub(crate) grab_add: &'a str,
    pub(crate) grab_partial: &'a str,
    pub(crate) draw_add: &'a str,
    pub(crate) draw_partial: &'a str,
}

#[allow(dead_code)]
impl<'a> StationaryPistolDraw<'a> {
    pub(crate) fn read(blob: &'a [u8]) -> Result<Self> {
        let file = PlayerGraph::read(blob)?;
        let base = file.export("*player-base*")?;
        ensure!(file.name(base + 24)? == "*player-base*", "UC1 original player base missing");
        let nodes = file.ptr(base + 8)?;
        let base_node = nodes + 8 * 24;
        // 3239f8 and 323650 resolve *pistol-ctrl* before selecting its
        // subrecord. 57d64–57ddc applies context-slot 0 constants to it.
        ensure!(file.word(base)? > 8 && base_node + 24 <= file.ptr(base + 12)?
            && file.word(base_node)? == 0xf8a8_35e3
            && file.name(base_node + 8)? == "*pistol-ctrl*"
            && file.word(base_node + 12)? == sid("*pistol-ctrl*"),
            "UC1 stationary draw is not the original pistol controller");
        let state = file.state("*aim-idle*", "aim-idle")?;
        let constants = file.ptr(state + 16)?;
        let bindings = file.ptr(state + 20)?;
        let constant_count = (file.word(state + 4)? & 0xffff) as usize;
        ensure!(constant_count <= 128 && constants + constant_count * 8 <= bindings
            && bindings + constant_count * 4 <= file.end, "invalid UC1 stationary draw constants");
        // Tag 1: 323bdc–323c48. Tag 2: 32366c–3236e0. Each
        // reads two neighboring ports 8/12 of either their +20/+52
        // or +84/+116 subrecord. Selector==1 uses +24/+28 instead.
        // The stationary retail graph populates all four selections
        // identically; this does NOT hold for several other states.
        let group = |start: u32, add: PistolPose, partial: PistolPose| -> Result<_> {
            let expected = [sid(add.names().0), sid(partial.names().0)];
            let mut seen = 0_u8;
            for i in 0..constant_count {
                let at = constants + i * 8;
                let tag = file.word(at)?;
                let selector = file.word(at + 4)?;
                if tag >> 16 != 8 || (selector >> 16) & 0xff != 0 { continue; }
                let field = selector & 0xffff;
                if !(start..start + 16).contains(&field) || (field-start)%4 > 1 { continue; }
                let idx = (((field-start)/4)*2 + (field-start)%4) as usize;
                let source = (tag & 0xffff) as usize;
                ensure!(selector >> 24 == 1 && source < constant_count
                    && seen & (1 << idx) == 0
                    && file.word(bindings + 4*source)? == expected[idx & 1],
                    "UC1 stationary pistol draw controller selector differs");
                seen |= 1 << idx;
            }
            ensure!(seen == 0xff, "UC1 stationary pistol draw controller ports missing");
            Ok((add.stock_motion(blob)?, partial.stock_motion(blob)?))
        };
        let (grab_add, grab_partial) = group(3, PistolPose::GrabFastAdd, PistolPose::GrabTwoArms)?;
        let (draw_add, draw_partial) = group(0x13, PistolPose::DrawAddTwoArms, PistolPose::DrawTwoArms)?;
        Ok(Self { grab_add, grab_partial, draw_add, draw_partial })
    }
}

/// Writes to the original *pistol-ctrl* tag-3 subrecord. The GRAF
/// computable's property pointer is the C++ object plus 0x10
/// (311d78/311dd4, 57dcc–57ddc). Unwritten is not SID 0. In the
/// installed graph, *aim-idle* leaves its replacements untouched,
/// while *ledge-grab* deliberately writes one zero and one child.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) struct AfterDrawPorts {
    /// Default +8/+12, RunNGun +16/+20, and alternate +24/+28,
    /// relative to the subrecord at object +0x94.
    pub(crate) replace: [[Option<u32>; 2]; 3],
}

#[allow(dead_code)]
impl AfterDrawPorts {
    /// 3812d0..38130c takes the two authored backup words at
    /// WeaponControl+0x94/+0x98 into the current +0x9c/+0xa0
    /// replacement ports when 381028 resets the stationary graph.
    /// These fields are not implicitly zeroed on entering Aiming.
    pub(crate) fn stationary_reset(blob: &[u8]) -> Result<([u32; 2], f32)> {
        let graph = PlayerGraph::read(blob)?;
        let base = graph.export("*player-base*")?;
        let constants = graph.ptr(base + 16)?;
        let values = graph.ptr(base + 20)?;
        let count = (graph.word(base + 4)? & 0xffff) as usize;
        ensure!(count <= 1024 && constants + 8 * count <= values
            && values + 4 * count <= graph.end, "UC1 tag-3 reset constant spans");
        // The stock factory 311c64..311c68 seeds backup words to -1.
        // At 3813cc..3813f4 the native fade backup lives at object+0x1a0.
        let mut found = [None; 3];
        for i in 0..count {
            let row = constants + i * 8;
            let tag = graph.word(row)?;
            let slot = match graph.word(row + 4)? {
                0x0100_0021 => 0, 0x0100_0022 => 1, 0x0100_0064 => 2,
                _ => continue,
            };
            if tag >> 16 != 8 { continue; }
            let index = (tag & 0xffff) as usize;
            ensure!(index < count && found[slot].replace(graph.word(values + 4 * index)?).is_none(),
                "ambiguous UC1 stationary tag-3 reset port");
        }
        let fade = f32::from_bits(found[2].context("UC1 authored reset fade")?);
        ensure!(fade.is_finite() && fade > 0., "invalid native tag-3 reset fade");
        let aim = Self::read(blob, "*aim-idle*")?;
        let mut live = [found[0].unwrap_or(u32::MAX), found[1].unwrap_or(u32::MAX)];
        for (target, authored) in live.iter_mut().zip(aim.replace[0]) {
            if let Some(authored) = authored { *target = authored; }
        }
        ensure!(Self::read(blob, "*player-base*")?.replace[0] == [None;2],
            "base GRAF unexpectedly overrides current normal tag-3 ports");
        let index = graph.ptr(0x18)?;
        let records = graph.ptr(0x14)?;
        let exported = graph.word(index)? as usize;
        ensure!((1..=2048).contains(&exported) && index + 4 + 8*exported <= records,
            "bad UC1 stationary replacement export table");
        if live[1] == u32::MAX {
            for i in 0..exported {
                ensure!(graph.word(index + 4 + 8*i)? != u32::MAX,
                    "stationary missing child is actually authored");
            }
        }
        Ok((live, fade))
    }

    pub(crate) fn read(blob: &[u8], state: &str) -> Result<Self> {
        let graph = PlayerGraph::read(blob)?;
        let base = graph.export("*player-base*")?;
        let nodes = graph.ptr(base + 8)?;
        let row = nodes + 8 * 24;
        ensure!(graph.word(base)? > 8 && row + 24 <= graph.ptr(base + 12)?
            && graph.word(row)? == 0xf8a8_35e3 && graph.name(row + 8)? == "*pistol-ctrl*"
            && graph.word(row + 12)? == sid("*pistol-ctrl*"),
            "UC1 tag-3 constants do not own the pistol controller");
        let state = graph.export(state)?;
        let constants = graph.ptr(state + 16)?;
        let values = graph.ptr(state + 20)?;
        let count = (graph.word(state + 4)? & 0xffff) as usize;
        ensure!(count <= 1024 && constants + 8 * count <= values
            && values + 4 * count <= graph.end, "UC1 tag-3 constant spans");
        let mut replace = [[None; 2]; 3];
        for i in 0..count {
            let at = constants + i * 8;
            let key = graph.word(at)?;
            let port = graph.word(at + 4)?;
            if key >> 16 != 8 || (port >> 16) & 0xff != 0 { continue; }
            let field = port & 0xffff;
            if !(0x23..=0x28).contains(&field) { continue; }
            let src = (key & 0xffff) as usize;
            ensure!(port >> 24 == 1 && src < count,
                "UC1 tag-3 replacement is not one original SID");
            let j = (field - 0x23) as usize;
            ensure!(replace[j / 2][j % 2].replace(graph.word(values + src * 4)?).is_none(),
                "ambiguous UC1 tag-3 replacement port");
        }
        Ok(Self {replace})
    }
}

#[test]
#[ignore = "requires mounted original UC1 retail player GRAF"]
fn native_after_draw_ports_distinguish_no_write_from_zero_and_later_ledge_clip() -> Result<()> {
    let main = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("ND_UC1_MAIN")?);
    let root = main.parent().and_then(|p|p.parent()).context("game content root")?;
    let bytes = std::fs::read(root.join("prog/animation/proto/ps3/proto.bin"))?;
    assert_eq!(AfterDrawPorts::read(&bytes, "*player-base*")?.replace,
        [[None;2],[Some(0),None],[None;2]]);
    assert_eq!(AfterDrawPorts::read(&bytes, "*aim-idle*")?.replace, [[None;2];3]);
    assert_eq!(AfterDrawPorts::stationary_reset(&bytes)?, ([0,u32::MAX], 0.25));
    assert_eq!(AfterDrawPorts::read(&bytes, "*ledge-grab*")?.replace,
        [[Some(0),Some(sid("*ledge-gun-out*"))],[None;2],[None;2]]);
    assert!(AfterDrawPorts::read(&bytes, "*not-a-stock-state*").is_err());
    Ok(())
}

/// BCUS98103 GroundMoveController::GoRun (291100 -> 2911e4)
/// supplies the original exported run state. This is the dependency
/// topology only; external parameter producers must be evaluated before
/// it can replace the live motion tree.
#[derive(Debug, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) struct RunTopology {
    pub(crate) authored_leaves: Vec<String>,
    pub(crate) ordered_children: Vec<(u16, u16)>,
    pub(crate) modifiers: Vec<u16>,
    blend_ports: [(usize, bool); 8],
    block_80:u32,
}
/// Frame prepared only by an admitted *run* source and real controller
/// inputs. Move speed, pose factors, and playback pace are separate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundSteadyPacket {
    pub(crate) speed: f32,
    pub(crate) move_ctrl: [f32;16],
    pub(crate) leaf_weights: [f32;9],
}

/// Independent mounted clocks for the eight non-context steady
/// LocoAnimNodes. The ninth path is an unbound context-animation leaf, not
/// a reusable default pose. This branch must not silently draw when it is active.
#[allow(dead_code)]
pub(crate) struct GroundSteadyPlayback {
    owner: GroundGraphOwner,
    clocks:[GroundLeafPlayback;8],
}

/// Retain the precise authored packet for the local composition.
/// Clock and feedback are one owned publication, not eight individual
/// per-clip samples that may be accepted by a replaced actor.
#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundSteadyFrame<'a> {
    owner:GroundGraphOwner,
    base:GroundGraphOwner,
    pub(crate) packet:GroundSteadyPacket,
    pub(crate) leaves:[GroundSteadyLeaf<'a>;8],
    pub(crate) feedback:GroundSteadyPhasePublication,
    pub(crate) fade:[f32;2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundSteadyLeaf<'a> {
    pub(crate) clip:&'a str,
    pub(crate) weight:f32,
    pub(crate) sample:GroundLeafSample,
}

/// Distinct float writes when the real held-run branch inspects the
/// current anim-graph node. The bind slot is in group 0; the blend
/// anchor (+108) is outside the base constructor's 16-float packet.
#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundSteadyPhasePublication {
    pub(crate) move_ctrl_30:f32,
    pub(crate) move_ctrl_6c:f32,
}

#[allow(dead_code)]
impl GroundSteadyPlayback {
    /// The mounted *run* descriptor writes its first move leaf's
    /// group 3 word 3 into the base move-control +112 release word.
    /// Neither a blended root transform nor run-tense phase replaces it.
    pub(crate) fn release_sample(&self, owner:GroundGraphOwner)->Option<GroundLeafPhase> {
        (owner==self.owner).then(||self.clocks[0].current())
    }

    /// 28F07C..84 admits only native active *run*. 28F88C resolves
    /// this actual context payload, 28F8A4 reads its +112 output, then
    /// 28F964/68 publish it to +108 and +48 of the re-resolved context.
    /// Owner lifetime is checked separately; no old directional
    /// +112, zero-default phase or transform may replace the read.
    pub(crate) fn publish_phase_on_native_run(&self,active:GroundGraphOwner,
        base:GroundGraphOwner,move_ctrl:&mut [f32;16])->Option<GroundSteadyPhasePublication> {
        if base.selector!=sid("*player-base*") || base.generation!=active.generation
            || active.selector!=0x4fbe_bb0e || active.generation==0
        {return None;}
        let phase=self.release_sample(active)?.routed_word();
        move_ctrl[8]=phase;
        Some(GroundSteadyPhasePublication{move_ctrl_30:phase,move_ctrl_6c:phase})
    }

    /// Advance every authored leaf and the two-channel outer fade.
    /// A current owner must independently produce the packet from
    /// its live speed, turn and support writers. This is a local pose
    /// receipt, not a claim that any requested displacement is safe.
    pub(crate) fn advance_bound_frame<'a>(&mut self,topology:&'a RunTopology,
        active:GroundGraphOwner,base:GroundGraphOwner,packet:GroundSteadyPacket,
        motion_fade:&mut GroundTransitionPhase,dt:f32)->Option<GroundSteadyFrame<'a>>
    {
        if active!=self.owner || base.selector!=sid("*player-base*") || base.generation!=active.generation
            || topology.stock_child_weights(1.,packet.move_ctrl)?!=packet.leaf_weights
        {return None;}
        let mut fade=*motion_fade;
        let blend=fade.tick(dt)?;
        // Preserve both native lanes even though the planar pose
        // candidate may use only one. If a later check fails there is
        // no partial progress to hand to a new animation owner.
        let mut next=Self{owner:self.owner,clocks:self.clocks};
        let leaves=next.tick(topology,active,packet,dt)?;
        let mut next_ctrl=packet.move_ctrl;
        let feedback=next.publish_phase_on_native_run(active,base,&mut next_ctrl)?;
        *self=next;
        *motion_fade=fade;
        Some(GroundSteadyFrame{owner:active,base,packet,leaves,feedback,fade:blend})
    }

    /// Keep the outgoing sole absolute FR image's own original
    /// clock through the live .3-second fold. Do not freeze it at
    /// the .9 admission sample or seed the new leaf from the old.
    /// The validated original pose evaluator retains both nodes
    /// (37DCD8→37CE98), and 378928 updates the separate fade.
    /// This transaction only prepares a bounded local frame.
    pub(crate) fn advance_from_flat_fr<'a,'old>(&mut self,topology:&'a RunTopology,
        active:GroundGraphOwner,base:GroundGraphOwner,
        entry:&'old mut IdleRunPlayback,entry_topology:&IdleRunTopology,departing:GroundGraphOwner,
        packet:GroundSteadyPacket,fade:&mut GroundTransitionPhase,dt:f32)
        ->Option<(GroundSteadyFrame<'a>,Option<(&'old str,GroundLeafSample)>)>
    {
        if departing.generation!=active.generation || entry_topology.direction!=IdleRunDirection::FrontRight
            || departing.selector!=entry_topology.direction.internal_selector()
            || entry.steady_departure(entry_topology,departing)?.0!=active
            || entry.clips[0].0!="idle^move-b" || entry.clips[0].1!=1. || entry.clips[1].1!=0.
        {return None;}
        let mut after=*fade;
        let outer=after.tick(dt)?[0];
        let mut retained=entry.clocks;
        let leaf=if outer<1. {Some(retained[0].tick(dt,None)?)} else {None};
        let frame=self.advance_bound_frame(topology,active,base,packet,fade,dt)?;
        entry.clocks=retained;
        Some((frame,leaf.map(|sample|(entry.clips[0].0.as_str(),sample))))
    }

    /// The caller supplies the separately read generation of the actual
    /// admitted run instance, not the retired directional state.
    pub(crate) fn tick<'a>(&mut self, topology:&'a RunTopology, owner:GroundGraphOwner,
        packet:GroundSteadyPacket, dt:f32)->Option<[GroundSteadyLeaf<'a>;8]>
    {
        if owner!=self.owner || packet.leaf_weights[8]!=0.
            || packet.leaf_weights.into_iter().any(|w|!(0. ..=1.).contains(&w))
            || topology.authored_leaves.len()!=8 {return None;}
        let mut clocks=self.clocks;
        let mut leaf=|i:usize|{
            let sample=clocks[i].tick(dt,Some(packet.move_ctrl[4]))?;
            Some(GroundSteadyLeaf{clip:&topology.authored_leaves[i],weight:packet.leaf_weights[i],sample})
        };
        let out=[leaf(0)?,leaf(1)?,leaf(2)?,leaf(3)?,leaf(4)?,leaf(5)?,leaf(6)?,leaf(7)?];
        self.clocks=clocks;
        Some(out)
    }
}

#[allow(dead_code)]
impl RunTopology {
    /// Original cross-graph constant writes base *move-ctrl* group 1
    /// word 12 (+128). A newly bound clip or an old session flag
    /// does not establish that the current graph generation owns it.
    #[allow(dead_code)]
    pub(crate) fn control_block_word(&self,current:GroundGraphOwner,base:GroundGraphOwner)->Option<u32> {
        (current.selector==sid("*run*") && current.generation!=0
            && base.selector==sid("*player-base*") && base.generation==current.generation)
            .then_some(self.block_80)
    }

    /// 19F30 and 372308 initialize each sampled leaf. The on-disc routes
    /// then copy the actual control group0 word8 into each +104 bind
    /// phase, while +136 is read afresh for pace on subsequent ticks.
    pub(crate) fn bind_steady(&self, incoming:GroundGraphOwner, move_ctrl_phase:f32,
        mut clock:impl FnMut(&str)->Option<GroundClipClock>) -> Option<GroundSteadyPlayback>
    {
        if incoming.selector!=0x4fbe_bb0e || incoming.generation==0 || self.authored_leaves.len()!=8
        {return None;}
        let clocks=self.authored_leaves.iter().map(|name|{
            let GroundClipClock{frames,fps,looping}=clock(name)?;
            GroundLeafPlayback::from_clip(frames,fps,looping,-1.,move_ctrl_phase,1.)
        }).collect::<Option<Vec<_>>>()?.try_into().ok()?;
        Some(GroundSteadyPlayback{owner:incoming,clocks})
    }

    /// Ordinary held run does not execute the walk/alternate reset
    /// at 2903EC/F8. The admitted GRAF successor carries the current
    /// base move-control phase (+48), not the old leaf's +112 phase.
    /// Require separately owned *player-base* data from this graph
    /// generation. Choosing an idle-run branch alone does not seed it.
    pub(crate) fn bind_steady_after_directional_run(
        &self, outgoing:&IdleRunPlayback, source:&IdleRunTopology, owner:GroundGraphOwner,
        live_gait:u32, base_owner:GroundGraphOwner, move_ctrl:&[f32;16],
        clock:impl FnMut(&str)->Option<GroundClipClock>,
    )->Option<(GroundGraphOwner,GroundTransitionPhase,GroundSteadyPlayback)> {
        if live_gait!=sid("run") || base_owner.selector!=sid("*player-base*")
            || base_owner.generation!=owner.generation
        {return None;}
        let (incoming,fade)=outgoing.steady_departure(source,owner)?;
        let playback=self.bind_steady(incoming,move_ctrl[8],clock)?;
        Some((incoming,fade,playback))
    }

    /// Bind controller-authored pose ports only after the individual
    /// speed, turn and environment owners have been advanced at the
    /// same native tick. This does not move the registered player.
    #[allow(dead_code)]
    pub(crate) fn prepare_steady_controllers(&self,owner:GroundGraphOwner,
        mut input:GroundSpeedInput,mut move_ctrl:[f32;16],speed:GroundSpeedDampers,
        turn:GroundTurnDamper,slope:GroundSlopePorts,contact:GroundSupportState,
        move_ctrl_60:u32,
    )->Option<GroundSteadyPacket> {
        let [right,left]=turn.lean_words(owner,move_ctrl_60)?;
        let [up,down,up_stair,down_stair]=slope.graph_words()?;
        input.blends=[speed.values[0],speed.values[1],slope.plane.value];
        input.turn_delta=turn.value;
        input.restrict_fast_mix=contact.restrict_fast_mix;
        move_ctrl[2]=right;
        move_ctrl[5]=left;
        move_ctrl[9]=up;
        move_ctrl[10]=down;
        move_ctrl[11]=up_stair;
        move_ctrl[12]=down_stair;
        self.prepare_steady(owner,input,move_ctrl)
    }

    /// The GroundMove writer performs +28/+32 *after* evaluating the
    /// scalar speed. These correspond to group 0 words 3 and 4, which
    /// then feed distinct blend and pace routes. The other live slots
    /// are caller-provided; a stock task without them cannot be faked
    /// with a default-zero context.
    pub(crate) fn prepare_steady(&self, graph: GroundGraphOwner,
        input: GroundSpeedInput, mut move_ctrl: [f32;16]) -> Option<GroundSteadyPacket>
    {
        if graph.selector != 0x4fbe_bb0e || !move_ctrl.into_iter().all(f32::is_finite) { return None; }
        let speed=input.evaluate()?;
        let ports=GroundMoveFactors::write(speed,input.requested_mode,input.live_mode,
            input.walk_scale,[input.blends[0],input.blends[1]])?;
        move_ctrl[3]=ports.payload_1c;
        move_ctrl[4]=ports.payload_20;
        Some(GroundSteadyPacket { speed, move_ctrl, leaf_weights:self.stock_child_weights(1.,move_ctrl)? })
    }

    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let file = PlayerGraph::read(bytes)?;
        let state = file.state("*run*", "run")?;
        let w = |at| file.word(at);
        let header = w(state)?;
        let wiring = w(state + 4)?;
        let nodes = file.ptr(state + 8)?;
        let connections = file.ptr(state + 12)?;
        let constants = file.ptr(state + 16)?;
        let params = file.ptr(state + 20)?;
        let children = file.ptr(state + 52)?;
        ensure!(header == 22 && wiring == 0x0027_0018
            && w(state + 28)? == 0x0012_ffff
            && w(state + 32)? == 0x01ff_0010
            && nodes + 22 * 24 <= connections
            && connections + 39 * 12 <= constants
            && constants + 24 * 8 <= children && children + 16 * 8 <= params,
            "UC1 run state layout not admitted");
        let base=file.export("*player-base*")?;
        let base_node1=file.ptr(base+8)?+24;
        ensure!(w(base_node1)?==0x0a06_cc88 && file.name(base_node1+8)?=="*move-ctrl*"
            && w(base_node1+12)?==sid("*move-ctrl*"),"UC1 Run destination is not the original base receiver");
        let mut block_80=None;
        for i in 0..24 {
            let row=constants+i*8;
            let packed=w(row)?;
            if packed>>16==1 && w(row+4)?==0x0100_010c {
                let index=(packed&0xffff) as usize;
                ensure!(index<24 && block_80.replace(w(params+index*4)?).is_none(),
                    "UC1 Run +128 constant missing, duplicate, or out of range");
            }
        }
        ensure!(block_80==Some(1),"UC1 Run no longer installs original mode 1 at +128");
        let mut authored_leaves = Vec::new();
        // 57be0 reads the high u16 of node+16 as its parameter index.
        for (n, label, clip) in [
            (2, "move", "move"), (3, "tense", "run-tense"),
            (5, "lean-left", "move-lean-l"), (7, "lean-right", "move-lean-r"),
            (9, "up", "run-incline"), (11, "down", "run-spine-down"),
            (13, "down-stairs", "run-stairs-down"), (15, "up-stairs", "run-stairs-up"),
        ] {
            let row = nodes + 24 * n;
            let binding = params + 4 * ((w(row + 16)? >> 16) as usize);
            ensure!(w(row)? == sid("LocoAnimNode") && file.name(row + 8)? == label
                && file.name(binding)? == clip, "UC1 run leaf mismatch");
            authored_leaves.push(clip.to_owned());
        }
        let context = nodes + 24 * 17;
        let named_context = params + 4 * ((w(context + 16)? >> 16) as usize);
        // Empty initializer is intentional. Graph edges can select a
        // later context clip; it is not one of the eight steady assets.
        ensure!(w(context)? == sid("LocoAnimNode") && file.name(context + 8)? == "context-anim"
            && file.blob[file.ptr(named_context)?] == 0, "UC1 run context leaf mismatch");
        let mut ordered_children = Vec::new();
        // 381d24–381e60 append children in physical table order.
        for (i, (parent, child)) in [
            (4, 2), (4, 3), (6, 4), (6, 5), (8, 6), (8, 7), (10, 8), (10, 9),
            (12, 10), (12, 11), (14, 12), (14, 13), (16, 14), (16, 15), (18, 16), (18, 17),
        ].into_iter().enumerate() {
            let at = children + 8 * i;
            ensure!(w(at)? == (parent << 16) | child && w(at + 4)? == 0x0000_0101
                && w(nodes + 24 * parent as usize)? == sid("LocoBlendNode"),
                "UC1 run dependency edge mismatch");
            ordered_children.push((parent as u16, child as u16));
        }
        let mut modifiers = Vec::new();
        for i in 0..39 {
            let at = connections + 12 * i;
            // 58c80 routes source-context to destination node and one
            // or more input words. Collect the live blend-factor writers
            // rather than treating node initializer zeroes as weights.
            let dst = (w(at)? & 0xffff) as u16;
            ensure!(dst < 22, "UC1 run route targets a missing node");
            let path = w(at + 4)?.to_be_bytes();
            let port = w(at + 8)?.to_be_bytes();
            if path[1] == 1 && port[0] == 1 && port[1] == 0 && port[2] != 0
                && w(nodes + 24 * usize::from(dst))? == sid("LocoBlendNode")
                && !modifiers.contains(&dst)
            {
                modifiers.push(dst);
            }
        }
        modifiers.sort_unstable();
        ensure!(modifiers == [4, 6, 8, 10, 12, 14, 16, 18], "UC1 run dynamic factor coverage changed");
        let mut blend_ports = [(0, false); 8];
        for (i, (node, context_word)) in [
            (4, 3), (6, 5), (8, 2), (10, 9), (12, 10), (14, 12), (16, 11), (18, 15),
        ].into_iter().enumerate() {
            let mut count = 0;
            for j in 0..39 {
                let row = connections + 12 * j;
                if w(row)? == 0x0001_0000 | node && w(row + 8)? & 0xffff_ff00 == 0x0100_0100 {
                    ensure!(w(row + 4)? == 0x0001_0000 | context_word,
                        "UC1 run blend source lane {node} changed");
                    count += 1;
                }
            }
            ensure!(count == 1, "UC1 run blend source lane {node} is missing/duplicate");
            // LocoBlendNode stores the destination group 1 at +96. The
            // default zero at +100 (word 1) is overwritten by three stock
            // constants for no-down-stairs and left/right lean.
            let mut keeps_first = false;
            for j in 0..24 {
                let row = constants + 8 * j;
                let packed = w(row)?;
                if packed >> 16 == node && w(row + 4)? == 0x0101_0101 {
                    let index = (packed & 0xffff) as usize;
                    ensure!(!keeps_first && index < 24 && w(params + index * 4)? == 1,
                        "UC1 run blend child weight operator changed");
                    keeps_first = true;
                }
            }
            ensure!(keeps_first == matches!(node, 6 | 8 | 12),
                "UC1 run blend first-child gate changed");
            blend_ports[i] = (context_word as usize, keeps_first);
        }
        // Stock motion leaves take word 8 of this context in port group 1,
        // word 2 (+104): 372818 uses it as the bind-phase seed, not the
        // playback multiplier (group 1 word 4 / +112 at 372754).
        let mut phase_seed_leaves = Vec::new();
        let mut live_pace_leaves = Vec::new();
        let mut release_source = None;
        let mut right_mask=false;
        for j in 0..39 {
            let row = connections + 12 * j;
            let wire = PlayerWire::read([w(row)?, w(row+4)?, w(row+8)?]);
            let (table,dst,group,port)=wire.destination;
            ensure!(!(table==0 && dst==1 && group==1 && port<=12
                && usize::from(port)+usize::from(wire.width_words)>12),
                "UC1 Run +128 has a competing route writer");
            if table==1 && [4,6,8].contains(&dst) && group==1 && port<=2
                && usize::from(port)+usize::from(wire.width_words)>2 {
                ensure!(!right_mask && wire==PlayerWire {
                    source:(0,4,0,0),destination:(1,8,1,2),width_words:1,retire_after_copy:true,
                },"UC1 flat run node has a new pose mask owner");
                right_mask=true;
            }
            if wire.destination==(0,1,1,8) {
                ensure!(release_source.replace(wire).is_none(),
                    "UC1 run release phase has multiple writers");
            }
            if table != 1 || wire.width_words != 1 { continue; }
            if wire.source == (0,1,0,8) && group == 1 && port == 2 {
                phase_seed_leaves.push(dst);
            }
            // Base table node 1 is *move-ctrl*; group 0 begins at +16.
            // 28EF74/28F28C write its +32, and group 2 word2 (+136)
            // at 3718E8 supplies the live pace for an already-bound clip.
            if wire.source == (0,1,0,4) && group == 2 && port == 2 {
                live_pace_leaves.push(dst);
            }
        }
        phase_seed_leaves.sort_unstable();
        live_pace_leaves.sort_unstable();
        let motion_leaves = [2, 3, 5, 7, 9, 11, 13, 15, 17];
        ensure!(phase_seed_leaves == motion_leaves, "UC1 run motion bind-phase routes changed");
        ensure!(live_pace_leaves == motion_leaves, "UC1 run motion live-pace routes changed");
        ensure!(release_source==Some(PlayerWire::IDLE_RUN_RELEASE_CLOCK),
            "UC1 steady run release phase must come from the first move leaf");
        ensure!(right_mask,"UC1 right lean mask wire missing");
        Ok(Self { authored_leaves, ordered_children, modifiers, blend_ports,block_80:block_80.unwrap() })
    }

    /// Native 376ac8/376b58 propagates +88 into both children using the
    /// live +96 weight and the +100 override. These are per-leaf graph
    /// weights, not normalized blend weights against bind pose. The
    /// third physical child type isn't invented if a context is absent.
    pub(crate) fn stock_child_weights(&self, root: f32, context: [f32; 16]) -> Option<[f32; 9]> {
        if !root.is_finite() || context.into_iter().any(|f| !f.is_finite()) { return None; }
        let mut node = [0.; 22];
        node[18] = root;
        for (i, children) in self.ordered_children.chunks_exact(2).enumerate().rev() {
            let parent = usize::from(children[0].0);
            let a = usize::from(children[0].1);
            let b = usize::from(children[1].1);
            let (word, keep_first) = self.blend_ports[i];
            let w = context[word];
            let weight = node[parent];
            node[a] = if keep_first { weight } else { weight * (1. - w) };
            node[b] = weight * w;
        }
        let out = [2, 3, 5, 7, 9, 11, 13, 15, 17].map(|i| node[i]);
        out.into_iter().all(f32::is_finite).then_some(out)
    }

    /// Distinct flat Run pose child controls. Native LocoBlendNode
    /// 37703C..68 copies group 1 +96 to +92 and sets its pose mode
    /// from +100: zero is 1 (binary absolute), nonzero is 2 (kept
    /// base plus a local offset). Only these three children are
    /// admitted; grade/stair/context are not treated as ordinary lean.
    /// The right-lean node 8 alone has a further group1 word2 wire
    /// from the table-0 *mirror* node group0 word0; the ordinary
    /// unmasked left lane does not replace that context receiver.
    #[allow(dead_code)]
    pub(crate) fn flat_pose_controls(&self,packet:GroundSteadyPacket,samples:
        &[GroundSteadyLeaf<'_>;8])->Option<(f32,Option<(usize,f32)>)>
    {
        self.flat_pose_controls_inner(packet,samples,false)
    }

    /// 3764B0 loads the actual same-generation mirror input and
    /// 3766A8 clears the override flag when that word is zero.
    /// On nonzero input 3764DC sets bit 15 which 376670/7C emits
    /// to the pose packet. Do not route that masked branch through
    /// the same unmasked local-joint operation.
    pub(crate) fn flat_pose_controls_with_unmasked_right(&self,frame:&GroundSteadyFrame<'_>,
        mirror_base:GroundGraphOwner,live_word:u32)->Option<(f32,Option<(usize,f32)>)>
    {
        if frame.base!=mirror_base || self.control_block_word(frame.owner,mirror_base)!=Some(1)
            || live_word!=0 {return None;}
        self.flat_pose_controls_inner(frame.packet,&frame.leaves,true)
    }

    /// Export the physical order and mode of the seven owned Run
    /// poses, not their flattened per-leaf weights. The context
    /// child is not part of this mounted ordinary graph subset.
    /// Right pose node 8 still checks the separate native mirror.
    #[allow(dead_code)]
    pub(crate) fn ordinary_pose_controls(&self,frame:&GroundSteadyFrame<'_>,
        mirror_base:GroundGraphOwner,live_word:u32)->Option<[(f32,bool);7]>
    {
        if frame.base!=mirror_base || self.control_block_word(frame.owner,mirror_base)!=Some(1)
            || live_word!=0 {return None;}
        let words=frame.packet.move_ctrl;
        if self.blend_ports!=[(3,false),(5,true),(2,true),(9,false),
            (10,true),(12,false),(11,false),(15,false)]
            || words[15]!=0. || (words[2]>0. && words[5]>0.)
            || (words[9]>0. && words[10]>0.) || (words[11]>0. && words[12]>0.)
            || self.stock_child_weights(1.,words)?!=frame.packet.leaf_weights
            || frame.leaves.iter().zip(&self.authored_leaves).zip(frame.packet.leaf_weights)
                .any(|((sample,name),weight)|sample.clip!=name || sample.weight!=weight)
        {return None;}
        let factors=std::array::from_fn(|i|{
            let (word,delta)=self.blend_ports[i];
            (words[word],delta)
        });
        factors.iter().all(|&(w,_)|(0. ..=1.).contains(&w)).then_some(factors)
    }

    fn flat_pose_controls_inner(&self,packet:GroundSteadyPacket,samples:&[GroundSteadyLeaf<'_>;8],
        allow_right:bool)->Option<(f32,Option<(usize,f32)>)>
    {
        let c=packet.move_ctrl;
        if c[9..13].iter().any(|v|*v!=0.) || c[15]!=0. || (!allow_right && c[2]!=0.)
            || (c[2]>0. && c[5]>0.)
            || self.blend_ports[0]!=(3,false) || self.blend_ports[1]!=(5,true)
            || self.blend_ports[2]!=(2,true) || ![c[2],c[3],c[5]].into_iter()
                .all(|v|(0. ..=1.).contains(&v))
            || self.stock_child_weights(1.,c)?!=packet.leaf_weights
            || samples.iter().zip(&self.authored_leaves).zip(packet.leaf_weights)
                .any(|((sample,name),weight)|sample.clip!=name || sample.weight!=weight)
        {return None;}
        let lean=if c[5]>0. {Some((2,c[5]))} else if c[2]>0. {Some((3,c[2]))} else {None};
        Some((c[3],lean))
    }

    /// BCUS98103 376c88 resolves both child output streams, not their pose
    /// weights. It uses its +92 factor to interpolate root XYZ with a
    /// fused multiply-add. A single child passes through unchanged; two
    /// absent streams remain absent. Rotation is the separate quaternion
    /// path in `stock_root_transform`.
    pub(crate) fn stock_root_translation(&self, leaves: [Option<[f32; 3]>; 9],
        context: [f32; 16]) -> Option<[f32; 3]>
    {
        if context.into_iter().any(|v| !v.is_finite())
            || leaves.into_iter().flatten().flatten().any(|v| !v.is_finite()) { return None; }
        let mut node = [None; 22];
        for (index, stream) in [2, 3, 5, 7, 9, 11, 13, 15, 17].into_iter().zip(leaves) {
            node[index] = stream;
        }
        for (i, children) in self.ordered_children.chunks_exact(2).enumerate() {
            let (parent, a, b) = (usize::from(children[0].0),
                usize::from(children[0].1), usize::from(children[1].1));
            let w = context[self.blend_ports[i].0];
            node[parent] = blend_translation([node[a],node[b]],w);
            if node[parent].is_some_and(|v| v.into_iter().any(|x| !x.is_finite())) { return None; }
        }
        node[18]
    }

    pub(crate) fn stock_root_transform(&self, leaves: [Option<GroundAlignedTransform>; 9],
        context: [f32;16]) -> Option<GroundAlignedTransform>
    {
        if context.into_iter().any(|v| !v.is_finite())
            || leaves.into_iter().flatten().any(|v| !v.finite()) {return None;}
        let mut node = [None;22];
        for (index, stream) in [2,3,5,7,9,11,13,15,17].into_iter().zip(leaves) {
            node[index]=stream;
        }
        for (i, children) in self.ordered_children.chunks_exact(2).enumerate() {
            let (parent,a,b)=(usize::from(children[0].0),
                usize::from(children[0].1),usize::from(children[1].1));
            node[parent]=blend_aligned_transform([node[a],node[b]],context[self.blend_ports[i].0])?;
        }
        node[18]
    }
}

/// Separate stock transform stream, not the sampled skeletal pose or a
/// world-displacement receipt. Quaternion lane order is the authored order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundAlignedTransform {
    pub(crate) translation: [f32;3],
    pub(crate) rotation: [f32;4],
}

impl GroundAlignedTransform {
    fn finite(self) -> bool {
        self.translation.into_iter().chain(self.rotation).all(f32::is_finite)
    }
}

/// LocoAnimControl::Update's *output* selector (3709fc). The visual
/// animation offset at +328 has priority and is already in its output
/// axes. The +324 movement-only fallback transforms its translation
/// through playerOrient with zero origin (370ea4 -> 6ad740) but retains
/// the move stream's own quaternion (370e90–a0). This does not integrate
/// a gameplay body or imply that either stream is a world-space delta.
pub(crate) fn stock_loco_motion_output(player_orientation: [f32;4],
    move_offset: Option<GroundAlignedTransform>, anim_offset: Option<GroundAlignedTransform>)
    -> Option<GroundAlignedTransform>
{
    if let Some(animation)=anim_offset {return animation.finite().then_some(animation);}
    let movement=move_offset?;
    if !movement.finite() || !player_orientation.into_iter().all(f32::is_finite) {
        return None;
    }
    let [x,y,z,w]=player_orientation;
    let axis=glam::Vec3::new(x,y,z);
    let p=glam::Vec3::from_array(movement.translation);
    let perpendicular=axis.cross(p);
    let result=GroundAlignedTransform {
        translation:(p+2.*(axis.cross(perpendicular)+w*perpendicular)).to_array(),
        rotation:movement.rotation,
    };
    result.finite().then_some(result)
}

/// 376E94 dispatches 6FF080 for quaternion lanes at +16. Its negative-dot
/// branch negates the second input, and the splatted 0x3F7FBE77 at 10078620
/// chooses linear weights for dot >= threshold. The VMX routine does not
/// normalize the result. CPU trig implements the same spherical weights,
/// not a bitwise port of the VMX polynomial.
fn blend_aligned_transform(streams: [Option<GroundAlignedTransform>;2], t: f32)
    -> Option<Option<GroundAlignedTransform>>
{
    let [Some(a),Some(mut b)]=streams else {return Some(streams[0].or(streams[1]));};
    let dot=a.rotation.into_iter().zip(b.rotation)
        .fold(0., |acc,(x,y)| x.mul_add(y,acc));
    if !dot.is_finite() {return None;}
    if dot<0. {b.rotation=b.rotation.map(|v| -v);}
    let dot=dot.abs();
    let (w0,w1)=if dot>=f32::from_bits(0x3f7f_be77) {(1.-t,t)} else {
        let arc=dot.acos();
        let divisor=arc.sin();
        (((1.-t)*arc).sin()/divisor,(t*arc).sin()/divisor)
    };
    let result=GroundAlignedTransform {
        translation:blend_translation([Some(a.translation),Some(b.translation)],t)?,
        rotation:std::array::from_fn(|i| a.rotation[i].mul_add(w0,b.rotation[i]*w1)),
    };
    result.finite().then_some(Some(result))
}

/// The outer LocoNode::MoveOffsetBlend at 37FDD0 takes its own fade
/// channel. Unlike LocoBlendNode's inner two-leaf blend, a missing
/// child is an identity transform (380328/3804c0); both missing retire
/// the output pointer (380638). This prevents the full movement offset
/// appearing on frame one just because neutral has no offset stream.
pub(crate) fn stock_faded_move_offset(outgoing: Option<GroundAlignedTransform>,
    incoming: Option<GroundAlignedTransform>, factor: f32) -> Option<GroundAlignedTransform>
{
    if (outgoing.is_none() && incoming.is_none()) || !(0. ..=1.).contains(&factor)
        || outgoing.into_iter().chain(incoming).any(|p|!p.finite())
    {return None;}
    let identity=GroundAlignedTransform {translation:[0.;3],rotation:[0.,0.,0.,1.]};
    blend_aligned_transform([Some(outgoing.unwrap_or(identity)),Some(incoming.unwrap_or(identity))],
        factor).flatten()
}

/// The translation branch shared by original LocoBlendNode instances.
fn blend_translation(streams: [Option<[f32;3]>;2], factor: f32) -> Option<[f32;3]> {
    match streams {
        [Some(a),Some(b)] => Some(std::array::from_fn(|k| (b[k]-a[k]).mul_add(factor,a[k]))),
        [a,b] => a.or(b),
    }
}

/// The direction IDs are selected from the *original controller's* actor-space
/// projections, before the graph chooses which authored (walk/run) pair to use.
/// In particular forward == 0 chooses the back row; side == 0 chooses left.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) enum IdleRunDirection { FrontLeft, FrontRight, BackLeft, BackRight }

#[allow(dead_code)]
impl IdleRunDirection {
    pub(crate) fn from_controller_dots(forward: f32, side: f32, mirrored: bool) -> Option<Self> {
        if !forward.is_finite() || !side.is_finite() { return None; }
        let side = if mirrored { -side } else { side };
        Some(match (forward > 0., side < 0.) {
            (true, false) => Self::FrontLeft,
            (true, true) => Self::FrontRight,
            (false, false) => Self::BackLeft,
            (false, true) => Self::BackRight,
        })
    }

    fn id(self) -> (&'static str, &'static str, u32) {
        match self {
            Self::FrontLeft => ("*idle-run-fl*", "idle-run-fl", 0xfd73_9138),
            Self::FrontRight => ("*idle-run-fr*", "idle-run-fr", 0x8dec_ea42),
            Self::BackLeft => ("*idle-run-bl*", "idle-run-bl", 0xb857_b091),
            Self::BackRight => ("*idle-run-br*", "idle-run-br", 0xc8c8_cbeb),
        }
    }
}

/// Distinguish this graph's exported request SID from the active state's
/// internal selector. OldPlayer's +0x5c animation query reads the latter.
#[allow(dead_code)]
impl IdleRunDirection {
    pub(crate) fn internal_selector(self) -> u32 {
        match self {
            Self::FrontLeft => 0x9bf7_ef7f,
            Self::FrontRight => 0xe438_8898,
            Self::BackLeft => 0x9c95_5d63,
            Self::BackRight => 0xe35a_3a84,
        }
    }
}

/// Identity at ActionController +16 in a queued type-0 request. Use a
/// generation as well as a bound actor, never a GRAF selector or clip SID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct GroundRequestController {
    pub(crate) actor: u32,
    pub(crate) generation: u64,
}

/// Effect of the type-0 request queue, not the animation selector. The
/// caller supplies the newest request in the exact actor queue; native
/// f9548 returns a single tail entry and f8310 checks its owner. It does
/// not scan backward for an earlier matching owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct GroundType0Request {
    controller: Option<GroundRequestController>,
    state: i32,
}

#[allow(dead_code)]
impl GroundType0Request {
    /// f88c8..f8940: a new request carries its explicit nonnegative state,
    /// otherwise f8940 copies the controller's last f8948 result. -2 is
    /// the controller's retired sentinel; this enqueue must not attach it
    /// to a new request even if the previous address is being reused.
    pub(crate) fn enqueue(owner: GroundRequestController, request_state: i32,
        controller_state: i32) -> Self
    {
        if controller_state == -2 {
            return Self { controller:None, state:request_state };
        }
        Self { controller:Some(owner),
            state:if request_state < 0 { controller_state } else { request_state } }
    }

    /// Standard 2903FC first rejects absent or different-controller requests.
    pub(crate) fn latest_state(latest: Option<Self>, live: GroundRequestController) -> i32 {
        latest.filter(|req| req.controller==Some(live)).map_or(-1, |req| req.state)
    }
}

/// Already inside the original ordinary ground transition admission path
/// (2903FC). The +8 state of the most recent type-0 graph event is separate
/// from the logical GRAF request SID. f8298 returns -1 when the weak
/// event is absent or belongs to another controller.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) enum GroundRunKick { KeepPending, DirectionalIdleRun, RetireAndRequestRun }

#[allow(dead_code)]
impl GroundRunKick {
    pub(crate) fn from_graph_request_status(status: i32) -> Self {
        match status {
            1 => Self::KeepPending, // 290414 -> 290440
            0 => Self::DirectionalIdleRun, // 290438 -> 283750
            _ => Self::RetireAndRequestRun, // 2910ac -> f8948, then 2911e4
        }
    }
}

/// Ordinary move-ctrl receiver fields as read by 290360..2903D4.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundEntryFence {
    pub(crate) sample_70: f32,
    pub(crate) start_74: f32,
    pub(crate) end_78: f32,
    pub(crate) interpolate_7c: u32,
    pub(crate) block_80: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) enum GroundOrdinaryIntent { GoIdle, Retain, Run(GroundRunKick) }

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
#[allow(dead_code)]
pub(crate) enum GroundPostFacingIngress { GoIdle, OrdinaryRun, ReversalOwner }

#[allow(dead_code)]
impl GroundEntryFence {
    /// Original 290C38..290D84 fallback under a live mode-1 graph.
    /// Its output comes after the actor facing is updated. The first
    /// boxed port is not an unconditional suppression of GoRun: both
    /// thresholds must be crossed before the special reversal owner.
    /// Here speed is the owned controller +180, not gameplay velocity
    /// reconstructed from two Draw positions.
    pub(crate) fn post_facing_ingress(&self,power:f32,live_mode:u32,
        live_heading_dot:f32,controller_speed:f32)->Option<GroundPostFacingIngress>
    {
        use GroundPostFacingIngress::*;
        if live_mode!=sid("run") || !(0. ..=1.).contains(&power){return None;}
        if power==0. {return Some(GoIdle);}
        if !(-1. ..=1.).contains(&live_heading_dot) || !controller_speed.is_finite()
            || controller_speed<0. {return None;}
        Some(if self.block_80==1 && live_heading_dot < -0.5 && controller_speed>2.5 {
            ReversalOwner
        } else {OrdinaryRun})
    }

    /// Only the ordinary RUN lane, not the separate WALK/WADE selectors
    /// branched at 2903EC and 2903F8. A zero **incoming** squared pad
    /// strength uses GoIdle before any move-ctrl run fence is consulted.
    /// That value isn't the held +264 state, which can have been cleared.
    pub(crate) fn intent(&mut self, strength: f32, live_mode: u32,
        latest: Option<GroundType0Request>, owner: GroundRequestController)
        -> Option<GroundOrdinaryIntent>
    {
        if live_mode != sid("run") || !(0. ..=1.).contains(&strength) { return None; }
        if strength*strength == 0. { return Some(GroundOrdinaryIntent::GoIdle); }
        if self.block_80 == 1 { return Some(GroundOrdinaryIntent::Retain); }
        if self.interpolate_7c != 0 {
            let [sample, mut start, end] = [self.sample_70, self.start_74,self.end_78];
            if ![sample,start,end].into_iter().all(f32::is_finite) { return None; }
            if start == 0. { return Some(GroundOrdinaryIntent::Retain); }
            if end == start {
                start -= f32::from_bits(0x38d1_b717);
                self.start_74=start; // 29039C publishes the correction for subsequent calls.
            }
            let phase=((sample-start)/(end-start)).clamp(0.,1.);
            if !phase.is_finite() { return None; }
            if phase == 1. { return Some(GroundOrdinaryIntent::Retain); }
        }
        Some(GroundOrdinaryIntent::Run(GroundRunKick::from_graph_request_status(
            GroundType0Request::latest_state(latest, owner))))
    }
}

/// Data written by the original RequestCorrectIdleToRun. The graph request
/// and the move-control parameter are separate receipts; callers cannot
/// build both from one camera-relative yaw.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct IdleRunRequest {
    pub(crate) direction: IdleRunDirection,
    pub(crate) state: u32,
    pub(crate) move_ctrl_2c: f32,
}

#[allow(dead_code)]
impl IdleRunRequest {
    /// 2837a4..28391c projects the desired vector (+192) onto the current
    /// actor owner's +0x14 quaternion's forward and lateral axes. The
    /// independent support forward at controller +144 is read only for
    /// the half-turn parameter. 2B7770 reads *mirror* (5BC2D26E) +24 == 1.
    pub(crate) fn from_frame(desired: [f32; 3], actor_rotation: [f32; 4],
        support_forward: [f32; 3], mirror_word: u32) -> Option<Self>
    {
        if desired.iter().chain(actor_rotation.iter()).chain(support_forward.iter())
            .any(|f| !f.is_finite())
        {
            return None;
        }
        let [x, y, z, w] = actor_rotation;
        // Keep PPC fused terms separate from the accumulated VMX dot.
        let zz_yy = z.mul_add(z, y * y);
        let xx_yy = x.mul_add(x, y * y);
        let xz = x * z;
        let wy = w * y;
        // 2837e0/2837fc feed the lateral X diagonal with Y²+Z²;
        // 28380c/283824 use X²+Y² for the forward Z diagonal.
        let forward_dot = |[a,b,c]: [f32;3]| (a * desired[0] + b * desired[1]) + c * desired[2];
        let face_forward = [2. * (xz + wy), 2. * z.mul_add(y, -(w * x)), xx_yy.mul_add(-2., 1.)];
        let face_side = [zz_yy.mul_add(-2., 1.), 2. * x.mul_add(y, w * z), 2. * (xz - wy)];
        let direction = IdleRunDirection::from_controller_dots(
            forward_dot(face_forward), forward_dot(face_side), mirror_word == 1)?;
        let move_ctrl_2c = idle_run_turn_parameter(forward_dot(support_forward))?;
        Some(Self {direction, state:direction.id().2, move_ctrl_2c})
    }
}

/// BCUS98103 RequestCorrectIdleToRun (28397c–2839b4/283bd8–283c10):
/// the source is desired-vector · current movement-support forward
/// (+192 and +144), not the previous left/right quadrant dot. Each
/// half-turn range becomes its own [0,1] parameter and the result is
/// written to the bound *move-ctrl* payload at +44.
#[allow(dead_code)]
pub(crate) fn idle_run_turn_parameter(alignment: f32) -> Option<f32> {
    let angle = original_ground_acos(alignment)?;
    let half = if alignment > 0. { angle } else { angle - f32::from_bits(0x3fc9_0fdb) };
    Some((half * f32::from_bits(0x3f22_f983)).clamp(0., 1.))
}

fn original_ground_acos(input: f32) -> Option<f32> {
    if !(-1. ..=1.).contains(&input) { return None; }
    // 75a358's single-precision acos path (finite unit dot only):
    // complementary sqrt ratio, 75c3b8 angle reducer and its 8 offsets.
    // Retain the same scalar arithmetic and boundary instead of using
    // a slightly different platform acos at the wrap boundary.
    let fp = f32::from_bits;
    let x = input.abs();
    let hi = x > fp(0x3f35_04f3);
    let root = if hi {
        x.mul_add(1. - x, 1. - x).sqrt()
    } else {
        ((1. + x) * (1. - x)).sqrt()
    };
    let (a, flags) = match (hi, input < 0.) {
        (false, false) => (x / root, 2usize),
        (false, true) => (x / root, 4usize),
        (true, false) => (root / x, 0usize),
        (true, true) => (root / x, 6usize),
    };
    Some(original_angle_reduce(a, flags))
}

/// Native inverse-sine entry 75a4a0. Both entries use the same reducer,
/// with different quadrant flags at 75a574 and 75a5a0.
pub(crate) fn original_aim_asin(input: f32) -> Option<f32> {
    if !(-1. ..=1.).contains(&input) { return None; }
    if input == 0. { return Some(input); }
    let x = input.abs();
    let sign = if input < 0. { 8 } else { 0 };
    let (ratio, flags) = if x > f32::from_bits(0x3f35_04f3) {
        let gap = 1. - x;
        (x.mul_add(gap, gap).sqrt() / x, sign ^ 2)
    } else {
        (x / ((1. + x) * (1. - x)).sqrt(), sign)
    };
    Some(original_angle_reduce(ratio, flags))
}

/// 75a5e0 finite atan2 path for a defined planar direction.
#[cfg(any(feature = "runtime", test))]
pub(crate) fn original_atan2(y: f32, x: f32) -> Option<f32> {
    if !y.is_finite() || !x.is_finite() || (x == 0. && y == 0.) { return None; }
    let (size_x, size_y) = (x.abs(), y.abs());
    let mut flags = if y.is_sign_negative() { 8 } else { 0 };
    if x.is_sign_negative() { flags ^= 6; }
    let ratio = if size_x < size_y {
        flags ^= 2;
        size_x / size_y
    } else {
        size_y / size_x
    };
    Some(original_angle_reduce(ratio, flags))
}

fn original_angle_reduce(mut a: f32, mut flags: usize) -> f32 {
    let fp = f32::from_bits;
    if a > fp(0x3e89_30a3) {
        let k = fp(0x3fdd_b3d7);
        a = a.mul_add(k, -1.) / (a + k);
        flags |= 1;
    }
    // 75c430 only approximates the tangent inverse outside its tiny
    // direct range; this threshold is the retail TOC's float, not epsilon.
    if a.abs() > fp(0x3980_0000) {
        let a2 = a * a;
        let n = (a * a2).mul_add(fp(0x3f03_d56a), a);
        let d = a2.mul_add(a2.mul_add(fp(0x3da9_942b), fp(0x3f59_2ab8)), 1.);
        a = n / d;
    }
    let offsets = [0x0, 0x3f06_0a92, 0x3fc9_0fdb, 0x3f86_0a92,
        0x3fc9_0fdb, 0x4006_0a92, 0x4049_0fdb, 0x4027_8d36];
    // 75c410 negates the reduced angle for flag 2; 75c424 applies
    // flag 8 only after the indexed quadrant offset has been added.
    let a = if flags & 2 != 0 { -a } else { a };
    let a = a + fp(offsets[flags & 7]);
    if flags & 8 != 0 { -a } else { a }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct AimProjection {
    pub(crate) yaw_degrees: f32,
    pub(crate) pitch_degrees: f32,
}

#[allow(dead_code)]
impl AimProjection {
    /// Ordinary unscoped AimIdle updates only the two authored pitch
    /// ports. Special correction/spring branches must first furnish their
    /// adjusted projection and are not substituted by raw stick input.
    pub(crate) fn ordinary_idle_pitch_ports(self, limits: [f32; 2]) -> Option<[f32; 2]> {
        if ![self.yaw_degrees,self.pitch_degrees].into_iter().all(f32::is_finite)
            || !limits.into_iter().all(|v|v.is_finite() && v > 0.) {
            return None;
        }
        if self.yaw_degrees > 130. { return Some([0.;2]); }
        Some(if self.pitch_degrees < 0. {
            [0.,(-self.pitch_degrees / limits[1]).min(1.)]
        } else {
            [(self.pitch_degrees / limits[0]).min(1.), 0.]
        })
    }

    /// Scalar input projection of BCUS98103 *aim-ctrl* 1e647c..1e65b8
    /// and 1e7058..1e7068. The three vectors are the original source,
    /// destination, and native forward basis; offsets are controller arguments
    /// f3/f4 (pitch/yaw respectively), not direct raw controller axes.
    /// No camera ownership, obstacle correction, or graph activation here.
    pub(crate) fn between(
        origin: [f32; 3],
        target: [f32; 3],
        forward: [f32; 3],
        pitch_offset: f32,
        yaw_offset: f32,
    ) -> Option<Self> {
        const EPS: f32 = f32::from_bits(0x2000_0000);
        const DEGREES: f32 = f32::from_bits(0x4265_2ee1);
        if !origin.into_iter().chain(target).chain(forward)
            .chain([pitch_offset, yaw_offset]).all(f32::is_finite) {
            return None;
        }
        let [mut x, mut y, mut z] = std::array::from_fn(|i| target[i] - origin[i]);
        let length = (y.mul_add(y, x * x) + z * z).sqrt();
        if !length.is_finite() { return None; }
        if length > EPS {
            let inverse = 1. / length;
            x *= inverse;
            y *= inverse;
            z *= inverse;
        }
        let horizontal = (z * z + x * x).sqrt();
        if horizontal > EPS {
            let inverse = 1. / horizontal;
            x *= inverse;
            z *= inverse;
        }
        let dot = x.mul_add(forward[0], z * forward[2]);
        let unsigned = original_ground_acos(dot)? * DEGREES;
        // The sign at 1e6598..1e65ac is a Y-axis cross product.
        // Keep its fused orders rather than choosing by the sign of X.
        let y_cross_x = 1_f32.mul_add(forward[0], -(0. * forward[1]));
        let x_cross_y = forward[1].mul_add(0., -(1. * forward[2]));
        let side = x_cross_y.mul_add(x, y_cross_x * z);
        // +X has negative yaw when the native forward axis is +Z.
        let yaw_degrees = (if side >= 0. { unsigned } else { -unsigned }) + yaw_offset;
        let pitch_degrees = original_aim_asin(y)?.mul_add(DEGREES, pitch_offset);
        if !yaw_degrees.is_finite() || !pitch_degrees.is_finite() { return None; }
        Some(Self { yaw_degrees, pitch_degrees })
    }
}


/// Native *aim-ctrl* 1e65b8..1e65e0, 1e78a0..1e7900, and
/// 1e7e24..1e7e80. The two
/// arguments per axis are deliberately independent. Pitch denominators
/// come from the live camera query (+0x3c/+0x40) when there is one; the
/// caller owns that selection and any upstream aim-point correction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(dead_code)]
pub(crate) struct AimControllerBlend {
    /// Original ctrl fields +0x2c, +0x30, +0x34, +0x38.
    pub(crate) yaw_negative: f32,
    pub(crate) yaw_positive: f32,
    pub(crate) pitch_positive: f32,
    pub(crate) pitch_negative: f32,
    yaw_velocity: f32,
    pitch_velocity: f32,
}

#[allow(dead_code)]
impl AimControllerBlend {
    pub(crate) fn sample(
        &mut self,
        projection: AimProjection,
        yaw_limits: [f32; 2],
        pitch_limits: [f32; 2],
        dt: f32,
        smooth_mode_edge: bool,
    ) -> bool {
        let AimProjection { yaw_degrees, pitch_degrees } = projection;
        if ![yaw_degrees, pitch_degrees, dt].into_iter().all(f32::is_finite) || dt < 0.
            || !yaw_limits.into_iter().chain(pitch_limits).all(|v| v.is_finite() && v > 0.) {
            return false;
        }
        let split = |v: f32, [positive, negative]: [f32; 2]| {
            if v < 0. { [0., (-v / negative).clamp(0., 1.)] }
            else { [(v / positive).clamp(0., 1.), 0.] }
        };
        let ([yaw_positive, yaw_negative], [pitch_positive, pitch_negative]) =
            if yaw_degrees > 130. {
                // The native 1e65b8 branch is one-sided and strict. It
                // skips the pitch query and asks for the +yaw layer at 1.
                ([1., 0.], [0., 0.])
            } else {
                (split(yaw_degrees, yaw_limits), split(pitch_degrees, pitch_limits))
            };
        let mut next = Self {
            yaw_negative, yaw_positive, pitch_positive, pitch_negative, ..*self
        };
        if smooth_mode_edge {
            // 1e6604..1e6694 chooses one signed displacement per axis
            // (never the sum of two layers). 15 / 25 are the two rates.
            let signed = |positive: f32, negative: f32| if negative > 0. { -negative } else { positive };
            let (yaw, yaw_velocity) = aim_spring(
                signed(self.yaw_positive, self.yaw_negative), next.yaw_velocity,
                signed(yaw_positive, yaw_negative), 15., dt,
            );
            let (pitch, pitch_velocity) = aim_spring(
                signed(self.pitch_positive, self.pitch_negative), next.pitch_velocity,
                signed(pitch_positive, pitch_negative), 25., dt,
            );
            if ![yaw, pitch, yaw_velocity, pitch_velocity].into_iter().all(f32::is_finite) { return false; }
            (next.yaw_positive, next.yaw_negative) = if yaw < 0. { (0., -yaw) } else { (yaw, 0.) };
            (next.pitch_positive, next.pitch_negative) = if pitch < 0. { (0., -pitch) } else { (pitch, 0.) };
            next.yaw_velocity = yaw_velocity;
            next.pitch_velocity = pitch_velocity;
        }
        *self = next;
        true
    }

    /// 1e6704/1e6710 publish the negative/positive pitch components
    /// to *aim-ctrl* interface offsets +52/+16. For GRAF, these are
    /// output ports 9 and 0 respectively, not yaw weights.
    pub(crate) fn graph_pitch(self) -> [f32; 2] {
        [self.pitch_positive, self.pitch_negative]
    }
}

/// Original 1cdce8 integrates exactly ten trapezoidal substeps and
/// cuts velocity only on strict overshoot. This is not the follow
/// camera or ground locomotion's polynomial spring.
fn aim_spring(mut value: f32, mut velocity: f32, target: f32, rate: f32, dt: f32) -> (f32, f32) {
    let step = dt * f32::from_bits(0x3dcc_cccd);
    let half_step = step * 0.5;
    let rate_squared = rate * rate;
    for _ in 0..10 {
        let delta = target - value;
        let new_velocity = step.mul_add((-rate).mul_add(velocity + velocity, delta * rate_squared), velocity);
        let raw = half_step * (velocity + new_velocity);
        velocity = if raw.abs() > delta.abs() { 0. } else { new_velocity };
        let sign: f32 = if raw < 0. { -1. } else if raw == 0. { 0. } else { 1. };
        value = sign.mul_add(raw.abs().min(delta.abs()), value);
    }
    (value, velocity)
}

#[test]
fn uc1_native_aim_blend_keeps_polarity_camera_limits_and_mode_edge_spring_distinct() {
    let mut blend = AimControllerBlend::default();
    let sample = AimProjection { yaw_degrees: -22.5, pitch_degrees: 15. };
    assert!(blend.sample(sample, [60., 45.], [30., 20.], 1. / 30., false));
    assert_eq!([blend.yaw_negative, blend.yaw_positive], [0.5, 0.]);
    assert_eq!(blend.graph_pitch(), [0.5, 0.]);
    assert!(blend.sample(AimProjection { yaw_degrees: 10., pitch_degrees: -30. },
        [20., 60.], [10., 20.], 1. / 30., true));
    // Literal results from evaluating the original PPU scalar loop.
    assert_eq!(blend.yaw_negative.to_bits(), 0x3ed0_0490);
    assert_eq!(blend.yaw_velocity.to_bits(), 0x4096_7e17);
    assert_eq!(blend.pitch_positive.to_bits(), 0x3e36_b878);
    assert_eq!(blend.pitch_velocity.to_bits(), 0xc161_91dd);
    assert_eq!(blend.pitch_negative, 0.);
    let before = blend;
    assert!(!blend.sample(sample, [60., 45.], [0., 20.], 1. / 30., false));
    assert_eq!(blend, before, "a missing authored denominator cannot fake a graph update");
    assert!(blend.sample(AimProjection { yaw_degrees: 10., pitch_degrees: -30. },
        [20., 60.], [10., 20.], 1. / 30., false));
    assert_eq!(blend.graph_pitch(), [0., 1.], "only negative port is saturated");
    for (yaw, expected) in [(130., [0., 0.5]), (131., [0., 0.]), (-131., [0., 0.5])] {
        assert!(blend.sample(AimProjection { yaw_degrees: yaw, pitch_degrees: -10. },
            [180., 180.], [30., 20.], 1. / 30., false));
        assert_eq!(blend.graph_pitch(), expected);
    }
    assert_eq!(aim_spring(0.375, 2.0, 0.375, 15., 0.25), (0.375, 0.));
    assert_eq!(aim_spring(0.25, 0., 1., 15., 0.), (0.25, 0.));
}

#[test]
fn uc1_native_aim_projection_preserves_yaw_sign_and_normalizes_pitch_independently() {
    let make = |t, f, pitch, yaw| AimProjection::between([1., 2., 3.], t, f, pitch, yaw).unwrap();
    for (target, yaw) in [([1., 2., 9.], 0.), ([4., 2., 3.], -90.),
        ([-3., 2., 3.], 90.), ([1., 2., -5.], 180.)] {
        let p = make(target, [0., 0., 1.], 7., -12.);
        assert!((p.yaw_degrees - (yaw - 12.)).abs() < 0.000_1, "{p:?}");
        assert_eq!(p.pitch_degrees, 7.);
    }
    for (height, pitch) in [(3., 45.), (1., -45.)] {
        let p = make([1., height, 4.], [0., 0., 1.], 0., 0.);
        // The PPU's first normalization then inverse horizontal normalization
        // rounds the +Z axis to 0.99999994 (not 1), leaving a small acos angle.
        assert!((p.yaw_degrees - 0.019_782_342).abs() < 0.000_001
            && (p.pitch_degrees - pitch).abs() < 0.000_1, "{p:?}");
    }
    let p = make([5., 2., 3.], [1., 0., 0.], 0., 0.);
    assert_eq!(p, AimProjection { yaw_degrees: 0., pitch_degrees: 0. });
    for (height, pitch) in [(9., 90.), (-9., -90.)] {
        let p = make([1., height, 3.], [0., 0., 1.], 0., 0.);
        assert!((p.yaw_degrees - 90.).abs() < 0.000_1 && (p.pitch_degrees - pitch).abs() < 0.000_1, "{p:?}");
    }
    let repeated = make([1., 2., 3.], [0., 0., 1.], 0., 0.);
    assert!((repeated.yaw_degrees - 90.).abs() < 0.000_1 && repeated.pitch_degrees == 0.);
    assert_eq!(original_aim_asin(-0.).unwrap().to_bits(), (-0_f32).to_bits());
    assert!(AimProjection::between([0.; 3], [0., 0., 1.], [0., 0., 2.], 0., 0.).is_none());
    assert!(AimProjection::between([0.; 3], [0., 0., 1.], [0., 0., 1.], f32::INFINITY, 0.).is_none());
}

/// Projection of BCUS98103 283750–283c30 and the matching four authored
/// GRAF v4 substates. The pair is ordered by the +52 child table.
/// Preserve both walk-mode options on each leaf: the stock motiontree
/// does not immediately enter the continuous run loop from neutral idle.
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct IdleRunTopology {
    direction: IdleRunDirection,
    pub(crate) leaves: [WalkModeClip; 2],
    /// Inputs 7 and 2 of *outgoing*. Their consumption is not simulated here.
    pub(crate) outgoing: [f32; 2],
    pub(crate) run_handoff: GroundHandoff,
}

/// BCUS98103 57C68 decodes the authored 12-byte graph link into two
/// (table, node, group, word) endpoints, copy width, and a retire flag.
/// 58520 stores the final byte and 58CE0 tests its low bit after copying;
/// zero leaves the link registered. It is not the evaluator pass number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlayerWire {
    source: (u8,u16,u8,u8),
    destination: (u8,u16,u8,u8),
    width_words: u8,
    retire_after_copy: bool,
}

impl PlayerWire {
    fn read(row: [u32;3]) -> Self {
        let [table_a,table_b,group_a,word_a]=row[1].to_be_bytes();
        let [group_b,word_b,width_words,flags]=row[2].to_be_bytes();
        Self {source:(table_a,(row[0]>>16) as u16,group_a,word_a),
            destination:(table_b,row[0] as u16,group_b,word_b),width_words,retire_after_copy:flags&1!=0}
    }

    const IDLE_RUN_CLOCK: Self = Self{source:(1,2,3,3), destination:(1,5,0,0),
        width_words:1, retire_after_copy:false};
    const IDLE_RUN_RELEASE_CLOCK: Self = Self{source:(1,2,3,3), destination:(0,1,1,8),
        width_words:1, retire_after_copy:false};
}

/// One native WalkMode track sample, separate from the graph fade above
/// it. In BCUS98103 19F30 publishes group3 from +156; 371760/3717C4
/// copy the evaluated phase +488 to output word3 at +168.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundLeafPhase(f32);

#[allow(dead_code)]
impl GroundLeafPhase {
    pub(crate) fn at(value:f32)->Option<Self> {
        (value.is_finite() && (0. ..=1.).contains(&value)).then_some(Self(value))
    }

    pub(crate) fn routed_word(self)->f32 { self.0 }

    /// 43CF0 truncates an integral 30 Hz duration before using the
    /// original single precision 1/30 constant. The aligned/root key
    /// count is not a substitute for this clip header's sample count.
    pub(crate) fn period(samples:usize,fps:f32)->Option<f32> {
        if !(2..=u16::MAX.into()).contains(&samples) || !fps.is_finite() || fps<=0.{return None;}
        let ticks=(((samples-1) as f32)*(30./fps)).trunc();
        let value=ticks*f32::from_bits(0x3d08_8889);
        (ticks<=i32::MAX as f32 && value.is_finite() && value>0.).then_some(value)
    }

    /// 371888 ordinary time mode. The live pace comes from +484 and graph
    /// delta from the shared graph clock. This does not admit explicit
    /// per-frame, start-phase override, stagger or scripted alignment modes.
    pub(crate) fn advance(self,period:f32,dt:f32,pace:f32,looping:bool)->Option<Self> {
        if !period.is_finite()||period<=0.||!dt.is_finite()||dt<0.||!pace.is_finite(){return None;}
        let phase=self.0+(dt*pace)/period;
        if !phase.is_finite(){return None;}
        let effective=if looping {
            let remainder=phase%1.;
            // 371AB8/371AC0 tests CR7 LT against the retail TOC
            // 79BE8C (0.0). Add one only to a negative remainder.
            if remainder < 0. { remainder + 1. } else { remainder }
        }else{phase.clamp(0.,1.)};
        Self::at(effective)
    }
}

/// Authored state selector and transition initializer words. BCUS98103
/// 19ca8 copies initializer +04/+08 to object +40/+44; 3843a0 compares the
/// wired +16 input to both bounds and publishes a candidate, not a switch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundHandoff {
    pub(crate) target_selector: u32,
    pub(crate) active_range: [f32; 2],
    /// 19DA0 -> destination +132; bit 0 admits a nonmatching target.
    pub(crate) flags: u32,
    pub(crate) fade: GroundTransitionFade,
}

/// BCUS98103 19CA8 copies +54/+58/+5c into the candidate packet; 383404,
/// 382AE0 and 37DDDC pass the three words unchanged to the fade object.
/// 378548 draws two rates from that packet. Negative second span inherits
/// the first rate, zero completes its second channel, positive is separate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundTransitionFade {
    pub(crate) primary_span: f32,
    pub(crate) secondary_span: f32,
    pub(crate) curve: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundTransitionPhase {
    pub(crate) progress: [f32; 2],
    rate: [f32; 2],
    curve: u32,
}

#[allow(dead_code)]
impl GroundTransitionFade {
    pub(crate) fn start(self) -> Option<GroundTransitionPhase> {
        let Self{primary_span, secondary_span, curve}=self;
        if !primary_span.is_finite() || primary_span<=0. || !secondary_span.is_finite() {return None;}
        let rate = (1. / primary_span).min(1.0e10);
        Some(GroundTransitionPhase{
            progress:[0.,f32::from(secondary_span==0.)],
            rate:[rate,if secondary_span>0.{(1. / secondary_span).min(1.0e10)}else{rate}],
            curve,
        })
    }
}

#[allow(dead_code)]
impl GroundTransitionPhase {
    /// 382318 provides the graph tick to 378928; do not substitute a
    /// wall timer or use this fade as the transition's routed input.
    pub(crate) fn tick(&mut self, dt: f32) -> Option<[f32;2]> {
        if !dt.is_finite(){return None;}
        let mut result=[0.;2];
        for (i, p) in self.progress.iter_mut().enumerate() {
            let remaining=1.-*p;
            let increment=(dt*self.rate[i]).max(0.);
            *p+=remaining.clamp(-increment,increment);
            // 378FC0 for curve word 0, 378A24 for nonzero.
            let t=p.clamp(0.,1.);
            result[i]=if self.curve==0 {
                let square=t*t;
                square.mul_add(3.,t*(-2.*square))
            }else{
                let reverse=1.-t;
                let square=reverse*reverse;
                let cube=reverse*square;
                (square*cube).mul_add(1.5,cube.mul_add(-2.5,1.))
            };
        }
        Some(result)
    }
}

#[allow(dead_code)]
impl GroundHandoff {
    fn read(file: &PlayerGraph<'_>, init: usize) -> Result<Self> {
        Ok(Self {
            target_selector:file.word(init)?,
            active_range:[f32::from_bits(file.word(init+4)?),f32::from_bits(file.word(init+8)?)],
            flags:file.word(init+0x60)?,
            fade:GroundTransitionFade {
                primary_span:f32::from_bits(file.word(init+0x54)?),
                secondary_span:f32::from_bits(file.word(init+0x58)?),curve:file.word(init+0x5c)?,
            },
        })
    }

    /// A valid candidate still needs stock graph arbitration (383188),
    /// including a live registration generation. No elapsed-time guess.
    pub(crate) fn candidate(&self, routed_input: f32) -> Option<u32> {
        let [start, end] = self.active_range;
        if !routed_input.is_finite() || !start.is_finite() || !end.is_finite() { return None; }
        let in_range = if start <= end { start <= routed_input && routed_input <= end }
            else { start <= routed_input || routed_input <= end };
        in_range.then_some(self.target_selector)
    }
}

/// A phase offer can outlive phase sampling but cannot outlive this
/// particular active GRAF generation. The runtime owner supplies both
/// fields. A logical name alone is not the 383188 weak handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroundGraphOwner {
    pub(crate) selector: u32,
    pub(crate) generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundHandoffOffer {
    source: GroundGraphOwner,
    target: u32,
    flags: u32,
    fade: GroundTransitionFade,
}

#[allow(dead_code)]
impl GroundHandoffOffer {
    /// 383260..3832CC validates the event's active instance, then compares
    /// its target to *the requested successor*, not the active state.
    /// Constructor +132 bit 0 admits a nonmatching/absent request. The
    /// resulting fade is initialized, not yet ticked.
    pub(crate) fn commit(self, active: GroundGraphOwner, desired: Option<u32>,
        resolves_selector: impl FnOnce(u32)->bool) -> Option<(u32,GroundTransitionPhase)>
    {
        if self.source != active || (desired != Some(self.target) && self.flags & 1 == 0)
            || !resolves_selector(self.target) {return None;}
        Some((self.target,self.fade.start()?))
    }

    /// Dedicated Pool16 AP completion with native primary span zero.
    /// 3785C4 divides by +0; the constructor clamps infinity to
    /// 1e10, while its -1 secondary span inherits that same rate.
    /// This does not change the generic transition contract.
    pub(crate) fn commit_pool16_knee(self,active:GroundGraphOwner,
        desired:Option<u32>,resolves_selector:impl FnOnce(u32)->bool)
        ->Option<(u32,GroundTransitionPhase)> {
        if self.source!=active || active.generation==0
            || !matches!((active.selector,self.target),
                (0xb247_4ef3,0x541c_df49)|(0x98cb_dee6,0x9210_4fb8))
            || (desired!=Some(self.target) && self.flags&1==0)
            || self.fade!= (GroundTransitionFade{primary_span:0.,secondary_span:-1.,curve:0})
            || !resolves_selector(self.target)
        {return None;}
        Some((self.target,GroundTransitionPhase{progress:[0.;2],rate:[1.0e10;2],curve:0}))
    }
}

#[allow(dead_code)]
impl GroundHandoff {
    pub(crate) fn offer(&self, source:GroundGraphOwner, phase:GroundLeafPhase) -> Option<GroundHandoffOffer> {
        Some(GroundHandoffOffer { source, target:self.candidate(phase.routed_word())?,
            flags:self.flags,fade:self.fade })
    }
}

/// Effective ANIM selection by LocoAnimNodeWalkMode vslot 0
/// (372ab0). This runs on every native node evaluation before entering
/// the base animation state; a requested mode does not substitute for
/// the live controller mode.
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct WalkModeClip {
    pub(crate) primary: String,
    pub(crate) alternate: String,
    pub(crate) walk: String,
}

#[allow(dead_code)]
impl WalkModeClip {
    pub(crate) fn selected(&self, live_mode: u32, session_gate: bool, alternate_gate: bool) -> &str {
        if live_mode == sid("walk") || live_mode == sid("wade-waist") {
            &self.walk
        } else if session_gate && alternate_gate && !self.alternate.is_empty() {
            &self.alternate
        } else {
            &self.primary
        }
    }
}

/// Two complete stock leaf clocks, not a single elapsed-time timer shared
/// across both actors. The validated directional graph supplies the names
/// and steady handoff. The caller still owns admission and arbitration.
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct IdleRunPlayback {
    request: IdleRunRequest,
    clips: [(String, f32); 2],
    clocks: [GroundLeafPlayback; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundClipClock {
    pub(crate) frames: usize,
    pub(crate) fps: f32,
    pub(crate) looping: bool,
}

#[allow(dead_code)]
impl IdleRunPlayback {
    pub(crate) fn candidate(&self, graph: &IdleRunTopology) -> Option<u32> {
        graph.candidate_from_first_track(self.move_ctrl_release_word(graph)?)
    }

    /// Bind the original early-directional departure to the ordinary
    /// steady graph, not to a name-only request or to a rising timer.
    /// Its third field is the authored .3s fade, separate from both
    /// the old first-leaf phase and the new graph's group-0 bind seed.
    pub(crate) fn steady_departure(&self, graph:&IdleRunTopology, source:GroundGraphOwner)
        -> Option<(GroundGraphOwner, GroundTransitionPhase)>
    {
        if source.generation==0 || source.selector!=graph.direction.internal_selector()
        {return None;}
        let first=self.move_ctrl_release_word(graph)?;
        let offer=graph.run_handoff.offer(source,first)?;
        let (selector,fade)=offer.commit(source,None,|id|id==0x4fbe_bb0e)?;
        Some((GroundGraphOwner{selector,..source},fade))
    }

    /// All four original directional entries copy their first leaf's
    /// clock to *move-ctrl* table 0/group 1/word 8. 2820D0 registers
    /// group1 at +80, so GoIdle really reads this sample at +112.
    pub(crate) fn move_ctrl_release_word(&self, graph:&IdleRunTopology) -> Option<GroundLeafPhase> {
        (self.request.direction==graph.direction && self.request.state==graph.direction.id().2)
            .then(||self.clocks[0].current())
    }

    /// WalkMode resolves its active name in 372AB0 before sampling.
    /// A change of live mode can replace the clip (including its clock),
    /// rather than continuing to sample the previous runtime owner.
    pub(crate) fn tick(&mut self, graph:&IdleRunTopology, live_mode:u32,
        session_gate:bool, alternate_gate:bool, dt:f32)
        -> Option<[(&str, f32, GroundLeafSample); 2]>
    {
        let current=graph.select_pose(self.request,live_mode,session_gate,alternate_gate)?;
        if current[0].0 != self.clips[0].0 || current[1].0 != self.clips[1].0 { return None; }
        let mut clocks=self.clocks;
        let a=clocks[0].tick(dt,None)?;
        let b=clocks[1].tick(dt,None)?;
        self.clocks=clocks;
        Some([(self.clips[0].0.as_str(),self.clips[0].1,a),
            (self.clips[1].0.as_str(),self.clips[1].1,b)])
    }
}

#[allow(dead_code)]
impl IdleRunTopology {
    /// Fresh entry on the exact authored two-leaf route. Neither leaf
    /// has a phase/rate input wire; 372308 gives them initial phase zero
    /// and a rate of one. A missing resident clip is not fallback idle.
    pub(crate) fn bind_entry(&self, request: IdleRunRequest, live_mode:u32,
        session_gate:bool, alternate_gate:bool, mut clock:impl FnMut(&str)->Option<GroundClipClock>)
        -> Option<IdleRunPlayback>
    {
        let [a,b]=self.select_pose(request,live_mode,session_gate,alternate_gate)?;
        let mut bind = |name| {
            let GroundClipClock{frames,fps,looping}=clock(name)?;
            // Retail directional-entry leaves are all finite clips. A
            // revised bank with a looping resource needs its own proof.
            if looping {return None;}
            GroundLeafPlayback::from_clip(frames,fps,false,-1.,0.,1.)
        };
        Some(IdleRunPlayback { request,
            clips:[(a.0.into(),a.1),(b.0.into(),b.1)],
            clocks:[bind(a.0)?,bind(b.0)?],
        })
    }

    pub(crate) fn candidate_from_first_track(&self, first_track: GroundLeafPhase) -> Option<u32> {
        self.run_handoff.candidate(first_track.routed_word())
    }

    /// The same motiontree receives the +96 authored factor from
    /// move-ctrl +44. 3764F8 / 377050 cache it at +92 before the native
    /// two-stream translation branch 376C88. The two streams are
    /// authored alignment outputs, not speeds or arbitrary pose weights.
    pub(crate) fn stock_root_translation(&self, request: IdleRunRequest,
        streams: [Option<[f32;3]>;2]) -> Option<[f32;3]>
    {
        if self.direction != request.direction || request.state != self.direction.id().2
            || !(0. ..=1.).contains(&request.move_ctrl_2c)
            || streams.into_iter().flatten().flatten().any(|v| !v.is_finite())
        {return None;}
        blend_translation(streams,request.move_ctrl_2c)
            .filter(|v|v.into_iter().all(|x|x.is_finite()))
    }

    pub(crate) fn stock_root_transform(&self, request: IdleRunRequest,
        streams: [Option<GroundAlignedTransform>;2]) -> Option<GroundAlignedTransform>
    {
        if self.direction != request.direction || request.state != self.direction.id().2
            || !(0. ..=1.).contains(&request.move_ctrl_2c)
            || streams.into_iter().flatten().any(|v| !v.finite())
        {return None;}
        blend_aligned_transform(streams,request.move_ctrl_2c).flatten()
    }

    /// The route [0001_0004,0001_0007,0100_0101] carries word 7 of the
    /// common *move-ctrl* group (+0x10 + 7*4 = +0x2c) to the
    /// motiontree's explicit factor. 376ac8 propagates the complementary
    /// weights in authored child order. This is the *inner* two-way blend;
    /// entering/exiting the whole graph is a distinct outer transition.
    pub(crate) fn select_pose(&self, request: IdleRunRequest, live_mode: u32,
        session_gate: bool, alternate_gate: bool) -> Option<[(&str, f32); 2]>
    {
        if self.direction != request.direction || request.state != self.direction.id().2
            || !(0. ..=1.).contains(&request.move_ctrl_2c) { return None; }
        let w = request.move_ctrl_2c;
        let [a,b] = &self.leaves;
        Some([(a.selected(live_mode, session_gate, alternate_gate),1.-w),
            (b.selected(live_mode, session_gate, alternate_gate),w)])
    }

    pub(crate) fn read(bytes: &[u8], direction: IdleRunDirection) -> Result<Self> {
        let file = PlayerGraph::read(bytes)?;
        let (export, logical, native_id) = direction.id();
        let at = file.state(export, logical)?;
        let w = |offset| file.word(offset);
        let nodes = file.ptr(at + 8)?;
        let routes = file.ptr(at + 12)?;
        let constants = file.ptr(at + 16)?;
        let params = file.ptr(at + 20)?;
        let children = file.ptr(at + 52)?;
        ensure!(sid(logical) == native_id && w(at + 44)? == native_id
            && w(at + 40)? == direction.internal_selector()
            && w(at)? == 10 && w(at + 4)? == 0x0004_0003
            && w(at + 28)? == 0x0004_ffff && w(at + 32)? == 0x01ff_0002
            && nodes + 10 * 24 <= routes && routes + 4 * 12 <= constants
            && constants + 3 * 8 <= children && children + 2 * 8 <= params
            && params + 137 * 4 <= file.end, "UC1 idle-run graph layout changed");
        for (node, typ, name) in [
            (0, 0x4dc1_5e58, "*incoming*"), (1, 0xde1c_7aca, "*outgoing*"),
            (2, sid("LocoAnimNodeWalkMode"), "anim1"), (3, sid("LocoAnimNodeWalkMode"), "anim2"),
            (4, sid("LocoBlendNode"), "motiontree"), (5, 0x82eb_1db2, "->run"),
            (6, 0x82eb_1db2, "->idle-turn-fr"), (7, 0x82eb_1db2, "->idle-turn-fl"),
            (8, 0x82eb_1db2, "->idle-turn-br"), (9, 0x82eb_1db2, "->idle-turn-bl"),
        ] {
            let n = nodes + node * 24;
            // Include connector and transition row identities; these aren't
            // additional evaluated roots.
            ensure!(w(n)? == typ && file.name(n + 8)? == name,
                "UC1 idle-run node identity changed: {name}");
        }
        for (i, child) in [2, 3].into_iter().enumerate() {
            let edge = children + 8 * i;
            ensure!(w(edge)? == (4 << 16 | child) && w(edge + 4)? == 0x101,
                "UC1 idle-run child order changed");
        }
        let initializer = |n: usize| -> Result<usize> {
            let index = (w(nodes + 24 * n + 16)? >> 16) as usize;
            ensure!(index < 137, "UC1 idle-run initializer outside its parameter span");
            Ok(params + 4 * index)
        };
        let first = initializer(2)?;
        let second = initializer(3)?;
        ensure!(first == params + 3 * 4 && second == first + 16
            && initializer(4)? == second + 16 && w(second + 16)? == 0
            && w(initializer(5)?)? == sid("*run*"), "UC1 idle-run parameter layout changed");
        let clips = |slot: usize| -> Result<WalkModeClip> {
            // 19948 copies the first word into the base active clip pointer
            // (+92) and the last three into +504/+508/+512. At 372ab0 each
            // tick, the derived class replaces that choice before invoking
            // the base sampler. The stock transition leaves start empty.
            ensure!(file.blob[file.ptr(slot)?] == 0, "UC1 idle-run leaf starts without an active clip");
            let alternate = if w(slot + 8)? == 0 || file.blob[file.ptr(slot + 8)?] == 0 {
                String::new()
            } else {
                file.name(slot + 8)?.to_owned()
            };
            Ok(WalkModeClip { primary: file.name(slot + 4)?.to_owned(),
                alternate, walk: file.name(slot + 12)?.to_owned() })
        };
        let mut actual = Vec::with_capacity(4);
        for i in 0..4 {
            let route = routes + 12 * i;
            actual.push([w(route)?, w(route + 4)?, w(route + 8)?]);
        }
        actual.sort_unstable();
        ensure!(actual == [
            [0x0001_0004, 0x0001_0007, 0x0100_0101],
            [0x0002_0001, 0x0100_0303, 0x0108_0100],
            [0x0002_0005, 0x0101_0303, 0x0000_0100],
            [0x0004_0004, 0x0001_0000, 0x0102_0101],
        ], "UC1 idle-run live parameter routes changed");
        let routes=actual.into_iter().map(PlayerWire::read).collect::<Vec<_>>();
        ensure!(routes.contains(&PlayerWire::IDLE_RUN_CLOCK)
            && routes.contains(&PlayerWire::IDLE_RUN_RELEASE_CLOCK),
            "UC1 candidate and move control must get the first WalkMode leaf's clock");
        for (i, port) in [12, 7, 2].into_iter().enumerate() {
            let route = constants + 8 * i;
            ensure!(w(route)? == (0x0001_0000 | i as u32)
                && w(route + 4)? == (0x0100_0100 | port), "UC1 idle-run constant route changed");
        }
        let run = initializer(5)?;
        ensure!(run + 25*4 == initializer(6)?,
            "UC1 idle-run transition initializer extent changed");
        let run_target = file.state("*run*", "run")?;
        let run_handoff = GroundHandoff::read(&file,run)?;
        ensure!(run_handoff.target_selector == w(run_target+40)?
            && run_handoff.active_range == [0.9, 100_000_000.] && run_handoff.flags==1
            && run_handoff.fade == (GroundTransitionFade{primary_span:0.3,secondary_span:-1.,curve:0})
            && w(run+0x30)? == u32::MAX && w(run+0x4c)? == (-1_f32).to_bits() && w(run+0x60)? == 1,
            "UC1 idle-run primary transition words changed");
        let outgoing = [f32::from_bits(w(params + 4)?), f32::from_bits(w(params + 8)?)];
        ensure!(w(params)? == 1 && outgoing.into_iter().all(|v| v.is_finite() && (0. ..=1.).contains(&v)),
            "UC1 idle-run constant value changed");
        Ok(Self { direction, leaves: [clips(first)?, clips(second)?], outgoing, run_handoff })
    }
}

/// The stock stop and 180° turn do not use the steady run loop.
#[derive(Debug)]
pub(crate) struct GroundExitTopology {
    pub(crate) brake: WalkModeClip,
    pub(crate) pivot: WalkModeClip,
    pub(crate) brake_to_idle: GroundHandoff,
    brake_block_80:u32,
    pub(crate) pivot_to_run: GroundHandoff,
    pub(crate) pivot_to_idle: GroundHandoff,
}

impl GroundExitTopology {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let graph = PlayerGraph::read(bytes)?;
        let read = |export: &str, logical: &str, count:u32, constants_count:u32,
            internal:u32, parameter:u32, next: &str, phase_seed: Option<u32>| -> Result<WalkModeClip>
        {
            let at = graph.state(export,logical)?;
            let w = |o| graph.word(o);
            let nodes = graph.ptr(at+8)?;
            let routes = graph.ptr(at+12)?;
            let constants = graph.ptr(at+16)?;
            let args = graph.ptr(at+20)?;
            ensure!(w(at)? == count && w(at+4)? == (0x0003_0000 | constants_count)
                && w(at+28)? == 0x0002_ffff && w(at+32)? == 0x01ff_0000
                && w(at+40)? == internal && graph.ptr(at+52)? == args
                && nodes + count as usize*24 <= routes && routes+36 <= constants
                && constants+constants_count as usize*8 <= args,
                "UC1 ground exit state layout {export}");
            let node = nodes+2*24;
            ensure!(w(node)? == sid("LocoAnimNodeWalkMode") && graph.name(node+8)? == "motiontree"
                && w(node+16)? == (parameter << 16 | 0xb075),
                "UC1 ground exit animation leaf {export}");
            let leaf = args+parameter as usize*4;
            ensure!(graph.blob[graph.ptr(leaf)?] == 0, "UC1 ground exit starts without an active clip");
            let alternate = if graph.blob[graph.ptr(leaf+8)?] == 0 { String::new() }
                else { graph.name(leaf+8)?.into() };
            let next_node = nodes+3*24;
            ensure!(w(next_node)? == 0x82eb_1db2 && graph.name(next_node+8)? == next,
                "UC1 ground exit next state {export}");
            let mut observed_phase_seed = None;
            for i in 0..3 {
                let r = routes+i*12;
                if w(r)? == 0x0001_0002 && w(r+8)? == 0x0102_0101 {
                    ensure!(w(r+4)? >> 16 == 1 && observed_phase_seed.is_none(),
                        "ambiguous UC1 ground exit bind phase {export}");
                    observed_phase_seed = Some(w(r+4)? & 0xffff);
                }
            }
            ensure!(observed_phase_seed == phase_seed, "changed UC1 ground exit bind-phase route {export}");
            Ok(WalkModeClip { primary:graph.name(leaf+4)?.into(), alternate,
                walk:graph.name(leaf+12)?.into() })
        };
        let brake = read("*run-idle*","run-idle",13,1,0x9951_941e,1,"->idle",Some(13))?;
        let pivot = read("*run-180*","run-180",5,3,0x1785_8072,3,"->run",None)?;
        let linked = |export: &str, logical: &str, transition: u16,
            label: &str, target: u32| -> Result<GroundHandoff>
        {
            let at=graph.state(export,logical)?;
            let nodes=graph.ptr(at+8)?;
            let routes=graph.ptr(at+12)?;
            let args=graph.ptr(at+20)?;
            let row=nodes+usize::from(transition)*24;
            ensure!(graph.word(row)?==0x82eb_1db2 && graph.name(row+8)?==label,
                "UC1 exit candidate identity {label}");
            let init=args+((graph.word(row+16)?>>16) as usize)*4;
            let handoff=GroundHandoff::read(&graph,init)?;
            ensure!(handoff.target_selector==target,"UC1 exit candidate target {label}");
            let expected=PlayerWire { source:(1,2,3,3),destination:(1,transition,0,0),
                width_words:1,retire_after_copy:false };
            let count=(0..3).map(|i| routes+12*i).map(|r|->Result<_>{
                Ok(PlayerWire::read([graph.word(r)?,graph.word(r+4)?,graph.word(r+8)?]))
            }).collect::<Result<Vec<_>>>()?.into_iter().filter(|v|*v==expected).count();
            ensure!(count==1,"UC1 exit candidate has no persistent source phase {label}");
            Ok(handoff)
        };
        let brake_to_idle=linked("*run-idle*","run-idle",3,"->idle",0xc8fe_bd1f)?;
        let pivot_to_run=linked("*run-180*","run-180",3,"->run",0x4fbe_bb0e)?;
        let pivot_to_idle=linked("*run-180*","run-180",4,"->idle",0xc8fe_bd1f)?;
        let brake_state=graph.state("*run-idle*","run-idle")?;
        let constant=graph.ptr(brake_state+16)?;
        let args=graph.ptr(brake_state+20)?;
        // 0x2f334 (BCUS98103) routes the original args[0] constant to
        // base graph group 0, node 1 / group 1, port 12 (MoveControl+128).
        // This is an integer writer, not the clip's sampled +112 phase.
        ensure!(graph.word(constant)?==0x0001_0000
            && graph.word(constant+4)?==0x0100_010c
            && graph.word(args)?==1,"UC1 RunIdle changed native ordinary speed owner");
        let brake_block_80=graph.word(args)?;
        Ok(Self {brake,pivot,brake_to_idle,brake_block_80,pivot_to_run,pivot_to_idle})
    }

    #[allow(dead_code)]
    pub(crate) fn brake_control_block_word(&self,current:GroundGraphOwner,base:GroundGraphOwner)->Option<u32> {
        (current.selector==sid("*run-idle*") && current.generation!=0
            && base.selector==sid("*player-base*") && base.generation==current.generation)
            .then_some(self.brake_block_80)
    }
}

/// Non-steady directional entry takes 2840CC, zeroing both tilt
/// accumulators before 283E38 writes +52..64. That tilt routine does
/// not write the +68 brake phase; the original control resets at
/// 284808 and 28C720 seed +68 separately for this early route.
pub(crate) fn stock_directional_brake_seed(source:u32) -> Option<GroundLeafPhase> {
    use IdleRunDirection::*;
    [FrontLeft,FrontRight,BackLeft,BackRight].into_iter()
        .any(|d|d.internal_selector()==source).then(||GroundLeafPhase(0.))
}

pub(crate) struct GroundDirectionalBrake {
    pub(crate) name: String,
    pub(crate) leaf: GroundLeafPlayback,
    pub(crate) entry_fade: GroundTransitionPhase,
    pub(crate) to_idle: bool,
    pub(crate) idle_handoff: GroundHandoff,
    pub(crate) short: bool,
}

/// The ordinary steady-to-brake event both resets the destination
/// phase and carries the released run's foot-side latch.
#[allow(dead_code)]
pub(crate) struct GroundSteadyBrake {
    pub(crate) owner:GroundGraphOwner,
    pub(crate) mirror:u32,
    pub(crate) playback:GroundDirectionalBrake,
}

impl GroundExitTopology {
    /// BCUS98103 28D470→28E0A8 reads the installed Move track's
    /// current phase at +112, writes +68=0 and inverts the native
    /// current mirror state when phase <.1 or >=.6 (28E194..28E1D0).
    /// The caller keeps the old steady pose while the queued .2s
    /// transition mixes it against this independently seeded brake.
    #[allow(dead_code)]
    pub(crate) fn bind_steady_brake(&self,run:&GroundSteadyPlayback,owner:GroundGraphOwner,
        live_gait:u32,intent:GroundOrdinaryIntent,mirror:u32,
        clock:impl FnOnce(&str)->Option<GroundClipClock>,
    )->Option<GroundSteadyBrake> {
        if live_gait!=sid("run") || intent!=GroundOrdinaryIntent::GoIdle || mirror>1
        {return None;}
        let phase=run.release_sample(owner)?.routed_word();
        let flip=!(0.1 ..0.6).contains(&phase);
        let name=self.brake.selected(live_gait,false,false);
        let GroundClipClock{frames,fps,looping:false}=clock(name)? else{return None;};
        let playback=GroundDirectionalBrake{name:name.into(),
            leaf:GroundLeafPlayback::from_clip(frames,fps,false,-1.,0.,1.)?,
            entry_fade:GroundTransitionFade{primary_span:0.2,secondary_span:-1.,curve:0}.start()?,
            to_idle:false,idle_handoff:self.brake_to_idle,short:false};
        Some(GroundSteadyBrake{owner:GroundGraphOwner{selector:0x9951_941e,..owner},
            mirror:mirror^u32::from(flip),playback})
    }

    pub(crate) fn bind_directional_brake(&self, short:Option<&GroundShortBrakeTopology>,
        entry:&IdleRunTopology, active:&IdleRunPlayback, gait:u32, heading_dot:Option<f32>,
        mut clock:impl FnMut(&str)->Option<GroundClipClock>) -> Option<GroundDirectionalBrake>
    {
        use GroundDirectionalStop::{Regular,RequestTurn,Short};
        if gait!=sid("run") {return None;}
        let source=entry.direction.internal_selector();
        let input=active.move_ctrl_release_word(entry)?.routed_word();
        // Retail 28D5D8..28D5E8 computes the cosine using the
        // actual 30-degree-radian TOC value, then compares it to
        // the retained desired direction dot the actor's forward.
        let heading=heading_dot.map(|dot|(dot,f32::from_bits(0x3f06_0a92).cos()));
        let (packet,seed,clip,idle_handoff,short)=match stock_directional_ground_stop(source,input,heading)? {
            Regular{selector:0x9951_941e,explicit_packet} => (explicit_packet,
                stock_directional_brake_seed(source)?,&self.brake,self.brake_to_idle,false),
            Short{selector:GroundShortBrakeTopology::SELECTOR,explicit_packet} => {
                let short=short?;
                (explicit_packet,short.initial_phase,&short.clip,short.to_idle,true)
            }
            RequestTurn | Regular{..} | Short{..} => return None,
        };
        let [u32::MAX,primary,secondary,curve]=packet else {return None;};
        let name=clip.selected(gait,false,false);
        let GroundClipClock{frames,fps,looping:false}=clock(name)? else {return None;};
        Some(GroundDirectionalBrake{name:name.into(),leaf:GroundLeafPlayback::from_clip(frames,fps,
            false,-1.,seed.routed_word(),1.)?,entry_fade:GroundTransitionFade{
                primary_span:f32::from_bits(primary),secondary_span:f32::from_bits(secondary),curve,
            }.start()?,to_idle:false,idle_handoff,short})
    }
}

/// The short straight stop is not the ordinary run-idle state even when
/// they resolve the same stock clip. Its start phase is an authored
/// constant rather than a connection to the base controller.
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct GroundShortBrakeTopology {
    pub(crate) clip: WalkModeClip,
    pub(crate) initial_phase: GroundLeafPhase,
    pub(crate) to_idle: GroundHandoff,
}

#[allow(dead_code)]
impl GroundShortBrakeTopology {
    pub(crate) const SELECTOR: u32 = 0xa61f_b0fc;

    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let graph=PlayerGraph::read(bytes)?;
        let at=graph.state("*run-idle-short*","run-idle-short")?;
        let w=|o| graph.word(o);
        let nodes=graph.ptr(at+8)?;
        let wires=graph.ptr(at+12)?;
        let constants=graph.ptr(at+16)?;
        let args=graph.ptr(at+20)?;
        ensure!(w(at)?==13 && w(at+4)?==0x0002_0002
            && w(at+28)?==0x0002_ffff && w(at+32)?==0x01ff_0000
            && w(at+40)?==Self::SELECTOR && w(at+44)?==sid("run-idle-short")
            && graph.ptr(at+52)?==args && nodes+13*24<=wires
            && wires+24<=constants && constants+16<=args && args+31*4<=graph.end,
            "UC1 short-stop descriptor changed");
        for (i, node_type, label, init) in [
            (1,0xde1c_7aca,"*outgoing*",0x0002_0000),
            (2,sid("LocoAnimNodeWalkMode"),"motiontree",0x0002_b075),
            (3,0x82eb_1db2,"->idle",0x0006_11bc),
            (4,0x82eb_1db2,"->run-180",0x001f_11bc),
        ] {
            let row=nodes+24*i;
            ensure!(w(row)?==node_type && graph.name(row+8)?==label && w(row+16)?==init,
                "UC1 short-stop node changed: {label}");
        }
        let connection=|at|->Result<PlayerWire>{Ok(PlayerWire::read([w(at)?,w(at+4)?,w(at+8)?]))};
        ensure!(connection(wires)?==(PlayerWire{source:(0,4,0,0),destination:(1,2,1,3),
            width_words:1,retire_after_copy:true})
            && connection(wires+12)?==(PlayerWire{source:(1,2,3,3),destination:(1,3,0,0),
                width_words:1,retire_after_copy:false}),
            "UC1 short-stop native clock/control connections changed");
        // 57D50..57DDC copies args[1] into table 1/node2/group1/word2.
        // 19FE0/1A010 assigns group1 to object +96. 3723B4 initializes
        // frame override +100 to -1 and 372818 therefore reads +104.
        ensure!(w(constants)?==0x0001_0000 && w(constants+4)?==0x0100_010c
            && w(constants+8)?==0x0002_0001 && w(constants+12)?==0x0101_0102
            && w(args)?==1 && w(args+4)?==0x3e8f_5c29,
            "UC1 short-stop authored constant ports changed");
        let initial_phase=GroundLeafPhase::at(f32::from_bits(w(args+4)?))
            .context("UC1 short-stop initial phase")?;
        let motion=args+8;
        ensure!(graph.blob[graph.ptr(motion)?]==0 && graph.blob[graph.ptr(motion+8)?]==0,
            "UC1 short-stop should have neither prebound clip nor alternate");
        let clip=WalkModeClip{primary:graph.name(motion+4)?.into(),alternate:String::new(),
            walk:graph.name(motion+12)?.into()};
        let to_idle=GroundHandoff::read(&graph,args+24)?;
        ensure!(to_idle.target_selector==0xc8fe_bd1f
            && to_idle.active_range==[0.3,100_000_000.] && to_idle.flags==0
            && to_idle.fade==(GroundTransitionFade{primary_span:2.,secondary_span:-1.,curve:0}),
            "UC1 short-stop return to idle changed");
        Ok(Self{clip,initial_phase,to_idle})
    }
}

/// BCUS98103 28D098..28D5F4 release while a directional idle-run is the
/// currently live state. Missing or stale move-control data cannot
/// impersonate its float +112. The argument uses already evaluated
/// stock heading cosine, never an angle or the pressed-control vector.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) enum GroundDirectionalStop {
    Short { selector:u32, explicit_packet:[u32;4] },
    Regular { selector:u32, explicit_packet:[u32;4] },
    RequestTurn,
}

#[allow(dead_code)]
pub(crate) fn stock_directional_ground_stop(active:u32, move_ctrl_70:f32,
    heading: Option<(f32,f32)>) -> Option<GroundDirectionalStop>
{
    use IdleRunDirection::*;
    if ![FrontLeft,FrontRight,BackLeft,BackRight].into_iter().any(|d|d.internal_selector()==active)
        || !move_ctrl_70.is_finite()
    {return None;}
    // These are the four event payload words passed without alteration
    // by 187A4..187D0 to the currently owned graph's vslot +72, not a
    // hardcoded host timing assumption about entering or leaving a clip.
    let packet=|span:f32|[u32::MAX,span.to_bits(),(-1_f32).to_bits(),0];
    if move_ctrl_70>=0.2 {
        return Some(GroundDirectionalStop::Regular{selector:0x9951_941e,explicit_packet:packet(0.2)});
    }
    let (heading_dot,stock_cosine_at_30_degrees)=heading?;
    if !heading_dot.is_finite() || !stock_cosine_at_30_degrees.is_finite(){return None;}
    Some(if heading_dot>0. && heading_dot>stock_cosine_at_30_degrees {
        GroundDirectionalStop::Short{selector:GroundShortBrakeTopology::SELECTOR,
            explicit_packet:packet(0.4)}
    }else{
        GroundDirectionalStop::RequestTurn
    })
}

/// Fresh original *mirror* owner in the installed player base. This
/// is only the constructor receipt; a later native 2B7640 write may
/// change the same component and must be accounted for independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct GroundMirrorBirth {
    word: u32,
}

#[allow(dead_code)]
impl GroundMirrorBirth {
    fn read(file: &PlayerGraph<'_>) -> Result<Self> {
        let at = file.export("*player-base*")?;
        let counts = file.word(at + 4)?;
        let nodes = file.ptr(at + 8)?;
        let constants = file.ptr(at + 16)?;
        let row = nodes + 4 * 24;
        ensure!(file.word(at)? == 39 && counts >> 16 == 0
            && (counts as u16) <= 512 && file.word(row)? == 0x4818_0e0e
            && file.name(row + 8)? == "*mirror*"
            && file.word(row + 12)? == sid("*mirror*")
            && file.word(row + 16)? == 0x0076_0000,
            "UC1 original *mirror* registration");
        for i in 0 ..counts as u16 as usize {
            ensure!(file.word(constants + i * 8)? >> 16 != 4,
                "UC1 base *mirror* has an authored initial override");
        }
        // Original class factory OPD 7B9220 -> 2AE120. Its store
        // 2AE198 initializes the +24 word read by 2B7770 to zero;
        // +16 and +24 may later be written by 2B7640.
        Ok(Self { word: 0 })
    }

    pub(crate) fn initial_word(self) -> u32 { self.word }
}

/// Separate normal first-Run writes. The controller's +80 latch
/// selects the +96 capture only on entry; the actual pose node
/// instead reads the current actor *mirror* component. Never use a
/// mirror-changing turn or alternate controller here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct GroundFirstRunMirror {
    pub(crate) move_ctrl_60:u32,
    pub(crate) actor_word:u32,
}

#[allow(dead_code)]
impl GroundFirstRunMirror {
    pub(crate) fn from_ordinary_first_fr_to_run(base:GroundGraphOwner,previous:GroundGraphOwner,
        next:GroundGraphOwner,previous_actor_word:u32,first_run_latch:bool,
        alternate_mode:bool,ground_70:f32)->Option<Self>
    {
        if base.selector!=sid("*player-base*") || base.generation==0
            || previous.selector!=IdleRunDirection::FrontRight.internal_selector()
            || next.selector!=sid("*run*") || base.generation!=previous.generation
            || next.generation!=previous.generation || previous_actor_word>1
            || first_run_latch || alternate_mode || !ground_70.is_finite() || ground_70<0.
        {return None;}
        // 28FB98..A0 -> 28FD8C/FC copies the already-owned actor
        // *mirror* word to +96. Then 28FC0C/14 with +112 >= 0,
        // +253 clear, reaches 28FE04..14 which writes actor mirror
        // zero. These do not alias, even when both happen to be zero.
        Some(Self{move_ctrl_60:previous_actor_word,actor_word:0})
    }
}

#[cfg(test)]
#[test]
fn uc1_first_run_mirror_capture_is_separate_from_current_graph_word() {
    let frm=|name:&str,generation|GroundGraphOwner{selector:sid(name),generation};
    let base=frm("*player-base*",1);
    let previous=frm("*idle-run-fr*",1);
    let next=frm("*run*",1);
    let decode=|base,word,latch,alternate,d|GroundFirstRunMirror::from_ordinary_first_fr_to_run(
        base,previous,next,word,latch,alternate,d);
    assert_eq!(decode(base,1,false,false,0.1),Some(GroundFirstRunMirror{move_ctrl_60:1,actor_word:0}));
    assert!(decode(frm("*player-base*",2),0,false,false,0.).is_none());
    assert!(decode(base,0,true,false,0.).is_none());
    assert!(decode(base,0,false,true,0.).is_none());
    assert!(decode(base,0,false,false,-0.1).is_none());
    assert!(decode(base,0,false,false,f32::NAN).is_none());
}

/// 28C7C8 is the misaligned directional release target, not
/// the separately named *run-180* state. Each quadrant has two
/// original turn clips and an independently owned settling pair.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundIdleTurnRequest {
    direction: IdleRunDirection,
    pub(crate) selector: u32,
    pub(crate) clip_mix: f32,
    pub(crate) controller_angle_remainder: f32,
    pub(crate) explicit_packet: [u32; 4],
}

#[allow(dead_code)]
impl GroundIdleTurnRequest {
    fn angle_span(direction: IdleRunDirection) -> (f32, f32, f32) {
        use IdleRunDirection::*;
        let pi_6 = f32::from_bits(0x3f06_0a92);
        let pi_2 = f32::from_bits(0x3fc9_0fdb);
        match direction {
            FrontLeft | FrontRight => (pi_6, pi_2, f32::from_bits(0x3f74_7645)),
            BackLeft | BackRight => (pi_2, f32::from_bits(0x4049_0fdb), f32::from_bits(0x3f22_f983)),
        }
    }

    fn angular_phase(direction: IdleRunDirection, clip_mix: f32, angle: f32) -> Option<GroundLeafPhase> {
        if !angle.is_finite() || !(0. ..=1.).contains(&clip_mix) { return None; }
        let (low, high, _) = Self::angle_span(direction);
        // 28CD6C..28CDB0 / 28ED04..28ED48: the original 5-degree
        // offset is subtracted from both the requested and authored arcs.
        let base = f32::from_bits(0x3db2_b8c2);
        let model = (1.-clip_mix).mul_add(low, high*clip_mix)-base;
        GroundLeafPhase::at(1.-((angle-base)/model).clamp(0.,1.))
    }

    /// 28E860..28EDA0 updates move-ctrl +20 from the current facing
    /// against the retained original target. Its denominator keeps the
    /// admitted quadrant endpoints and existing +40 clip coefficient.
    /// Never select a different pair merely because the actor has turned.
    fn live_phase(self, facing_to_original_target: f32) -> Option<GroundLeafPhase> {
        Self::angular_phase(self.direction, self.clip_mix,
            original_ground_acos(facing_to_original_target)?)
    }

    /// This narrow host runner handles no transition stack where
    /// settle can be offered before the original entry blend retires.
    /// Even at the native maximum 3π/2 radians per game second,
    /// the queued settle candidate must remain false throughout that
    /// .2s fade. This is a coverage guard, not new stock arbitration.
    pub(crate) fn entry_blend_cannot_overlap_settle(self, start_dot:f32) -> Option<bool> {
        let start=original_ground_acos(start_dot)?;
        let max_sweep=f32::from_bits(self.explicit_packet[1])*f32::from_bits(0x4096_cbe4);
        Some(self.live_phase((start-max_sweep).max(0.).cos())?.routed_word()<0.9)
    }

    pub(crate) fn from_native_dots(forward: f32, lateral: f32, mirror_word: u32) -> Option<Self> {
        if !(-1. ..=1.).contains(&forward) || !(-1. ..=1.).contains(&lateral) {return None;}
        let direction = IdleRunDirection::from_controller_dots(forward, lateral, mirror_word==1)?;
        let (export, _, selector, _) = GroundIdleTurnTopology::selectors(direction);
        debug_assert_eq!(selector, sid(export));
        let (low, _, factor) = Self::angle_span(direction);
        let angle = original_ground_acos(forward)?;
        // 28CA00..34 / 28CF30 selects and clamps the clip coefficient.
        let clip_mix = ((angle-low)*factor).clamp(0.,1.);
        // The separately routed +20 goes to the animation phases,
        // never to an outgoing pose weight or to the player's yaw.
        let remainder = Self::angular_phase(direction, clip_mix, angle)?.routed_word();
        Some(Self {direction,selector,clip_mix,controller_angle_remainder:remainder,
            explicit_packet:[u32::MAX,0x3e4c_cccd,(-1_f32).to_bits(),0]})
    }
}

/// All four original explicit turn edges from one stock directional
/// entry. They are present on each of the incoming graphs, but their
/// authored flags are zero: merely reaching the edge never requests it.
/// The separate type-0 packet replaces the authored .1-second fallback.
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct GroundIdleTurnRoutes {
    source: IdleRunDirection,
    exits: [GroundHandoff; 4],
}

#[allow(dead_code)]
impl GroundIdleTurnRoutes {
    fn read(file: &PlayerGraph<'_>, source: IdleRunDirection) -> Result<Self> {
        use IdleRunDirection::*;
        let (name, logical, _) = source.id();
        let at = file.state(name, logical)?;
        let n = file.ptr(at + 8)?;
        let params = file.ptr(at + 20)?;
        let mut exits = Vec::with_capacity(4);
        for (i, direction) in [FrontRight,FrontLeft,BackRight,BackLeft].into_iter().enumerate() {
            let row = n + (i + 6) * 24;
            let (export, _, selector, _) = GroundIdleTurnTopology::selectors(direction);
            let label = format!("->{}", &export[1..export.len() - 1]);
            let init = file.word(row + 16)?;
            ensure!(file.word(row)? == 0x82eb_1db2 && file.name(row + 8)? == label
                && init == ((37 + 25 * i as u32) << 16 | 0x11bc),
                "UC1 native explicit turn edge {label}");
            let ptr = params + 4 * (init >> 16) as usize;
            let edge = GroundHandoff::read(file, ptr)?;
            ensure!(edge.target_selector == selector && edge.flags == 0
                && edge.active_range == [-100_000_000.,100_000_000.]
                && edge.fade == (GroundTransitionFade{primary_span:0.1,secondary_span:-1.,curve:0})
                && file.word(ptr + 0x30)? == u32::MAX
                && file.word(ptr + 0x4c)? == (-1_f32).to_bits(),
                "UC1 native explicit turn edge payload {label}");
            exits.push(edge);
        }
        Ok(Self { source, exits: exits.try_into().map_err(|_| anyhow::anyhow!("invalid UC1 turn edge count"))? })
    }

    pub(crate) fn request(&self, source: GroundGraphOwner, phase: GroundLeafPhase,
        forward: f32, lateral: f32, mirror_word: u32,
    )->Option<(GroundIdleTurnRequest, GroundGraphOwner, GroundTransitionPhase)>
    {
        if source.generation == 0 || source.selector != self.source.internal_selector()
            || stock_directional_ground_stop(source.selector, phase.routed_word(),
                Some((forward,f32::from_bits(0x3f06_0a92).cos())))? != GroundDirectionalStop::RequestTurn
        { return None; }
        let request = GroundIdleTurnRequest::from_native_dots(forward,lateral,mirror_word)?;
        let edge = self.exits.iter().find(|edge| edge.target_selector == request.selector)?;
        let mut offer = edge.offer(source, phase)?;
        let [u32::MAX, primary, secondary, curve] = request.explicit_packet else { return None; };
        // 28CB04..28CB1C produces an explicit event; the stock
        // vslot subsequently receives that packet, not a default fade.
        offer.fade = GroundTransitionFade { primary_span:f32::from_bits(primary),
            secondary_span:f32::from_bits(secondary), curve };
        let (selector, fade) = offer.commit(source, Some(request.selector), |id|id==request.selector)?;
        Some((request,GroundGraphOwner{selector,..source},fade))
    }
}

/// Real move-ctrl admission words used by the original turn-facing
/// function at 28599C..285C80, not the input strength or pose weights.
#[derive(Clone,Copy,Debug)]
#[allow(dead_code)]
pub(crate) struct GroundTurnFacingGate {
    pub(crate) word_7c:u32,
    pub(crate) word_80:u32,
    pub(crate) phase_70:f32,
    pub(crate) start_74:f32,
    pub(crate) end_78:f32,
}

#[allow(dead_code)]
impl GroundTurnFacingGate {
    fn fraction(self)->Option<f32> {
        if self.word_80==1 {return Some(1.);}
        if self.word_7c==0 {return Some(0.);}
        if ![self.phase_70,self.start_74,self.end_78].into_iter().all(f32::is_finite) {return None;}
        if self.start_74==0. {return Some(1.);}
        let mut start=self.start_74;
        if self.end_78==start {start-=f32::from_bits(0x38d1_b717);}
        let result=((self.phase_70-start)/(self.end_78-start)).clamp(0.,1.);
        result.is_finite().then_some(result)
    }
}

/// Planar subset of the original +144 facing producer. It needs the
/// real active native selector, retained target axis and current +176
/// derivative. The authored entry and early-turn owners use different
/// clamp rates. Returns a *facing vector*, not the actor quaternion
/// from the subsequent +up → 6B3540 operation or any position change.
#[derive(Clone,Copy,Debug)]
#[allow(dead_code)]
pub(crate) struct GroundTurnFacing {
    owner:GroundGraphOwner,
    target:glam::Vec3,
    pub(crate) derivative:f32,
    limit:GroundFacingLimit,
}

#[derive(Clone,Copy,Debug)]
enum GroundFacingLimit { OrdinaryStep, EarlyTurnStep }

/// Authentic 301500 result for each pre-steering cast. A missing
/// producer is `None`, never an implicit `Miss`.
#[derive(Clone,Copy,Debug)]
#[allow(dead_code)]
pub(crate) enum GroundFacingProbeResult { Miss, HitNormalY(f32) }

#[allow(dead_code)]
impl GroundTurnFacing {
    fn is_planar_unit(v:glam::Vec3)->bool {
        v.is_finite() && v.y==0. && (v.length_squared()-1.).abs()<=2e-5
    }

    /// 290280..29029C supplies world +Y as well as the owned facing.
    /// 6B3940 preserves that forward in basis +32; 6FF7E0 returns the
    /// quaternion later put into actor +20..32. A planar basis has a
    /// unique orientation up to quaternion sign, so no native slope
    /// solver or pose-joint rotation is needed here.
    pub(crate) fn planar_orientation(facing:[f32;3])->Option<[f32;4]> {
        let forward=glam::Vec3::from_array(facing);
        if !Self::is_planar_unit(forward) {return None;}
        Some(glam::Quat::from_rotation_y(forward.x.atan2(forward.z)).to_array())
    }

    fn bind_owner(selector:u32,active:GroundGraphOwner,target:[f32;3],derivative:f32,
        limit:GroundFacingLimit)->Option<Self>
    {
        let target=glam::Vec3::from_array(target);
        (active.generation!=0 && active.selector==selector && Self::is_planar_unit(target)
            && derivative.is_finite()).then_some(Self{owner:active,target,derivative,limit})
    }

    pub(crate) fn bind(request:GroundIdleTurnRequest, active:GroundGraphOwner,
        target:[f32;3],derivative:f32)->Option<Self>
    {
        Self::bind_owner(request.selector,active,target,derivative,GroundFacingLimit::EarlyTurnStep)
    }

    /// The stock neutral graph owns its physical first sample before
    /// the directional request is consumed. Original mode-1 writes
    /// make the same two obstacle probes mandatory here as well.
    pub(crate) fn bind_neutral(idle:&NeutralIdle,active:GroundGraphOwner,
        target:[f32;3],derivative:f32)->Option<Self>
    {
        if !idle.turn_probe_authored {return None;}
        Self::bind_owner(idle.selector,active,target,derivative,GroundFacingLimit::OrdinaryStep)
    }

    /// Same facing routine while a real directional idle-run is still
    /// the head: not a state substitution, fallback yaw, or shortcut
    /// around the two pre-steering obstacle queries.
    pub(crate) fn bind_directional_entry(entry:&IdleRunTopology,request:IdleRunRequest,
        active:GroundGraphOwner,target:[f32;3],derivative:f32)->Option<Self>
    {
        if entry.direction!=request.direction || request.state!=entry.direction.id().2 {return None;}
        Self::bind_owner(entry.direction.internal_selector(),active,target,derivative,
            GroundFacingLimit::OrdinaryStep)
    }

    /// Actual *run* uses the same ordinary global-step cap and rate
    /// 11 as its directional predecessor. The distinct 8/s context
    /// at 2858C0 is *run-180*, not steady run.
    pub(crate) fn bind_steady(topology:&RunTopology,active:GroundGraphOwner,
        target:[f32;3],derivative:f32)->Option<Self>
    {
        if topology.authored_leaves.first().is_none_or(|name|name!="move")
            || topology.block_80!=1 {return None;}
        Self::bind_owner(sid("*run*"),active,target,derivative,GroundFacingLimit::OrdinaryStep)
    }

    #[allow(dead_code)]
    pub(crate) fn bind_run_brake(topology:&GroundExitTopology,active:GroundGraphOwner,
        base:GroundGraphOwner,target:[f32;3],derivative:f32)->Option<Self>
    {
        if topology.brake_control_block_word(active,base)!=Some(1) {return None;}
        Self::bind_owner(sid("*run-idle*"),active,target,derivative,GroundFacingLimit::OrdinaryStep)
    }

    /// The original +128 mode-1 dispatch calls these *pre-steering*
    /// obstacle shapes at 2906AC and 290868. Only a real clear result
    /// (or the separate authored obstacle response) permits selecting
    /// the steering input. Do not substitute the later 914 world sweep.
    pub(crate) fn obstacle_shapes(self, active:GroundGraphOwner, position:[f32;3],live_gait:u32)
        -> Option<[GroundCollisionWorldSweep;2]>
    {
        if active!=self.owner || !position.into_iter().all(f32::is_finite) {return None;}
        let reach=match live_gait {
            // 794FD0 resolves the live gait, not the requested walk mode.
            gait if gait==sid("run")=>f32::from_bits(0x3f33_3333),
            gait if gait==sid("walk")=>0.5,
            _=>return None,
        };
        let probe=GroundCollisionProbe{query_word:3986,surface_mask:0x0400,surface_expected:0,
            radius:f32::from_bits(0x3e4c_cccd),tolerance:0.};
        let delta=(self.target*reach).to_array();
        let [x,y,z]=position;
        let packet=|rise|GroundCollisionWorldSweep{probe,sphere_center:[x,y+rise,z],delta};
        // WALK shortens only the reach; the probes start at +.7 and
        // +1.4 in either gait (2911FC resets the first height to .7).
        let both=[packet(f32::from_bits(0x3f33_3333)),packet(f32::from_bits(0x3fb3_3333))];
        both.iter().all(|r|r.sphere_center.into_iter().all(f32::is_finite)).then_some(both)
    }

    /// 2906B4/290750 take the second cast for a signed miss or a
    /// first normal strictly above .5. 290874/29091C use the same
    /// choice for the direct body-facing branch. The other native
    /// receive paths need their actual resolved contact tangents.
    pub(crate) fn accepts_direct_probe_pair(
        first:Option<GroundFacingProbeResult>,second:Option<GroundFacingProbeResult>,
    )->bool
    {
        let direct=|probe|match probe {
            Some(GroundFacingProbeResult::Miss)=>true,
            Some(GroundFacingProbeResult::HitNormalY(y))=>(-1. ..=1.).contains(&y) && y>0.5,
            None=>false,
        };
        direct(first) && direct(second)
    }

    pub(crate) fn advance(&mut self, active:GroundGraphOwner,facing:[f32;3],
        gate:GroundTurnFacingGate,global_step:f32,entry_power:f32)->Option<([f32;3],f32)>
    {
        let facing=glam::Vec3::from_array(facing);
        if active!=self.owner || !Self::is_planar_unit(facing) || !global_step.is_finite()
            || global_step<0. || !(0. ..=1.).contains(&entry_power) {return None;}
        let dot=facing.dot(self.target).clamp(-1.,1.);
        // Near antipodal cases need the full original special vector
        // path; do not guess an axis or convert that case to yaw wrap.
        if dot < -0.99999 {return None;}
        let angle=original_ground_acos(dot)?;
        let mix=gate.fraction()?;
        // 2858C0 uses 8/s only for *run-180* (17858072),
        // which this subset cannot bind. The other admitted heads
        // take the 11/s constant at 2858D4.
        let (damped,derivative)=ground_spring(angle,self.derivative,global_step,11.,0.,false);
        // 285A24..285C18 admits 3*pi/2 times the global step on
        // the four early-turn selectors. The ordinary 4*pi branch
        // also uses the global step: 2859DC loads f30 directly from
        // the same 1018B044 pointer, distinct from caller input power.
        let cap=match self.limit {
            GroundFacingLimit::OrdinaryStep=>global_step*f32::from_bits(0x4149_0fdb),
            GroundFacingLimit::EarlyTurnStep=>global_step*f32::from_bits(0x4096_cbe4),
        };
        // 285A68/84/88 selects max(blended residual, angle - cap).
        // The normal 285C88..285D64 path feeds that signed residual
        // into both sine coefficients. A small negative value is an
        // original overshoot, not a cancellation or snap to +192.
        // Keep the independent early-turn and reverse subcases out of
        // this admitted ordinary solution.
        let remain=angle.mul_add(1.-mix,damped*mix).max(angle-cap);
        if !derivative.is_finite() || !remain.is_finite() || remain>angle
            || (remain<0. && !matches!(self.limit,GroundFacingLimit::OrdinaryStep))
        {return None;}
        let toward=if angle<=f32::from_bits(0x3a83_126f) {
            self.target
        }else{
            // 285CA8/CC0 and 285D0C/20 use the two sine coefficients.
            // CPU trig here matches the spherical formula, not native
            // vector normalization's approximate VMX reciprocal sqrt.
            let inv=angle.sin().recip();
            (facing*(remain.sin()*inv)+self.target*((angle-remain).sin()*inv))
                .try_normalize()?
        };
        let next=toward.dot(self.target).clamp(-1.,1.);
        self.derivative=derivative;
        Some((toward.to_array(),next))
    }
}

#[derive(Debug)]
pub(crate) struct GroundIdleTurnTopology {
    direction: IdleRunDirection,
    pub(crate) turn: [String; 2],
    pub(crate) settle: [String; 2],
    pub(crate) to_settle: GroundHandoff,
    pub(crate) to_idle: GroundHandoff,
}

/// A different stock stage: the settle children no longer sample
/// angular phase. Both ordinary clip clocks and the outgoing fade
/// advance, and none can be inherited by a replacement OldPlayer.
#[allow(dead_code)]
pub(crate) struct GroundIdleTurnSettlePlayback {
    owner:GroundGraphOwner,
    request:GroundIdleTurnRequest,
    clocks:[GroundLeafPlayback;2],
    fade:GroundTransitionPhase,
}

#[allow(dead_code)]
impl GroundIdleTurnSettlePlayback {
    pub(crate) fn tick<'a>(&mut self, topology:&'a GroundIdleTurnTopology,
        active:GroundGraphOwner, dt:f32,
    )->Option<(f32,[(&'a str,f32,GroundLeafSample);2],Option<GroundHandoffOffer>)>
    {
        if active!=self.owner { return None; }
        let [a,b]=topology.select_pose(self.request,true)?;
        let incoming=self.fade.tick(dt)?[0];
        let [ref mut first,ref mut second]=self.clocks;
        let sa=first.tick(dt,None)?;
        let sb=second.tick(dt,None)?;
        // Like the previous turn graph, the actual candidate reads
        // only the first leaf's +168 output, not an averaged pose clock.
        Some((incoming,[(a.0,a.1,sa),(b.0,b.1,sb)],topology.to_idle.offer(active,sa.after)))
    }

    pub(crate) fn commit_idle(&self, topology:&GroundIdleTurnTopology,
        active:GroundGraphOwner, offer:GroundHandoffOffer)
        -> Option<(GroundGraphOwner,GroundTransitionPhase)>
    {
        // The outgoing instance still owns both the just-read first
        // leaf and its active candidate. Do not admit a prior queued
        // candidate merely because both happen to target idle.
        if active!=self.owner || self.fade.progress[0]!=1.
            || topology.to_idle.offer(active,self.clocks[0].current())?!=offer
        { return None; }
        let (selector,fade)=offer.commit(active,None,|id|id==sid("*idle*"))?;
        Some((GroundGraphOwner{selector,..active},fade))
    }
}

#[allow(dead_code)]
impl GroundIdleTurnTopology {
    fn selectors(d: IdleRunDirection) -> (&'static str,&'static str,u32,u32) {
        use IdleRunDirection::*;
        match d {
            FrontLeft => ("*idle-turn-fl*","*idle-turn-fl-settle*",0xac03_53f1,0x5bf5_5ce5),
            FrontRight => ("*idle-turn-fr*","*idle-turn-fr-settle*",0xd3cc_3416,0xe873_8237),
            BackLeft => ("*idle-turn-bl*","*idle-turn-bl-settle*",0xab61_e1ed,0x5035_e617),
            BackRight => ("*idle-turn-br*","*idle-turn-br-settle*",0xd4ae_860a,0xe3b3_38c5),
        }
    }

    pub(crate) fn read(bytes: &[u8], direction: IdleRunDirection) -> Result<Self> {
        Self::read_file(&PlayerGraph::read(bytes)?,direction)
    }

    fn read_file(file:&PlayerGraph<'_>,direction:IdleRunDirection)->Result<Self> {
        let (turn, settle, selector, successor) = Self::selectors(direction);
        let branch=|name:&str,id:u32,target:u32,settling:bool| -> Result<([String;2],GroundHandoff)> {
            let at=file.export(name)?;
            let w=|at|file.word(at);
            let (nodes,wires,constants,params,children)=(file.ptr(at+8)?,file.ptr(at+12)?,file.ptr(at+16)?,
                file.ptr(at+20)?,file.ptr(at+52)?);
            let wires_count=if settling {3}else{7};
            ensure!(w(at)?==14 && w(at+4)?==(wires_count<<16|1) && w(at+40)?==id &&
                w(at+28)?==0x0004_ffff && w(at+32)?==0x01ff_0002 &&
                nodes+14*24<=wires && wires+12*wires_count as usize<=constants &&
                constants+8<=children && children+16<=params,
                "invalid mounted UC1 idle turn {name}");
            ensure!(w(constants)?==0x0001_0000 && w(constants+4)?==0x0100_010c && w(params)?==1,
                "original idle turn outgoing group");
            for (i,kind,label,parameter) in [
                (2,sid("LocoAnimNode"),"anim1",0x0001_52e7),
                (3,sid("LocoAnimNode"),"anim2",0x0002_52e7),
                (4,sid("LocoBlendNode"),"motiontree",0x0003_2ec3),
            ] {
                let n=nodes+24*i;
                ensure!(w(n)?==kind && file.name(n+8)?==label && w(n+16)?==parameter,
                    "original idle turn {name} node {label}");
            }
            for (i,dst) in [2,3].into_iter().enumerate() {
                let n=children+8*i;
                ensure!(w(n)?==0x0004_0000|dst && w(n+4)?==0x101,"original turn clip order");
            }
            let transition=if settling{5}else{13};
            let label=if settling{"->idle"}else{"->settle"};
            let node=nodes+24*transition;
            ensure!(w(node)?==0x82eb_1db2 && file.name(node+8)?==label,"original turn candidate {label}");
            let mut links=(0..wires_count as usize).map(|i|{
                let n=wires+12*i;
                Ok([w(n)?,w(n+4)?,w(n+8)?])
            }).collect::<Result<Vec<_>>>()?;
            let mut expected=vec![[0x0001_0004,0x0001_0006,0x0100_0101],
                [0x0004_0004,0x0001_0000,0x0102_0101],
                [(2<<16)|transition as u32,0x0101_0303,0x0000_0100]];
            if !settling {
                for n in [2,3] { for mode in [0x0102_0101,0x0204_0100] {
                    expected.push([0x0001_0000|n,0x0001_0001,mode]);
                } }
            }
            links.sort_unstable(); expected.sort_unstable();
            ensure!(links==expected,"original idle turn {name} live phase / factor wires");
            let handoff=GroundHandoff::read(file,params+4*((w(node+16)?>>16) as usize))?;
            ensure!(handoff.target_selector==target && handoff.active_range==[if settling{1.}else{0.9},100_000_000.]
                && handoff.flags==1 && handoff.fade==(GroundTransitionFade{
                    primary_span:if settling {2.}else{0.1},secondary_span:-1.,curve:0,
                }),"original idle turn {name} transition range or owner");
            let clips=[file.name(params+4)?.to_owned(),file.name(params+8)?.to_owned()];
            ensure!(clips[0]!=clips[1],"invalid turn clip pair");
            Ok((clips,handoff))
        };
        let (turn,to_settle)=branch(turn,selector,successor,false)?;
        let (settle,to_idle)=branch(settle,successor,sid("*idle*"),true)?;
        Ok(Self {direction,turn,settle,to_settle,to_idle})
    }

    /// Exact live turn sample (not settle): the two source leaves use
    /// the same original angular phase but keep their own clip extents.
    /// 19F30 publishes group 1 at +96 and group 2 at +128. The original
    /// 01020101 link seeds each +104 once; 02040100 refreshes +144,
    /// which overrides time accumulation at 37194C..371958. Only the
    /// still-active receiver may offer the *settle* transition.
    pub(crate) fn sample_turn_by_orientation(&self, request:GroundIdleTurnRequest,
        active:GroundGraphOwner, facing_to_original_target:f32,
        mut clock:impl FnMut(&str)->Option<GroundClipClock>,
    ) -> Option<([(&str,f32,f32);2], Option<GroundHandoffOffer>)>
    {
        if active.generation==0 || active.selector!=request.selector { return None; }
        let phase = request.live_phase(facing_to_original_target)?;
        let [a,b] = self.select_pose(request,false)?;
        let sample = |(name, weight), clock: &mut dyn FnMut(&str)->Option<GroundClipClock>| {
            let GroundClipClock{frames,fps,looping}=clock(name)?;
            if looping { return None; }
            GroundLeafPhase::period(frames,fps)?;
            // 43C80 samples the fractional *authored source* extent,
            // not the distinct bind period used by an unforced clock.
            Some((name,weight,phase.routed_word()*(frames-1) as f32/fps))
        };
        Some(([sample(a,&mut clock)?,sample(b,&mut clock)?], self.to_settle.offer(active,phase)))
    }

    pub(crate) fn bind_settle(&self, request:GroundIdleTurnRequest,
        source:GroundGraphOwner, offer:GroundHandoffOffer,
        mut clock:impl FnMut(&str)->Option<GroundClipClock>,
    )->Option<GroundIdleTurnSettlePlayback>
    {
        if source.generation==0 || source.selector!=request.selector { return None; }
        let [a,b]=self.select_pose(request,true)?;
        let (selector,fade)=offer.commit(source,None,|target|target==self.to_settle.target_selector)?;
        let bind=|name,lookup:&mut dyn FnMut(&str)->Option<GroundClipClock>| {
            let GroundClipClock{frames,fps,looping}=lookup(name)?;
            if looping {return None;}
            GroundLeafPlayback::from_clip(frames,fps,false,-1.,0.,1.)
        };
        Some(GroundIdleTurnSettlePlayback{
            owner:GroundGraphOwner{selector,..source},request,
            clocks:[bind(a.0,&mut clock)?,bind(b.0,&mut clock)?],fade,
        })
    }

    /// This is GRAF composition only; use the two absolute source
    /// clocks independently when binding a live state, never blend
    /// their phases or infer actual player rotation from a skin pose.
    pub(crate) fn select_pose(&self, request: GroundIdleTurnRequest, settling: bool) -> Option<[(&str,f32);2]> {
        if self.direction!=request.direction || request.selector!=Self::selectors(self.direction).2
            || !(0. ..=1.).contains(&request.clip_mix) {return None;}
        let [l,r]=if settling {&self.settle}else{&self.turn};
        Some([(l,1.-request.clip_mix),(r,request.clip_mix)])
    }
}

/// BCUS98103 2B4B98..2B4C44 projects the processed input into
/// the real Player movement basis (not the final presented camera). The
/// two dot outputs and the reconstructed three-vector keep distinct
/// roles. Both axes must come from the actor's owned native ingress.
pub(crate) fn stock_project_ground_ingress(strength:f32, direction:[f32;3],
    axis0:[f32;3], axis1:[f32;3]) -> Option<([f32;2],[f32;3])>
{
    if !(0. ..=1.).contains(&strength)
        || direction.into_iter().chain(axis0).chain(axis1).any(|x|!x.is_finite())
    {return None;}
    let axes=[axis0,axis1];
    let coefficients=axes.map(|a|strength*a[2].mul_add(direction[2],
        a[0].mul_add(direction[0],a[1]*direction[1])));
    let output=std::array::from_fn(|i|coefficients[0].mul_add(axis0[i],coefficients[1]*axis1[i]));
    coefficients.into_iter().chain(output).all(f32::is_finite).then_some((coefficients,output))
}

/// Specific writes in original GroundMove activation +0x14 (284878),
/// not guessed initial stick direction or the direction of +160 speed.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct GroundControllerAxisBirth {
    pub(crate) previous_30:[f32;3],
    pub(crate) facing_90:[f32;3],
    pub(crate) desired_c0:[f32;3],
}

impl GroundControllerAxisBirth {
    /// 284C68..284D04 reads OldPlayer+20 and publishes the original
    /// local-Z forward vector to controller +144/+192/+48. Don't
    /// normalize the quaternion again or borrow a later camera yaw.
    pub(crate) fn from_old_player_rotation(q:[f32;4])->Option<Self> {
        let actor=glam::Quat::from_array(q);
        if !actor.is_finite() || (actor.length_squared()-1.).abs()>2e-5 {return None;}
        let [x,y,z,w]=q;
        let xx_yy=x.mul_add(x,y*y);
        let x_project=x.mul_add(z,w*y);
        let y_project=z.mul_add(y,-(x*w));
        let direction=[x_project+x_project,y_project+y_project,xx_yy.mul_add(-2.,1.)];
        Some(Self {previous_30:direction,facing_90:direction,desired_c0:direction})
    }
}

/// 290050..2900CC updates desired axis +192 only when current squared
/// power exceeds .7 of previous +216. No-input frames decay +216 and
/// preserve the previous desired axis. Starting orientation remains
/// supplied by the owner, not assumed to be global forward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundDesiredAxis {
    pub(crate) desired: [f32;3],
    pub(crate) average_power: f32,
}

#[allow(dead_code)]
impl GroundDesiredAxis {
    /// This receiver uses actor-owned movement-frame axes, not the
    /// camera's final quaternion. Only already projected game input and
    /// the squared power stored by the physical writer can feed it.
    pub(crate) fn ingest(&mut self, power:f32, world_input:[f32;3], movement_rotation:[f32;4])
        -> Option<bool>
    {
        let frame=glam::Quat::from_array(movement_rotation);
        if !frame.is_finite() || (frame.length_squared()-1.).abs()>1e-4 {return None;}
        let norm=glam::Vec3::from_array(world_input);
        if !norm.is_finite() {return None;}
        if power==0. {return self.tick(0.,[0.;3]);}
        let direction=norm.try_normalize()?;
        let (_,mapped)=stock_project_ground_ingress(power.sqrt(),direction.to_array(),
            (frame*glam::Vec3::X).to_array(),(frame*glam::Vec3::Z).to_array())?;
        self.tick(power,mapped)
    }

    pub(crate) fn tick(&mut self,power:f32,projected:[f32;3]) -> Option<bool> {
        if !(0. ..=1.).contains(&power) || !(0. ..=1.).contains(&self.average_power)
            || projected.into_iter().chain(self.desired).any(|x|!x.is_finite())
        {return None;}
        let born=power>self.average_power*f32::from_bits(0x3f33_3333);
        if born {
            let v=glam::Vec3::from_array(projected);
            let length=v.length_squared();
            if !length.is_finite(){return None;}
            self.desired=if length>f32::from_bits(0x0da2_4260) {
                (v*length.sqrt().recip()).to_array()
            }else{[0.,0.,1.]};
        }
        self.average_power=(power+self.average_power)*0.5;
        Some(born)
    }
}

/// Actual ordinary collision velocity differs from the animation
/// offset stream. For installed front-left/right entry and live RUN,
/// 285120..2852F8 advances +160 toward the controller's +192 vector at
/// the vslot 282528 speed. 290278/2DDFA0 publishes that vector into
/// PlayerCollision +16. The caller must supply the actual independently
/// resolved direction, speed and game step; a camera axis or an `align`
/// clip endpoint is not a substitute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundEntryVelocity {
    selector:u32,
    vector:[f32;3],
    magnitude:f32,
}

#[allow(dead_code)]
impl GroundEntryVelocity {
    pub(crate) fn vector(self)->[f32;3] { self.vector }

    pub(crate) fn step(selector:u32, gait:u32, previous:[f32;3], wanted:[f32;3],
        desired_speed:f32, dt:f32) -> Option<Self>
    {
        if ![IdleRunDirection::FrontLeft.internal_selector(),IdleRunDirection::FrontRight.internal_selector()]
            .contains(&selector) || gait!=sid("run")
            || !previous.into_iter().chain(wanted).chain([desired_speed,dt]).all(f32::is_finite)
            || desired_speed<0. || dt<0.
        {return None;}
        let delta: [f32;3]=std::array::from_fn(|i|wanted[i]*desired_speed-previous[i]);
        let len=(delta[2].mul_add(delta[2],delta[0].mul_add(delta[0],delta[1]*delta[1]))).sqrt();
        if !len.is_finite() {return None;}
        let vector=if len>f32::from_bits(0x38d1_b717) {
            let step=(dt*f32::from_bits(0x4170_0000)).min(len)/len;
            std::array::from_fn(|i|delta[i].mul_add(step,previous[i]))
        } else {previous};
        let magnitude=(vector[2].mul_add(vector[2],vector[0].mul_add(vector[0],vector[1]*vector[1]))).sqrt();
        magnitude.is_finite().then_some(Self{selector,vector,magnitude})
    }
}

/// The native directional controller's +180 and published +16
/// cross the original entry→Run transition on the same body.
/// Neither value is obtained from the resulting root position.
#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundSteadyVelocitySeed {
    live:GroundGraphOwner,
    body:(u32,u64),
    prior:GroundEntryVelocity,
}

#[allow(dead_code)]
impl GroundSteadyVelocitySeed {
    pub(crate) fn from_directional_handoff(entry:&IdleRunPlayback,topology:&IdleRunTopology,
        outgoing:GroundGraphOwner,published_by:GroundGraphOwner,body:GroundCollisionBody,
        prior:GroundEntryVelocity)->Option<Self>
    {
        if outgoing!=published_by || outgoing.generation!=body.generation.checked_add(1)?
            || ![IdleRunDirection::FrontLeft.internal_selector(),IdleRunDirection::FrontRight.internal_selector()]
                .contains(&outgoing.selector) || prior.selector!=outgoing.selector
            || !prior.vector.into_iter().all(f32::is_finite)
            || !prior.magnitude.is_finite() || prior.magnitude<0.
        {return None;}
        let (live,_)=entry.steady_departure(topology,outgoing)?;
        Some(Self {live,body:(body.id,body.generation),prior})
    }

    pub(crate) fn first_step(self,live:GroundGraphOwner,body:GroundCollisionBody,gait:u32,
        desired_speed:f32,axis:[f32;3],dt:f32,words:GroundTurnFacingGate)->Option<GroundSteadyVelocity>
    {
        if live!=self.live || (body.id,body.generation)!=self.body {return None;}
        GroundSteadyVelocity::step(live,gait,self.prior.magnitude,desired_speed,self.prior.vector,axis,dt,words)
    }
}

/// Owner-specific steady motion scalar at 284F18..285104. This is
/// not the directional entry's capped vector chase (285120) and not
/// animation-align displacement. The normal run branch reads the
/// prior PlayerCollision +16 value published by 2DDFA0/4. The
/// 2E0D40→2E0C10→2E09F0 path consumes it as a request and publishes
/// the resolved position separately; it does not rewrite +16 to
/// match root displacement. +180 chases the live transition mix
/// before rebuilding a vector from the independent current +144 axis.
#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundSteadyVelocity {
    pub(crate) scalar_180:f32,
    pub(crate) vector_160:[f32;3],
    pub(crate) window_start_74:f32,
}

#[allow(dead_code)]
impl GroundSteadyVelocity {
    pub(crate) fn first_from_stock_neutral(source:GroundGraphOwner,desired_speed:f32,
        axis:[f32;3],dt:f32,words:GroundTurnFacingGate)->Option<Self>
    {
        if source.selector!=sid("*idle*") || words.word_80!=1 {return None;}
        Self::ordinary_step(source,sid("run"),0.,desired_speed,[0.;3],axis,dt,words)
    }

    pub(crate) fn step(active:GroundGraphOwner,gait:u32,previous_scalar:f32,
        desired_speed:f32,collision_velocity_word:[f32;3],axis_144:[f32;3],dt:f32,
        words:GroundTurnFacingGate)->Option<Self>
    {
        if active.selector!=sid("*run*") {return None;}
        Self::ordinary_step(active,gait,previous_scalar,desired_speed,collision_velocity_word,axis_144,dt,words)
    }

    /// 282630/34/54 selects literal zero from the physical neutral
    /// sample before any nonzero-input turn-angle arm. The already-live
    /// normal Run or RunIdle +128==1 writer then chases that value by
    /// 15*delta, never an instantaneous zero of the previous +16.
    #[allow(dead_code)]
    pub(crate) fn from_released_run(active:GroundGraphOwner,base:GroundGraphOwner,
        run:&RunTopology,exits:&GroundExitTopology,previous:Self,axis:[f32;3],dt:f32,
        input_power:f32)->Option<Self>
    {
        if input_power!=0. || dt<=0. {return None;}
        let word_80=run.control_block_word(active,base)
            .or_else(||exits.brake_control_block_word(active,base))?;
        if word_80!=1 {return None;}
        Self::ordinary_step(active,sid("run"),previous.scalar_180,0.,previous.vector_160,axis,dt,
            GroundTurnFacingGate{word_7c:0,word_80,phase_70:0.,start_74:0.,end_78:0.})
    }

    /// Conservative upper bound under an independently established
    /// ordinary Move, resetting to the authored idle graph. A nonzero
    /// pad, script owner, airborne state, or final nonexact bound
    /// cannot turn a stationary compatibility position into source
    /// PlayerCollision +16. The initial upper bound must come from
    /// the caller's separate active gait and room authority.
    pub(crate) fn neutral_speed_upper_bound(idle:&NeutralIdle,active:GroundGraphOwner,
        previous_upper:f32,dt:f32,mapped_power:f32)->Option<f32>
    {
        if mapped_power!=0. || !(0. ..=0.0334).contains(&dt) || dt==0.
            || !idle.admits_authored_completed_move_phase(active)
        {return None;}
        // Actual 2856FC uses no contribution from the previous +16
        // vector when +128=1. 282630..654 gives the literal zero target.
        let gate=GroundTurnFacingGate{word_7c:0,word_80:1,phase_70:0.,start_74:0.,end_78:0.};
        Some(Self::ordinary_step(active,sid("run"),previous_upper,0.,[0.;3],[0.,0.,1.],dt,gate)?.scalar_180)
    }

    fn ordinary_step(active:GroundGraphOwner,gait:u32,previous_scalar:f32,
        desired_speed:f32,collision_velocity_word:[f32;3],axis_144:[f32;3],dt:f32,
        words:GroundTurnFacingGate)->Option<Self>
    {
        if active.generation==0 || gait!=sid("run")
            || dt<0. || previous_scalar<0. || desired_speed<0.
            || !collision_velocity_word.into_iter().chain(axis_144).chain([
                previous_scalar,desired_speed,dt,words.phase_70,
                words.start_74,words.end_78,
            ]).all(f32::is_finite) {return None;}

        // 284F74..284FC4 reads the resident prior +16 word, not
        // the current desired speed or the resolved root. Preserve the native
        // dot association (squared XYZ, then sum), and limit this
        // bridge to the ordinary finite scale.
        let [x,y,z]=collision_velocity_word;
        let speed2=(x*x+y*y)+z*z;
        if !speed2.is_finite(){return None;}
        // 284F38/4C/60 produces 0x00800000, then 284F98 and
        // 284FB0 zero the subnormal branch before consumption.
        let measured=if speed2>f32::MIN_POSITIVE{speed2.sqrt()}else{0.};
        let mut start=words.start_74;
        let target=if words.word_80==1 {
            desired_speed // 2856FC zeros the collision contribution
        } else if words.word_7c==0 {
            measured // 285034 zeros the desired contribution
        } else if start==0. {
            desired_speed // 285704; no active starting read
        } else {
            if start==words.end_78 {start-=f32::from_bits(0x38d1_b717);}
            let blend=((words.phase_70-start)/(words.end_78-start)).clamp(0.,1.);
            if !blend.is_finite(){return None;}
            desired_speed*blend+measured*(1.-blend)
        };
        let cap=(dt*f32::from_bits(0x4170_0000)).max(0.);
        let diff=target-previous_scalar;
        let scalar=previous_scalar+diff.clamp(-cap,cap);
        let vector=axis_144.map(|v|v*scalar);
        scalar.is_finite().then_some(())?;
        vector.into_iter().all(f32::is_finite).then_some(Self {
            scalar_180:scalar,vector_160:vector,window_start_74:start,
        })
    }
}

/// 28D780/28E004 attach the exact idle motion command class before
/// 2827F8 re-enters the physical receiver. Its VMX lane mask rejects
/// only Y at 282848, leaving horizontal velocity for the next motion
/// evaluator. A neutral stick is not permission to zero all displacement.
#[allow(dead_code)]
pub(crate) fn stock_idle_motion_begin(velocity:[f32;3])->Option<[f32;3]> {
    velocity.into_iter().all(f32::is_finite).then_some([velocity[0],0.,velocity[2]])
}

/// Same-generation world collision receiver for PlayerCollision +80.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundCollisionBody {
    pub(crate) id: u32,
    pub(crate) generation: u64,
    pub(crate) registered_position: [f32;3],
    pub(crate) contact_offset: [f32;3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundCollisionProbe {
    pub(crate) query_word:u32,
    /// Native descriptor +8/+4, copied to queued +12/+14. These
    /// halfwords never describe the eventual contact's reported PAT.
    surface_mask:u16,
    surface_expected:u16,
    pub(crate) radius:f32,
    pub(crate) tolerance:f32,
}

#[allow(dead_code)]
impl GroundCollisionProbe {
    pub(crate) fn surface_filter(self)->(u16,u16) {
        (self.surface_mask,self.surface_expected)
    }

    /// Stock sphere type-E compares original packet+144, then packs
    /// the same exact halfword to contact +6 beside the 3 signed
    /// quantized normal lanes. The shape's auxiliary per-face word
    /// occupies +12, not the PlayerCollision +44 PAT result. This is
    /// material admission, not a hit or permission for displacement.
    pub(crate) fn type_e_candidate_pat(self, surface:u16)->Option<u16> {
        (surface & self.surface_mask == self.surface_expected).then_some(surface)
    }

    /// 5D7DD0..5D7E18 packs the request bits into the collision job
    /// field (copied at 5D808C). These are operation flags, not the
    /// per-triangle PAT word returned in an accepted hit.
    pub(crate) fn job_flags(self)->u16 {
        [(6,2),(7,4),(8,1),(12,3),(10,5),(14,7),(16,9),(15,8)]
            .into_iter().fold(0,|flags,(from,to)|{
                flags|(((self.query_word>>from)&1) as u16)<<to
            })
    }
}

/// Initial shape request only. It cannot authorize a movement result;
/// an accepted query may slide, and an absent host collider is not a
/// native miss receipt. Do not feed this lifted center to support.
#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundCollisionWorldSweep {
    pub(crate) probe:GroundCollisionProbe,
    pub(crate) sphere_center:[f32;3],
    pub(crate) delta:[f32;3],
}

/// The original world-motion query can submit both shapes in one
/// parallel batch. Neither this declaration nor either individual
/// candidate alone grants permission to move.
#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) enum GroundCollisionShapeBatch {
    Single(GroundCollisionWorldSweep),
    Dual([GroundCollisionWorldSweep; 2]),
}

#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundCollisionSupportQuery {
    pub(crate) probe:GroundCollisionProbe,
    pub(crate) origin:[f32;3],
    pub(crate) delta:[f32;3],
}

/// PlayerCollision +131 and +134 are different flags. Preserve +131
/// on a missed primary query; the original speed reader uses it to
/// restrict the fast mix, not to decide that Drake is grounded.
#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundSupportState {
    pub(crate) restrict_fast_mix:bool,
    pub(crate) supported:bool,
    retained_normal:[f32;3],
}
impl GroundSupportState {
    /// 2DDF4C/2DDF7C initialize +134 to one, and 2DDF98 initializes
    /// +0 to world up. The constructor does not write +131, so that
    /// byte must come from the independently allocated owner.
    pub(crate) fn native_birth(restrict_fast_mix:bool)->Self {
        Self {restrict_fast_mix,supported:true,retained_normal:[0.,1.,0.]}
    }
}

#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundSupportHit {
    pub(crate) native_pat:u32,
    pub(crate) normal_y:f32,
}

#[allow(dead_code)]
impl GroundSupportState {
    /// Unlike the primary support vote, this receipt is accepted by
    /// 2DE8F8 after its world sweep (including the optional fallback).
    /// At 2DEC34 non-bit7 faces take the strict Y > .4 test
    /// 2DEFD8..2DF004; bit12 may admit a non-upward native normal.
    /// 2DEC74 writes PlayerCollision +0 without changing +134.
    pub(crate) fn accept_world_normal(&mut self, normal:[f32;3], pat:u32)->bool {
        if normal.iter().all(|v|v.is_finite())
            && (pat&(1<<12)!=0 || (pat&(1<<7)==0 && normal[1]>0.4)) {
            self.retained_normal=normal;
            true
        }else{false}
    }

    /// 2DDFB0/2DDFD0: return global up while no support is registered;
    /// never use the most recent primary probe normal as a substitute.
    pub(crate) fn normal(self)->[f32;3] {
        if self.supported {self.retained_normal}else{[0.,1.,0.]}
    }

    /// 2E01EC..2E0218 is used after the no-support primary shape.
    /// 2E0460..2E04CC uses the established support shape. Both permit
    /// PAT bit12 immediately; PAT bit7 vetoes other support. Only the
    /// existing-contact branch additionally requires normal.y > .4.
    /// Returns the exact fallback query displacement when needed.
    pub(crate) fn accept_primary(&mut self, hit:Option<GroundSupportHit>)->Option<[f32;3]> {
        let had_support=self.supported;
        self.supported=match hit.filter(|h|h.normal_y.is_finite()) {
            None=>false,
            Some(hit)=>{
                self.restrict_fast_mix=hit.native_pat&(1<<12)!=0;
                self.restrict_fast_mix || (hit.native_pat&(1<<7)==0
                    && (!had_support || hit.normal_y>0.4))
            }
        };
        (!self.supported).then_some([0.,-0.5,0.])
    }

    /// 2E02D0 calls the separate world move path when primary support
    /// failed. 2E0364 compares the accepted displacement length (not
    /// requested drop or query fraction) strictly below .4, changing
    /// only +134. Keep the original PAT effect from the primary pass.
    pub(crate) fn accept_drop(&mut self, accepted_delta:[f32;3])->bool {
        if self.supported {return false;}
        let length=glam::Vec3::from_array(accepted_delta).length();
        if !length.is_finite() {return false;}
        self.supported=length<0.4;
        true
    }
}

/// Same activated original Fall process and same weak collision body.
/// A rendered Fall clip alone (or compatibility `grounded`) cannot create this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct OrdinaryFallOwner {
    pub(crate) body: (u32, u64),
    pub(crate) incarnation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct OrdinaryDryFallFrame {
    pub(crate) owner: OrdinaryFallOwner,
    pub(crate) tick: u64,
    /// OldPlayer +D8 and current pose +A0/+4 Y; independent of the
    /// FallController +14 and its object's +10/+8 landing-graph Y.
    pub(crate) old_player_start_y: f32,
    pub(crate) old_player_world_y: f32,
    pub(crate) fall_seconds: f32,
    pub(crate) player_mode_word: i32,
    /// This frame's completed 251078 collision advance, not spawn +134,
    /// compatibility touching-ground, or the previous frame's vote.
    pub(crate) collision: (OrdinaryFallOwner, u64, GroundSupportState),
}

#[allow(dead_code)]
impl OrdinaryDryFallFrame {
    /// Fall 251848 advances its +1C clock, potentially sets the sign
    /// flag after 5s at 251C08, reads the inverse of native +134 through
    /// 250E18, then tests the exact 8m cutoff. This only offers the
    /// nonfatal dry branch. Other native successor branches are not
    /// emulated here and cannot silently become a Move enqueue.
    pub(crate) fn ordinary_move_offer(self, live: OrdinaryFallOwner) -> bool {
        let drop = self.old_player_start_y - self.old_player_world_y;
        self.owner == live && live.body.0 != 0 && live.incarnation != 0
            && (self.collision.0, self.collision.1) == (live, self.tick)
            && self.collision.2.supported
            && (0. ..=5.).contains(&self.fall_seconds)
            && self.player_mode_word >= 0 && drop.is_finite() && drop <= 8.
    }
}

/// Original 2512C0's animation request is separate from the 252194
/// Move enqueue. A known fit miss is not a disconnected host query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum OrdinaryLandingFit { Pending, NativeMiss, NativeHit }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum OrdinaryLandingPose { Suppressed, AwaitFit, Request(u32) }

/// Receiver for the mounted FallController graph commands. The height
/// is calculated from its own +14 initial sample, not the OldPlayer
/// process's separate lethal threshold at +D8. The game tests mapped
/// radius for exact zero, not the already squared Run blend parameter.
#[allow(dead_code)]
pub(crate) fn ordinary_landing_pose(current: u32, start_y: f32, collision_y: f32,
    mapped_radius: f32, fit: OrdinaryLandingFit) -> Option<OrdinaryLandingPose>
{
    if matches!(current, 0x32d5_2e7a | 0x1e55_99ca) {
        return Some(OrdinaryLandingPose::Suppressed);
    }
    let drop = start_y - collision_y;
    if !drop.is_finite() || !(0. ..=1.).contains(&mapped_radius) { return None; }
    let moving = if mapped_radius == 0. { false } else {
        match fit {
            OrdinaryLandingFit::Pending => return Some(OrdinaryLandingPose::AwaitFit),
            OrdinaryLandingFit::NativeMiss => true,
            OrdinaryLandingFit::NativeHit => false,
        }
    };
    let command = if drop > 1.5 {
        if moving { 0xf2ae_98fa } else { 0x542e_42b2 }
    } else if drop > 0.5 {
        if moving { 0x87fe_ce0a } else { 0xf309_c43e }
    } else if moving { 0x164f_e932 } else { 0x63f2_da17 };
    Some(OrdinaryLandingPose::Request(command))
}

/// One original 32-byte returned row (541190). The fourth float in
/// its second vector is a signed *candidate score*, not the fraction
/// published by 301F34. 301D78 keys the stream by its separate sphere
/// slot and 301E5C reads raw PAT unchanged from byte 6.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundDualContactRow {
    pub(crate) slot: u16,
    pub(crate) normal_q15: [i16; 3],
    pub(crate) surface: u16,
    pub(crate) point_offset: [f32; 3],
    pub(crate) signed_score: f32,
}

#[allow(dead_code)]
impl GroundDualContactRow {
    pub(crate) fn read(raw: [u8; 0x20]) -> Option<Self> {
        let w = |i| u16::from_be_bytes(raw[i..i+2].try_into().unwrap());
        let f = |i| f32::from_be_bytes(raw[i..i+4].try_into().unwrap());
        let row = Self {
            slot: w(14),
            normal_q15: [w(0) as i16, w(2) as i16, w(4) as i16],
            surface: w(6),
            point_offset: [f(16), f(20), f(24)],
            signed_score: f(28),
        };
        (row.slot < 2 && row.point_offset.into_iter().chain([row.signed_score]).all(f32::is_finite))
            .then_some(row)
    }
}

/// Stock 301D38–301E34 selection, bounded to the exact ordinary dual
/// batch's same XYZ request on both slots. Consume authenticated
/// rows already ordered by slot, with a separate winner per slot.
/// An empty returned batch is meaningful only if the caller proved
/// all registrations ran. This does not synthesize narrowphase rows,
/// VMX reciprocal/fraction, or a player-root displacement.
#[allow(dead_code)]
pub(crate) fn select_ground_dual_contact_rows(
    delta: [f32; 3], rows: &[GroundDualContactRow],
) -> Option<[Option<GroundDualContactRow>; 2]> {
    let [x, y, z] = delta;
    let len2 = (x * x + y * y) + z * z;
    if !len2.is_finite() || rows.iter().any(|row|
        row.slot >= 2 || !row.point_offset.into_iter().chain([row.signed_score]).all(f32::is_finite))
        || rows.windows(2).any(|pair| pair[0].slot > pair[1].slot)
    { return None; }
    let mut winners = [None; 2];
    if delta == [0.; 3] { return Some(winners); }
    // No conclusion in the subnormal VMX reciprocal-estimate lane.
    if len2 < f32::MIN_POSITIVE { return None; }
    let mut best = [f32::from_bits(0xba83_126f); 2]; // native signed −.001 initial vector
    for &row in rows {
        let i = usize::from(row.slot);
        if row.signed_score <= best[i] { continue; } // equal retains first native row
        let [nx, ny, nz] = row.normal_q15.map(|lane| f32::from(lane) * (1. / 32768.));
        let dot = (nx*x + ny*y) + nz*z;
        if !dot.is_finite() { return None; }
        if dot < 0. {
            winners[i] = Some(row);
            best[i] = row.signed_score;
        }
    }
    Some(winners)
}

/// Directed model of the original 2DE8F8 response when one ordinary
/// unowned lower-sphere contact stops the batch at zero travel and
/// retries select this very same plane. 2DECC4–2DED6C removes the
/// normal component and keeps the magnitude of the residual; it does
/// not move the start to the edge point. The next query can still
/// select the same contact. This does not perform the original query,
/// arbitrate planes/shape slots, or approximate a miss on a tiny dot.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundOrdinarySinglePlaneSlide {
    request: GroundCollisionMove,
    residual: [f32;3],
    normal: Option<[i16;3]>,
    accepted_zero_hits: u8,
}

#[allow(dead_code)]
impl GroundOrdinarySinglePlaneSlide {
    pub(crate) fn new(request:GroundCollisionMove)->Self {
        Self {request,residual:request.requested_delta,normal:None,accepted_zero_hits:0}
    }

    pub(crate) fn retry(self)->Option<GroundCollisionMove> {
        (self.accepted_zero_hits<5).then_some(GroundCollisionMove {
            requested_delta:self.residual,..self.request
        })
    }

    /// The caller already owns the full original dual-slot reduction
    /// and authenticated adjusted fraction. Neither score nor a host
    /// hit estimate supplies that fraction. Keep this conservative
    /// single-plane, original PAT17 and upward-only response separate
    /// from conflicting contact normals, resolved movement and props.
    pub(crate) fn accept_zero_lower(&mut self,row:GroundDualContactRow,
        adjusted_fraction:f32,world_unowned:bool)->Option<()> {
        if self.retry().is_none() || adjusted_fraction!=0. || !world_unowned
            || row.slot!=0 || row.surface!=0x17 || !row.signed_score.is_finite()
            || row.signed_score<=f32::from_bits(0xba83_126f)
            || row.normal_q15[1]<31129 || self.normal.is_some_and(|n|n!=row.normal_q15)
        {return None;}
        let n=row.normal_q15.map(|v|f32::from(v)/32768.);
        let dot=|a:[f32;3],b:[f32;3]|(a[0]*b[0]+a[1]*b[1])+a[2]*b[2];
        if (dot(n,n)-1.).abs()>0.0001 {return None;}
        let normal_dot=dot(self.residual,n);
        let projected=std::array::from_fn(|i|self.residual[i]-normal_dot*n[i]);
        // Reproduce the scalar lane arithmetic of 2DEC0C–2DEC30 and
        // 2DED08–2DED6C. The PPC CPU witness separately rounds sqrt
        // then reciprocal, with the original one-step fused correction.
        // Do not merge this into normalize() or change the dot order.
        let refined=|square:f32|{
            if !square.is_finite() || square<=f32::MIN_POSITIVE {return None;}
            let seed=1./square.sqrt();
            Some((-(seed*seed)).mul_add(square,1.).mul_add(seed*0.5,seed))
        };
        let old=dot(self.residual,self.residual);
        let direction=refined(dot(projected,projected))?;
        let magnitude=old*refined(old)?;
        let residual=projected.map(|v|(v*direction)*magnitude);
        if !residual.into_iter().all(f32::is_finite) {return None;}
        self.normal=Some(row.normal_q15);
        self.residual=residual;
        self.accepted_zero_hits+=1;
        Some(())
    }

    /// Finish only after every shape in this retry explicitly missed.
    /// Use native lifted-space rounding, including on a rotated retry.
    pub(crate) fn complete_miss(self)->Option<([f32;3],Option<[f32;3]>)> {
        let swept=self.retry()?.after_certified_miss()?;
        Some((swept,self.retained_normal()))
    }

    /// 2DEEA0 compares the pre-increment count with 4. If even the
    /// fifth attempt reports the same zero-travel hit, the accepted
    /// center is unchanged; do not infer movement from residual size.
    pub(crate) fn complete_stalled(self)->Option<([f32;3],Option<[f32;3]>)> {
        if self.accepted_zero_hits!=5 {return None;}
        let lifted=GroundCollisionMove{requested_delta:[0.;3],..self.request}
            .after_certified_miss()?;
        Some((lifted,self.retained_normal()))
    }

    fn retained_normal(self)->Option<[f32;3]> {
        self.normal.map(|n|n.map(|v|f32::from(v)/32768.))
    }
}

/// Prepared world XYZ at 5F44F0, followed by the actual adjusted
/// endpoint fold at 5FFE30..3C and the original 301C48–301D50 length
/// ratio. Preserve the separately rounded destination subtraction;
/// a clip W expressed in metres is not the final fraction.
#[derive(Clone,Copy,Debug,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundOrdinaryPrepared914 {
    pub(crate) unit:[f32;3],
    pub(crate) distance:f32,
    start:[f32;3],
    requested:[f32;3],
}

#[allow(dead_code)]
impl GroundOrdinaryPrepared914 {
    fn dot(a:[f32;3],b:[f32;3])->f32 {
        (a[0]*b[0]+a[1]*b[1])+a[2]*b[2]
    }

    fn inv_sqrt(s:f32)->Option<f32> {
        if !s.is_finite() || s<=f32::MIN_POSITIVE{return None;}
        let seed=1./s.sqrt();
        Some((-(seed*seed)).mul_add(s,1.).mul_add(seed*0.5,seed))
    }

    pub(crate) fn world(start:[f32;3],requested:[f32;3])->Option<Self> {
        if !start.into_iter().chain(requested).all(f32::is_finite){return None;}
        let prepared=std::array::from_fn(|i|(start[i]+requested[i])-start[i]);
        let distance2=Self::dot(prepared,prepared);
        let inv=Self::inv_sqrt(distance2)?;
        Some(Self{unit:prepared.map(|v|v*inv),distance:distance2*inv,start,requested})
    }

    pub(crate) fn reduced_fraction(self,clip_distance:f32)->Option<f32> {
        if !(0.<clip_distance && clip_distance<self.distance){return None;}
        let (_,fraction)=self.clip_and_signed_fraction(clip_distance)?;
        (0.<fraction && fraction<1.).then_some(fraction)
    }

    /// Reproduce 5FFE30 actual adjusted endpoint and 301D50's signed
    /// reduced fraction separately. A genuine full-length accepted
    /// row can measure above one after rounded endpoint subtraction.
    pub(crate) fn clip_and_signed_fraction(self,clip_distance:f32)->Option<([f32;3],f32)> {
        if !(0.<clip_distance && clip_distance<=self.distance){return None;}
        let center:[f32;3]=std::array::from_fn(|i|self.unit[i].mul_add(clip_distance,self.start[i]));
        let clipped=std::array::from_fn(|i|center[i]-self.start[i]);
        let raw2=Self::dot(self.requested,self.requested);
        let clip2=Self::dot(clipped,clipped);
        let raw=raw2*Self::inv_sqrt(raw2)?;
        let adjusted=clip2*Self::inv_sqrt(clip2)?;
        let seed=1./raw;
        let inverse=(-seed).mul_add(raw,1.).mul_add(seed,seed);
        let value=adjusted*inverse;
        (0.<value && value.is_finite()).then_some((center,value))
    }
}

/// Scoped original 2DE168/2DE19C tie and 2DE244/278 recentering in
/// a 786 vertical drop. This is a consumer of *already reduced* live
/// Type-E hits, not a narrowphase, and does not assert a second miss.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundDropZeroRetry {
    initial_root: [f32; 3],
    pub(crate) lower_center: [f32; 3],
    pub(crate) delta: [f32; 3],
}
#[allow(dead_code)]
impl GroundDropZeroRetry {
    pub(crate) fn from_reduced(
        initial_root:[f32;3],
        fractions:[f32;2],
        lower:GroundDualContactRow,
        upper:GroundDualContactRow,
    )->Option<Self>{
        // The retail cross-slot compare is strict lower < upper; at
        // equal zero it uses upper (+204), independent of which row
        // had the greater signed score within its own sphere.
        let incoming=[0.,-0.5,0.];
        if fractions!=[0.;2] || lower.slot!=0 || upper.slot!=1
            || lower.surface!=3 || upper.surface!=3
            || !initial_root.into_iter().all(f32::is_finite)
            || select_ground_dual_contact_rows(incoming,&[lower,upper])?!=[Some(lower),Some(upper)]
        {return None;}
        Self::from_selected(initial_root,upper)
    }

    /// Original 2DE194/19C on the lower zero slot. An independently
    /// reduced upper may miss or have a *positive* time; exact zero
    /// is a tie and cannot use this native lower-contact branch.
    pub(crate) fn from_lower_zero(initial_root:[f32;3],lower:GroundDualContactRow,
        upper_reduced_fraction:f32)->Option<Self>{
        if !(upper_reduced_fraction == -1. || upper_reduced_fraction>0.
            && upper_reduced_fraction.is_finite())
        {return None;}
        Self::from_certified_upper_nonzero(initial_root,lower)
    }

    /// An initially disjoint entire upper shape certifies only that
    /// its reduced time cannot be zero; it is not a full upper miss.
    /// The caller also owns the reduced exact lower slot at zero.
    pub(crate) fn from_certified_upper_nonzero(initial_root:[f32;3],lower:GroundDualContactRow)->Option<Self>{
        if lower.slot!=0 || lower.surface!=3
            || select_ground_dual_contact_rows([0.,-0.5,0.],&[lower])?!=[Some(lower),None]
        {return None;}
        Self::from_selected(initial_root,lower)
    }

    fn from_selected(initial_root:[f32;3],row:GroundDualContactRow)->Option<Self>{
        if !initial_root.into_iter().all(f32::is_finite) {return None;}
        let incoming=[0.,-0.5,0.];
        let n=row.normal_q15.map(|v|f32::from(v)/32768.);
        if (GroundOrdinaryPrepared914::dot(n,n)-1.).abs()>0.0001 {return None;}
        let offset=if row.slot==1{0.75}else{0.};
        let center=[initial_root[0],(initial_root[1]+0.5)+offset,initial_root[2]];
        let contact:[f32;3]=std::array::from_fn(|i|center[i]+row.point_offset[i]);
        let mut lower_center=std::array::from_fn(|i|n[i].mul_add(f32::from_bits(0x3f00_4189),contact[i]));
        lower_center[1]-=offset;
        let along=GroundOrdinaryPrepared914::dot(n,incoming);
        let projected:[f32;3]=std::array::from_fn(|i|incoming[i]-along*n[i]);
        let scale=GroundOrdinaryPrepared914::inv_sqrt(
            GroundOrdinaryPrepared914::dot(projected,projected))?;
        let delta=projected.map(|v|v*scale*0.5);
        if !lower_center.into_iter().chain(delta).all(f32::is_finite)
            || GroundOrdinaryPrepared914::dot(delta,incoming)<=0.
        {return None;}
        Some(Self{initial_root,lower_center,delta})
    }

    /// This local Type-E case has a real second lower status. The
    /// normalized hit fraction advances the clipped center, but the
    /// projected retry starts at the reconstructed physical contact
    /// plus the original .501 skin; neither XYZ is inferred from W.
    #[cfg(test)]
    pub(crate) fn after_second_lower(self,row:GroundDualContactRow,fraction:f32,
        actual_clipped_center:[f32;3])->Option<Self>{
        if row.slot!=0 || row.surface!=3 || !(0.<fraction && fraction<1.)
            || select_ground_dual_contact_rows(self.delta,&[row])?!=[Some(row),None]
        {return None;}
        let n=row.normal_q15.map(|v|f32::from(v)/32768.);
        let dot=GroundOrdinaryPrepared914::dot;
        if (dot(n,n)-1.).abs()>0.0001 {return None;}
        let estimated:[f32;3]=std::array::from_fn(|i|self.delta[i].mul_add(fraction,self.lower_center[i]));
        if !actual_clipped_center.into_iter().zip(estimated).all(|(have,want)|
            have.is_finite() && (have-want).abs()<0.00002) {return None;}
        let row_contact:[f32;3]=std::array::from_fn(|i|actual_clipped_center[i]+row.point_offset[i]);
        let lower_center=std::array::from_fn(|i|
            n[i].mul_add(f32::from_bits(0x3f00_4189),row_contact[i]));
        let rem=self.delta.map(|v|v*(1.-fraction));
        let along=dot(rem,n);
        let proj:[f32;3]=std::array::from_fn(|i|rem[i]-along*n[i]);
        let inv=GroundOrdinaryPrepared914::inv_sqrt(dot(proj,proj))?;
        let size2=dot(rem,rem);
        let magnitude=size2*GroundOrdinaryPrepared914::inv_sqrt(size2)?;
        let delta=proj.map(|v|v*inv*magnitude);
        if !lower_center.into_iter().chain(delta).all(f32::is_finite)
            || dot(delta,self.delta)<=0. {return None;}
        Some(Self{lower_center,delta,..self})
    }

    /// 2DEDD4 uses the untouched TOC 798108=1e-4 *remaining length*
    /// (not hit fraction) before 2DF0A8 returns the advanced center.
    /// Only after an actual qualifying row; even a real result slightly
    /// over 1 must not be converted to an invented miss or clamp.
    #[cfg(test)]
    pub(crate) fn finish_on_tiny_third_lower(self,row:GroundDualContactRow,fraction:f32)
        ->Option<[f32;3]>
    {
        if row.slot!=0 || row.surface!=3 || !fraction.is_finite() || fraction<0.
            || select_ground_dual_contact_rows(self.delta,&[row])?!=[Some(row),None]
        {return None;}
        let remaining=self.delta.map(|v|v*(1.-fraction));
        if GroundOrdinaryPrepared914::dot(remaining,remaining).sqrt()
            >=f32::from_bits(0x38d1_b717) {return None;}
        let mut reached:[f32;3]=std::array::from_fn(|i|self.delta[i].mul_add(fraction,self.lower_center[i]));
        reached[1]-=0.5;
        Some(std::array::from_fn(|i|reached[i]-self.initial_root[i]))
    }

    /// Only a proven double miss of the new request owns these final
    /// XYZ. Do not apply this drop to the frame's already-written root;
    /// this vector feeds only the original 2E0364 support-length vote.
    pub(crate) fn after_certified_double_miss(self)->[f32;3] {
        let mut reached:[f32;3]=std::array::from_fn(|i|self.lower_center[i]+self.delta[i]);
        reached[1]-=0.5;
        std::array::from_fn(|i|reached[i]-self.initial_root[i])
    }
}

/// Zero-fraction 2DE8F8 arm using an already decoded and owner-bound
/// picked row. If the contact skin point is not closer than .5, the
/// original keeps the unadvanced center rather than rebasing it.
#[derive(Clone,Copy,Debug,PartialEq)]
#[cfg(test)]
pub(crate) enum GroundUnadvancedDrop {
    Retry([f32;3]),
    Terminal{retained_normal:[i16;3]},
}

#[cfg(test)]
pub(crate) fn ground_unadvanced_zero_drop(
    start:[f32;3], incoming:[f32;3], original_unit:[f32;3],
    fraction:f32, row:GroundDualContactRow,
)->Option<GroundUnadvancedDrop> {
    let dot=GroundOrdinaryPrepared914::dot;
    if fraction!=0. || row.surface!=3 || row.slot!=0
        || !start.into_iter().chain(incoming).chain(original_unit).all(f32::is_finite)
        || select_ground_dual_contact_rows(incoming,&[row])?!=[Some(row),None]
        || (dot(original_unit,original_unit)-1.).abs()>0.0001
    {return None;}
    let n=row.normal_q15.map(|v|f32::from(v)/32768.);
    if (dot(n,n)-1.).abs()>0.0001 {return None;}
    let projection=dot(n,incoming);
    let remain:[f32;3]=std::array::from_fn(|i|incoming[i]-n[i]*projection);
    let inverse=GroundOrdinaryPrepared914::inv_sqrt(dot(remain,remain))?;
    let length=f32::sqrt(dot(incoming,incoming));
    let outgoing=remain.map(|lane|(lane*inverse)*length);
    let epsilon=f32::from_bits(0x38d1_b717);
    if length<epsilon || dot(outgoing,original_unit)<=0. {
        return Some(GroundUnadvancedDrop::Terminal{retained_normal:row.normal_q15});
    }
    // The PPU uses the actual unclipped sphere center and reconstructs
    // the world contact relative to it before applying raw .501.
    let skin_deviation=std::array::from_fn(|i|
        n[i].mul_add(f32::from_bits(0x3f00_4189),start[i]+row.point_offset[i])-start[i]);
    if dot(skin_deviation,skin_deviation)<0.25 {return None;}
    Some(GroundUnadvancedDrop::Retry(outgoing))
}

#[cfg(test)]
#[test]
fn uc1_east_786_zero_world_can_keep_unadvanced_center_then_exit_on_direction() {
    let center=[-78.0356979370,0.4443993568,-11.6563758850];
    let row=GroundDualContactRow{slot:0,surface:3,normal_q15:[-8634,31318,-4284],
        point_offset:[0.00004363833,-0.00015828598,0.00002165550],signed_score:0.4998343885};
    let alternate=GroundDualContactRow{slot:0,surface:3,normal_q15:[23966,21148,-7216],
        point_offset:[-0.000267451687,-0.000235998144,0.0000805331],signed_score:0.4996343255};
    let incoming=[0.,-0.5,0.];
    let down=[0.,-1.,0.];
    let Some(GroundUnadvancedDrop::Retry(first))=
        ground_unadvanced_zero_drop(center,incoming,down,0.,row)else{panic!("first original zero should not rebase");};
    assert_eq!(first.map(f32::to_bits),[0xbedb_2c2f,0xbe16_a3eb,0xbe59_7f48]);
    let Some(GroundUnadvancedDrop::Retry(second))=
        ground_unadvanced_zero_drop(center,first,down,0.,row)else{panic!("second original zero should not rebase");};
    assert_eq!(second.map(f32::to_bits),[0xbedb_2d8b,0xbe16_9a0a,0xbe59_80a1]);
    assert_eq!(select_ground_dual_contact_rows(second,&[row,alternate]),Some([Some(alternate),None]));
    assert_eq!(ground_unadvanced_zero_drop(center,second,down,0.,alternate),
        Some(GroundUnadvancedDrop::Terminal{retained_normal:alternate.normal_q15}));
    assert!(ground_unadvanced_zero_drop(center,second,down,0.,row).is_none());
    assert!(ground_unadvanced_zero_drop(center,incoming,down,0.01,row).is_none());
    assert!(ground_unadvanced_zero_drop(center,incoming,down,0.,GroundDualContactRow{
        point_offset:[0.026,-0.095,0.013],..row}).is_none());
    let mut state=GroundSupportState::native_birth(false);
    assert_eq!(state.accept_primary(None),Some(incoming));
    assert!(state.accept_world_normal(alternate.normal_q15.map(|lane|f32::from(lane)/32768.),3));
    assert!(state.accept_drop([0.;3]));
    assert!(state.supported && state.normal()[1]>0.6);
}

#[cfg(test)]
#[test]
fn uc1_east_786_dual_zero_fraction_uses_the_upper_contact_before_the_retry() {
    // Original BCAS20024 Type-E and 3019A0 receipt from the East +15
    // trajectory frame. Positive signed scores are not fractions.
    let row=|slot,normal_q15,point_offset,signed_score| GroundDualContactRow{
        slot,normal_q15,point_offset,signed_score,surface:3,
    };
    let root=[-78.4847259521,-0.7250891924,-11.6563758850];
    let lower=row(0,[-31615,6971,5060],[0.28577083349,-0.06301759183,-0.04573800787],0.20381063);
    let upper=row(1,[-31475,8587,3046],[0.43437936902,-0.11851347238,-0.04204435274],0.047784805);
    assert!(lower.signed_score>upper.signed_score);
    let native_retry=GroundDropZeroRetry::from_reduced(root,[0.;2],lower,upper).unwrap();
    assert_eq!(native_retry.lower_center,[-78.53157806396484,-0.21231341361999512,-11.651849746704102]);
    let requested=[-0.13041482866,-0.48252743483,0.01262092218];
    assert!(glam::Vec3::from_array(native_retry.delta).abs_diff_eq(requested.into(),0.0000001));
    let accepted=native_retry.after_certified_double_miss();
    let mut support=GroundSupportState::native_birth(false);
    assert_eq!(support.accept_primary(None),Some([0.,-0.5,0.]));
    assert!(support.accept_drop(accepted));
    assert!(!support.supported);
    assert!(glam::Vec3::from_array(accepted).abs_diff_eq(
        [-0.17726898194,-0.46975171566,0.01714706421].into(),0.000001));
    // An unequal native fraction or incomplete slot belongs to other
    // routes; neither distance score nor stale PAT grants this cut.
    assert!(GroundDropZeroRetry::from_reduced(root,[0.,0.01],lower,upper).is_none());
    assert!(GroundDropZeroRetry::from_reduced(root,[0.,-1.],lower,upper).is_none());
    assert!(GroundDropZeroRetry::from_reduced(root,[0.;2],lower,
        GroundDualContactRow{surface:4,..upper}).is_none());
}

#[test]
fn uc1_east_786_late_lower_zero_is_not_an_upper_zero_tie() {
    // Mounted original Type-E job + 3019A0 / real 2DE8F8 at +53.
    let root=[-78.2003402709961,-0.30107972025871277,-11.656375885009766];
    let row=GroundDualContactRow{slot:0,normal_q15:[-32152,5744,-2643],surface:3,
        point_offset:[0.09505030512809753,-0.016982072964310646,0.007814232259988785],
        signed_score:0.40312889218330383};
    let next=GroundDropZeroRetry::from_lower_zero(root,row,f32::from_bits(0x3d6c_de9f)).unwrap();
    assert_eq!(next.lower_center,[-78.59687805175781,0.26975998282432556,-11.688971519470215]);
    assert!(glam::Vec3::from_array(next.delta).abs_diff_eq(
        [-0.08735137432813644,-0.4922582507133484,-0.007180569693446159].into(),0.0000001));
    assert_eq!(Some(next),GroundDropZeroRetry::from_lower_zero(root,row,-1.));
    assert!(GroundDropZeroRetry::from_lower_zero(root,row,0.).is_none());
    assert!(GroundDropZeroRetry::from_lower_zero(root,row,f32::NAN).is_none());
    // The original second lower retry hits finite raw face 3155;
    // the third has a real fraction slightly over one with tiny
    // remainder. Neither can be reclassified as a no-hit sentinel.
    let other=GroundDualContactRow{slot:0,normal_q15:[-31615,6971,5060],surface:3,
        point_offset:[0.4824109673500061,-0.10638026148080826,-0.07721053063869476],
        signed_score:1.430511474609375e-06};
    let again=next.after_second_lower(other,f32::from_bits(0x3e5c_98f3),
        [-78.61569213867188,0.1637134999036789,-11.690518379211426]).unwrap();
    assert!(glam::Vec3::from_array(again.lower_center).abs_diff_eq(
        [-78.61664581298828,0.1639149934053421,-11.690364837646484].into(),0.000001));
    assert!(glam::Vec3::from_array(again.delta).abs_diff_eq(
        [-0.08492743223905563,-0.38297101855278015,-0.003025270299986005].into(),0.0000001));
    let third=GroundDualContactRow{signed_score:-0.0009797215461730957,
        point_offset:[0.48335763812065125,-0.10658901929855347,-0.0773620456457138],..other};
    assert!(again.finish_on_tiny_third_lower(third,-1.).is_none());
    assert!(again.finish_on_tiny_third_lower(third,0.98).is_none());
    let settled=again.finish_on_tiny_third_lower(third,f32::from_bits(0x3f80_000e)).unwrap();
    assert!(glam::Vec3::from_array(settled).abs_diff_eq(
        [-0.5012359619140625,-0.4179769456386566,-0.037014007568359375].into(),0.000001));
}

/// A positive-time lower-shape contact on the ordinary PAT17 retry
/// branch of 2DE8F8. This operates *after* the original query has reduced
/// and validated its contact. The score, bind geometry and Y support are
/// not contact-time inputs. It neither launches the second query nor
/// publishes motion. Ownership is checked by the eventual caller.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundOrdinaryPositiveLowerRetry {
    pub(crate) lifted_center: [f32; 4],
    pub(crate) residual: [f32; 4],
}

#[allow(dead_code)]
impl GroundOrdinaryPositiveLowerRetry {
    pub(crate) fn from_reduced(
        lifted_center: [f32; 4],
        requested: [f32; 4],
        row: GroundDualContactRow,
        adjusted_fraction: f32,
    ) -> Option<Self> {
        if row.slot != 0 || row.surface != 0x17
            || !(0. < adjusted_fraction && adjusted_fraction < 1.)
            || !lifted_center.into_iter().chain(requested).all(f32::is_finite)
        {
            return None;
        }
        let delta = [requested[0], requested[1], requested[2]];
        if select_ground_dual_contact_rows(delta, &[row])? != [Some(row), None] {
            return None;
        }
        Self::from_owned_plate_corner(lifted_center,requested,row.normal_q15,adjusted_fraction)
    }

    /// Exact admitted plate corner can supply the opposing normal
    /// without inventing a signed contact score. This receiver still
    /// does not qualify the original shape or arbitrate other owners.
    pub(crate) fn from_owned_plate_corner(
        lifted_center:[f32;4],
        requested:[f32;4],
        normal_q15:[i16;3],
        adjusted_fraction:f32,
    )->Option<Self> {
        if !(0.<adjusted_fraction && adjusted_fraction<1.)
            || !lifted_center.into_iter().chain(requested).all(f32::is_finite)
        {return None;}
        let n = normal_q15.map(|lane| f32::from(lane) / 32768.);
        let normal = [n[0], n[1], n[2], n[2]];
        let dot = |a: [f32; 4], b: [f32; 4]| (a[0]*b[0]+a[1]*b[1])+a[2]*b[2];
        if dot(normal,requested)>=0. {return None;}
        if (dot(normal, normal)-1.).abs() > 0.0001 {
            return None;
        }

        // The first mix (2DEBE0/BF4) separates remaining magnitude from
        // the lifted center. Advancing by fraction is fused in the
        // original lanes; projecting the residual is not fused.
        let retained = requested.map(|v| v * (1. - adjusted_fraction));
        let center = std::array::from_fn(|i| requested[i].mul_add(adjusted_fraction,lifted_center[i]));
        let along = dot(retained, normal);
        let projected = std::array::from_fn(|i| retained[i] - along*normal[i]);
        let cpu_refine = |sq: f32| {
            if !sq.is_finite() || sq <= f32::MIN_POSITIVE { return None; }
            let seed = 1. / sq.sqrt();
            Some((-(seed*seed)).mul_add(sq,1.).mul_add(seed*0.5,seed))
        };
        let length2 = dot(retained, retained);
        let len = length2 * cpu_refine(length2)?;
        let inv = cpu_refine(dot(projected, projected))?;
        let residual = projected.map(|v| (v*inv)*len);
        // This receipt only witnesses the forward re-query arm of
        // 2DEDDC–2DEE14, not the opposing-angle/owner fallback.
        if dot(residual, requested) <= 0.
            || !center.into_iter().chain(residual).all(f32::is_finite)
        {
            return None;
        }
        Some(Self { lifted_center:center, residual })
    }
}

/// A native move asks the sweep for a displacement from a world-space
/// contact root. It never turns a mesh/animation root sample into a
/// movement destination, or accepts a receipt for a replaced body.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundCollisionMove {
    owner:(u32,u64),
    pub(crate) origin:[f32;3],
    pub(crate) requested_delta:[f32;3],
}

#[allow(dead_code)]
impl GroundCollisionMove {
    /// 2E0ABC's r10=0 selects 914 at 2DEAF8. Its ordinary
    /// 2DE30C query writes radius .5 into the start vector's W
    /// at 300CE0. The separate support query uses filter 786 with
    /// its own history-sensitive envelope. Do not change shared geometry.
    pub(crate) const WORLD_MOTION:GroundCollisionProbe=GroundCollisionProbe{
        query_word:914,
        // 2DEB18/2DEB2C stores descriptor +8 = 1024 after the
        // 786/914 operation choice; 2DEB34 writes +4 = 0.
        surface_mask:0x0400,surface_expected:0,
        radius:0.5,tolerance:0.001,
    };
    /// 2E00D8 reads the previous support byte +134. Both paths start
    /// +.35 above the resolved body contact root; a previous support
    /// shortens the drop from .7 to .4 and changes sphere radius .05
    /// to .1. 2E01E4/2E0458 call the same filter 786 with zero margin.
    pub(crate) fn support_at(contact_root:[f32;3], had_support:bool)->Option<GroundCollisionSupportQuery> {
        let origin=[contact_root[0],contact_root[1]+0.35,contact_root[2]];
        origin.into_iter().all(f32::is_finite).then_some(GroundCollisionSupportQuery {
            // Both native creation sites zero +4/+8 independently
            // (2E01DC..E0 and 2E0450..54), despite shared operation
            // 786 with the alternate *movement* branch.
            probe:GroundCollisionProbe{query_word:786,surface_mask:0,surface_expected:0,
                radius:if had_support{0.1}else{0.05},tolerance:0.},
            origin,delta:[0.,if had_support{-0.4}else{-0.7},0.],
        })
    }

    /// 2E0D40 scales +16 velocity by the native clock. 2E0A60..2E0ABC
    /// resolves the real world record, adds PlayerCollision +112 to
    /// the translation, and calls world sweep 2DE8F8 in this frame.
    pub(crate) fn from_velocity(body:GroundCollisionBody, velocity:[f32;3], dt:f32)->Option<Self> {
        // A mounted current actor's first binding incarnation is
        // zero. It is not the nonzero GRAF instance epoch; null is
        // the body handle itself. Reacquisition still checks both.
        if body.id==0 || dt<0. || !dt.is_finite() {return None;}
        let origin=std::array::from_fn(|i|body.registered_position[i]+body.contact_offset[i]);
        let requested_delta=velocity.map(|axis|axis*dt);
        body.registered_position.into_iter().chain(body.contact_offset).chain(origin)
            .chain(requested_delta).all(f32::is_finite).then_some(Self {
                owner:(body.id,body.generation),origin,requested_delta,
            })
    }

    /// 2DE9EC/FC forms (0,.5,0,0); 2DEA70 adds it once to
    /// the contact origin in v2. 2DEB08/10 passes the lifted sphere
    /// center and the original delta separately to the 914 query.
    /// The native body/contact origin must not be overwritten with this.
    pub(crate) fn initial_world_shape(self) -> Option<GroundCollisionWorldSweep> {
        let [x,y,z]=self.origin;
        let sphere_center=[x,y+0.5,z];
        sphere_center.into_iter().chain(self.requested_delta).all(f32::is_finite)
            .then_some(GroundCollisionWorldSweep { probe:Self::WORLD_MOTION,
                sphere_center,delta:self.requested_delta })
    }

    /// 2DE000/18 tests the live global 10617200; 2DE0E8/F0
    /// tests the current PlayerCollision +133. Either byte selects
    /// 2DE30C single-shape. When both are zero, 2DE0FC..2DE164
    /// passes two same-margin .5 spheres to 3019A0, upper center
    /// exactly .75m above the first. The binding must not infer either
    /// selector byte from an animation or from an approximate mode.
    pub(crate) fn world_shapes(self, body: GroundCollisionBody, global: u8, owner: u8)
        -> Option<GroundCollisionShapeBatch>
    {
        // Shape ingress is still the exact original registration
        // snapshot. A changed position of the same live owner is
        // admitted by the later result/support receivers, not here.
        if self.resolved_contact(body,[0.;3])? != self.origin { return None; }
        let a = self.initial_world_shape()?;
        if global != 0 || owner != 0 {
            return Some(GroundCollisionShapeBatch::Single(a));
        }
        let mut b = a;
        b.sphere_center[1] += 0.75;
        b.sphere_center[1].is_finite().then_some(GroundCollisionShapeBatch::Dual([a,b]))
    }

    /// 2E0280..2E02CC re-resolves the still-registered +80 body
    /// and its +112 contact offset before r10=1 at 2E02D0. The
    /// primary received the unclamped post-world result, but the
    /// secondary intentionally does not use it. This does not move
    /// the registered root; it only supplies support/normal inputs.
    pub(crate) fn support_drop_pair(self, body:GroundCollisionBody,
        global:u8,owner:u8)->Option<[GroundCollisionWorldSweep;2]> {
        if global!=0 || owner!=0 {return None;}
        let [x,y,z]=self.resolved_contact(body,[0.;3])?;
        if [x,y,z]!=self.origin {return None;}
        let a=GroundCollisionWorldSweep{
            probe:GroundCollisionProbe{query_word:786,..Self::WORLD_MOTION},
            sphere_center:[x,y+0.5,z],delta:[0.,-0.5,0.],
        };
        let b=GroundCollisionWorldSweep{sphere_center:[x,a.sphere_center[1]+0.75,z],..a};
        b.sphere_center[1].is_finite().then_some([a,b])
    }

    /// 2DF0E4/114/118 no-hit write order. The world receiver subtracts
    /// the .5 lift and the separately retained initial contact origin
    /// from the lifted requested endpoint. Do not return the raw request:
    /// the native f32 roundings affect a subsequent support sample.
    /// This is arithmetic, not a collision-admission receipt.
    pub(crate) fn after_certified_miss(self)->Option<[f32;3]> {
        let shape=self.initial_world_shape()?;
        let lift=[0.,0.5,0.];
        let delta=std::array::from_fn(|i|
            ((shape.sphere_center[i]+shape.delta[i])-lift[i])-self.origin[i]);
        delta.into_iter().all(f32::is_finite).then_some(delta)
    }

    fn resolved_contact(self, body: GroundCollisionBody, swept: [f32; 3]) -> Option<[f32; 3]> {
        if self.owner != (body.id, body.generation) { return None; }
        // The live weak object is resolved again after the sweep. The
        // retained request origin is not a substitute for that record.
        let point = std::array::from_fn(|i| (body.registered_position[i] + body.contact_offset[i]) + swept[i]);
        point.into_iter().all(f32::is_finite).then_some(point)
    }

    /// 2E0AE0..2E0B30 reads the current registration and +112 offset
    /// *after* the world sweep, then adds the accepted delta in v31.
    /// The support receiver reads +134 and adds its own .35 lift. Do
    /// not pass the requested delta, generic floor height, or posed root.
    pub(crate) fn support_after_sweep(self, body: GroundCollisionBody, swept: [f32; 3],
        had_support: bool) -> Option<GroundCollisionSupportQuery>
    {
        Self::support_at(self.resolved_contact(body, swept)?, had_support)
    }

    /// 2E0B60..2E0BC8 reads the current registered body again,
    /// including any changes made by the support operation. 2DE8B0
    /// converts the result back from contact root to body translation.
    pub(crate) fn finish(self, refreshed: GroundCollisionBody, swept: [f32; 3]) -> Option<[f32; 3]> {
        let contact = self.resolved_contact(refreshed, swept)?;
        let landed = std::array::from_fn(|i| contact[i] - refreshed.contact_offset[i]);
        landed.into_iter().all(f32::is_finite).then_some(landed)
    }
}

/// Native base-node group 0 identity and constructor packet. The clip
/// pointer at +72 is not a float blend word; separate it from the graph's
/// numeric ports. All ordinary nonzero inputs must subsequently come
/// from their actual controller writers, not from these birth defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundMoveControlBirth {
    pub(crate) words: [f32;16],
    pub(crate) walk_clip: &'static str,
    pub(crate) entry_fence: GroundEntryFence,
}

impl GroundMoveControlBirth {
    fn read(file:&PlayerGraph<'_>) -> Result<Self> {
        let at=file.export("*player-base*")?;
        let nodes=file.ptr(at+8)?;
        let row=nodes+24;
        let constants=file.ptr(at+16)?;
        let route_word=file.word(at+4)?;
        let count=route_word as u16 as usize;
        ensure!(file.name(at+0x18)?=="*player-base*" && file.word(at)?==39
            && route_word>>16==0 && count<=512
            && file.word(row)?==0x0a06_cc88 && file.name(row+8)?=="*move-ctrl*"
            && file.word(row+12)?==sid("*move-ctrl*"),
            "UC1 base move-ctrl registration not admitted");
        // This installed base does not replace any of the native
        // 281FA0..2820AC constructor ports through graph constants.
        for i in 0..count {
            ensure!(file.word(constants+i*8)?>>16!=1,
                "UC1 base move-ctrl has authored initial overrides");
        }
        let mut words=[0.;16];
        words[4]=1.;
        Ok(Self {words,walk_clip:"bindpose-anim",entry_fence:GroundEntryFence::default()})
    }

    /// The actual Ground activation or a verified live mode writer,
    /// never just a script changing its requested gait.
    #[allow(dead_code)]
    pub(crate) fn apply_gait(&mut self, change:GroundGaitChange) {
        self.walk_clip=change.move_ctrl_48;
        self.words[15]=f32::from_bits(change.move_ctrl_4c);
    }
}

/// Original retail state graph's physical adjacency order. An explicit
/// GoRun queues a logical request (36CCF8/36E98C) and leaves the direct
/// successor empty; 383A88 resolves that request through graph search.
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct GroundRoutes {
    records: Vec<(u32,u32,Vec<(usize,u16)>)>,
}

#[allow(dead_code)]
impl GroundRoutes {
    fn read(file:&PlayerGraph<'_>) -> Result<Self> {
        let records=file.ptr(0x14)?;
        let count=file.word(records+4)? as usize;
        ensure!((1..=2048).contains(&count) && records+8+count*24<=file.end,
            "bad UC1 ground route graph span");
        let mut rows=Vec::with_capacity(count);
        let mut names=HashSet::new();
        for i in 0..count {
            let row=records+8+i*24;
            let id=file.word(row)?;
            let logical=file.word(row+4)?;
            let n=file.word(row+8)? as usize;
            ensure!(names.insert(id) && n<=32,"invalid UC1 route vertex");
            let mut edges=Vec::with_capacity(n);
            if n>0 {
                let edges_at=file.ptr(row+16)?;
                ensure!(edges_at+n*4<=file.end,"bad UC1 adjacency span");
                for j in 0..n {
                    let value=file.word(edges_at+j*4)?;
                    let destination=(value>>16) as usize;
                    let cost=value as u16;
                    ensure!(destination<count && cost>0 && cost<=i16::MAX as u16,"bad UC1 route edge");
                    edges.push((destination,cost));
                }
            }
            rows.push((id,logical,edges));
        }
        Ok(Self {records:rows})
    }

    /// Resolves only a unique logical goal and receives live promoted
    /// initial neighbors from the actual graph. 37A538..37A598 substitutes
    /// the signed integer edge weight with 0.1 for the preferred first
    /// hops. Equal costs keep the older parent and the minimum scan uses
    /// a strict comparison; swapping the last entry over a popped slot
    /// matters for the subsequent equal-cost order.
    pub(crate) fn successor(&self, start:u32, logical_goal:u32, preferred:&[u32]) -> Option<u32> {
        let start=self.records.iter().position(|r|r.0==start)?;
        let mut goals=self.records.iter().enumerate().filter(|(_,r)|r.1==logical_goal);
        let (goal,_)=goals.next()?;
        if goals.next().is_some() || goal==start {return None;}
        let mut todo=vec![start];
        let mut costs=vec![f32::INFINITY;self.records.len()];
        let mut parent=vec![None;self.records.len()];
        let mut closed=vec![false;self.records.len()];
        costs[start]=0.;
        while !todo.is_empty() {
            let mut best=0;
            for i in 1..todo.len() {
                if costs[todo[i]]<costs[todo[best]] {best=i;}
            }
            let current=todo.swap_remove(best);
            if current==goal {
                let mut step=goal;
                while let Some(from)=parent[step] {
                    if from==start {return Some(self.records[step].0);}
                    step=from;
                }
                return None;
            }
            closed[current]=true;
            for &(next,weight) in &self.records[current].2 {
                if closed[next] {continue;}
                let weight=if current==start && preferred.contains(&self.records[next].0) {
                    f32::from_bits(0x3dcc_cccd)
                }else{f32::from(weight)};
                let cost=costs[current]+weight;
                if cost<costs[next] {
                    if !costs[next].is_finite(){todo.push(next);}
                    costs[next]=cost;
                    parent[next]=Some(current);
                }
            }
        }
        None
    }
}

/// Retain the installed UC1 graph, not just its clip residency names.
/// A single successfully validated graph supplies both the selected state
/// and bank names. A failed topology cannot acquire a ground-pose owner.
#[derive(Debug)]
pub(crate) struct OrdinaryGroundGraphs {
    pub(crate) run: RunTopology,
    pub(crate) exits: GroundExitTopology,
    pub(crate) short_brake: Option<GroundShortBrakeTopology>,
    #[allow(dead_code)]
    pub(crate) move_control_birth: GroundMoveControlBirth,
    #[allow(dead_code)]
    pub(crate) routes: GroundRoutes,
    entry: [IdleRunTopology; 4],
    turn: Option<[GroundIdleTurnTopology;4]>,
    turn_routes: Option<[GroundIdleTurnRoutes;4]>,
    mirror_birth: Option<GroundMirrorBirth>,
    #[cfg(test)]
    mirror_short_route_wires_closed: bool,
    idle_to_entry: [GroundHandoff;4],
}

impl OrdinaryGroundGraphs {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        use IdleRunDirection::*;
        let file=PlayerGraph::read(bytes)?;
        let idle=file.state("*idle*","idle")?;
        let nodes=file.ptr(idle+8)?;
        let wires=file.ptr(idle+12)?;
        let constants=file.ptr(idle+16)?;
        let args=file.ptr(idle+20)?;
        let decode=|row,direction:IdleRunDirection,label:&str|->Result<GroundHandoff>{
            let n=nodes+row*24;
            ensure!(file.word(n)?==0x82eb_1db2 && file.name(n+8)?==label,
                "invalid UC1 neutral entry candidate {label}");
            let counts=file.word(idle+4)?;
            for i in 0..(counts>>16) as usize {
                let wire=wires+i*12;
                ensure!((file.word(wire)?&0xffff) as usize!=row,
                    "UC1 neutral entry acquires a live input route");
            }
            for i in 0..(counts&0xffff) as usize {
                ensure!((file.word(constants+i*8)?>>16) as usize!=row,
                    "UC1 neutral entry overrides its original default input");
            }
            let initializer=args+4*(file.word(n+16)?>>16) as usize;
            let handoff=GroundHandoff::read(&file,initializer)?;
            ensure!(handoff.target_selector==direction.internal_selector()
                && handoff.flags==0 && handoff.candidate(0.)==Some(handoff.target_selector),
                "UC1 neutral entry target may not run autonomously");
            Ok(handoff)
        };
        Ok(Self {
            run: RunTopology::read(bytes)?,
            exits: GroundExitTopology::read(bytes)?,
            // A changed optional short state cannot remove the already
            // proven regular path or fallback on another retail profile.
            short_brake: GroundShortBrakeTopology::read(bytes).ok(),
            // Verify the whole original quartet together; a changed
            // optional turn must not suppress the working idle/run/stop.
            turn: [FrontLeft,FrontRight,BackLeft,BackRight].map(|dir|
                GroundIdleTurnTopology::read_file(&file,dir)
            ).into_iter().collect::<Result<Vec<_>>>().ok().and_then(|states|states.try_into().ok()),
            turn_routes: [FrontLeft,FrontRight,BackLeft,BackRight].map(|dir|
                GroundIdleTurnRoutes::read(&file,dir)
            ).into_iter().collect::<Result<Vec<_>>>().ok().and_then(|states|states.try_into().ok()),
            mirror_birth: GroundMirrorBirth::read(&file).ok(),
            #[cfg(test)]
            mirror_short_route_wires_closed: ["*player-base*","*idle*","*idle-run-fl*",
                "*idle-run-fr*","*idle-run-bl*","*idle-run-br*","*run-idle-short*"].into_iter().all(|name|
                (||->Result<bool>{
                    let state=file.export(name)?;
                    let count=file.word(state+4)?>>16;
                    if count==0 {return Ok(name=="*player-base*");}
                    let wires=file.ptr(state+12)?;
                    let mut outgoing=0;
                    for i in 0..count as usize {
                        let row=wires+i*12;
                        let wire=PlayerWire::read([file.word(row)?,file.word(row+4)?,file.word(row+8)?]);
                        if wire.destination.0==0 && wire.destination.1==4 {return Ok(false);}
                        if wire.source.0==0 && wire.source.1==4 {outgoing+=1;}
                    }
                    Ok(outgoing==if name=="*idle*"{3}else{1})
                })().unwrap_or(false)),
            move_control_birth: GroundMoveControlBirth::read(&file)?,
            routes:GroundRoutes::read(&file)?,
            idle_to_entry:[
                decode(6,FrontLeft,"->idle-run-fl")?,decode(5,FrontRight,"->idle-run-fr")?,
                decode(7,BackLeft,"->idle-run-bl")?,decode(8,BackRight,"->idle-run-br")?,
            ],
            entry: [
                IdleRunTopology::read(bytes, FrontLeft)?,
                IdleRunTopology::read(bytes, FrontRight)?,
                IdleRunTopology::read(bytes, BackLeft)?,
                IdleRunTopology::read(bytes, BackRight)?,
            ],
        })
    }

    #[allow(dead_code)]
    pub(crate) fn entry(&self, direction: IdleRunDirection) -> &IdleRunTopology {
        use IdleRunDirection::*;
        &self.entry[match direction { FrontLeft => 0, FrontRight => 1, BackLeft => 2, BackRight => 3 }]
    }

    /// Only useful at the exact same original component's initial
    /// construction. Callers must separately retain live mirror writes.
    #[allow(dead_code)]
    pub(crate) fn initial_mirror_word(&self) -> Option<u32> {
        self.mirror_birth.map(GroundMirrorBirth::initial_word)
    }

    /// Initial parity of this mounted original graph family only; its
    /// route data cannot write mirror by itself. The caller still has
    /// to exclude native procedures and all other live graph owners.
    #[cfg(test)]
    pub(crate) fn initial_short_route_mirror(&self)->Option<u32> {
        self.mirror_short_route_wires_closed.then(||self.initial_mirror_word()).flatten()
    }

    /// Resolve the current directional receiver's early release. The
    /// longitudinal/lateral dots come from the same real actor frame,
    /// and the last accepted desired axis, not from camera yaw or the
    /// physical stick after release. No pose or body is written here.
    #[allow(dead_code)]
    pub(crate) fn directional_turn(&self, entry: IdleRunRequest, owner: GroundGraphOwner,
        phase: GroundLeafPhase, desired: [f32;3], actor_rotation: [f32;4], mirror_word: u32)
        -> Option<(GroundIdleTurnRequest,GroundGraphOwner,GroundTransitionPhase)>
    {
        let rotation=glam::Quat::from_array(actor_rotation);
        let target=glam::Vec3::from_array(desired);
        if !rotation.is_normalized() || !rotation.is_finite()
            || !GroundTurnFacing::is_planar_unit(target) || mirror_word>1
            || entry.direction.internal_selector()!=owner.selector
            || entry.state!=entry.direction.id().2
        {return None;}
        let forward=rotation*glam::Vec3::Z;
        let right=rotation*glam::Vec3::X;
        // Identical actor-local bases to 28C7C8; quantization in the
        // separately authenticated planar actor can put a dot only a
        // rounding ulp outside [-1,1].
        let ahead=forward.dot(target).clamp(-1.,1.);
        let side=right.dot(target).clamp(-1.,1.);
        let routes=self.turn_routes.as_ref()?.iter().find(|r|r.source==entry.direction)?;
        routes.request(owner,phase,ahead,side,mirror_word)
    }

    /// Proof of a graph offer from the installed *idle* instance. The
    /// direct GoRun leaves the turn-factor word unchanged, whereas the
    /// directional queue state supplies the actual controller-dot write.
    /// There is no root advancement or pose submission at this boundary.
    #[allow(dead_code)]
    pub(crate) fn initial_run_offer(&self, active:GroundGraphOwner, kick:GroundRunKick,
        directional:Option<IdleRunRequest>, live_move_ctrl_2c:f32)
        -> Option<(IdleRunRequest, GroundTransitionPhase)>
    {
        if active.selector!=sid("*idle*") {return None;}
        let admitted=self.idle_to_entry.each_ref().map(|h|h.target_selector);
        let request=match kick {
            GroundRunKick::KeepPending=>return None,
            GroundRunKick::DirectionalIdleRun=>directional?,
            GroundRunKick::RetireAndRequestRun=>{
                let selector=self.routes.successor(active.selector,sid("run"),&admitted)?;
                let direction=self.entry.iter().find(|g|g.direction.internal_selector()==selector)?.direction;
                IdleRunRequest {direction,state:direction.id().2,move_ctrl_2c:live_move_ctrl_2c}
            },
        };
        if request.state!=request.direction.id().2 || !(0. ..=1.).contains(&request.move_ctrl_2c) {return None;}
        let successor=request.direction.internal_selector();
        let handoff=self.idle_to_entry.iter().find(|h|h.target_selector==successor)?;
        let offer=handoff.offer(active,GroundLeafPhase::at(0.)?)?;
        let (_,fade)=offer.commit(active,Some(successor),|s|admitted.contains(&s))?;
        Some((request,fade))
    }

    /// Resolve a real logical GoIdle request for the current controller,
    /// then validate the brake's independently sampled phase candidate.
    /// No active-player identity or logical request is inferred here.
    pub(crate) fn regular_idle_return(&self, active:GroundGraphOwner, logical:u32,
        phase:GroundLeafPhase) -> Option<GroundTransitionPhase>
    {
        if active.selector!=sid("*run-idle*") || active.generation==0 || logical!=sid("idle") {
            return None;
        }
        let next=self.routes.successor(active.selector,logical,&[])?;
        if next!=sid("*idle*") {return None;}
        let offer=self.exits.brake_to_idle.offer(active,phase)?;
        let (selector,fade)=offer.commit(active,Some(next),|id|id==next)?;
        (selector==next).then_some(fade)
    }

    /// The short brake has its own candidate publisher/clock. No
    /// ordinary idle routing until that graph has the live native slot.
    pub(crate) fn short_idle_return(&self, active:GroundGraphOwner, logical:u32,
        phase:GroundLeafPhase)->Option<GroundTransitionPhase>
    {
        if active.selector!=sid("*run-idle-short*") || active.generation==0 || logical!=sid("idle") {
            return None;
        }
        let target=self.routes.successor(active.selector,logical,&[])?;
        if target!=sid("*idle*") {return None;}
        let offer=self.short_brake.as_ref()?.to_idle.offer(active,phase)?;
        let (_,fade)=offer.commit(active,Some(target),|id|id==target)?;
        Some(fade)
    }

    /// A logical request must refer to an actually decoded native
    /// turn in the actor bank. Residency alone does not activate it.
    pub(crate) fn turn_for(&self, request:GroundIdleTurnRequest)->Option<&GroundIdleTurnTopology> {
        let (_,_,turn,settle)=GroundIdleTurnTopology::selectors(request.direction);
        self.turn.as_ref()?.iter().find(|state|state.direction==request.direction
            && request.selector==turn && state.to_settle.target_selector==settle)
    }

    /// Typed result of 28D5F4 from a live original directional leaf;
    /// used for the original explicit request, not a timed pose cut.
    #[allow(dead_code)]
    pub(crate) fn early_turn_request(&self, active:GroundGraphOwner, playback:&IdleRunPlayback,
        forward:f32, lateral:f32, mirror:u32, live_gait:u32,
    )->Option<GroundIdleTurnRequest>
    {
        if active.generation==0 || live_gait!=sid("run") {return None;}
        let entry=self.entry(playback.request.direction);
        if active.selector!=entry.direction.internal_selector() {return None;}
        let release=playback.move_ctrl_release_word(entry)?.routed_word();
        use GroundDirectionalStop::RequestTurn;
        if stock_directional_ground_stop(active.selector,release,
            Some((forward,f32::from_bits(0x3f06_0a92).cos())))?!=RequestTurn
        {return None;}
        let request=GroundIdleTurnRequest::from_native_dots(forward,lateral,mirror)?;
        self.turn_for(request)?;
        Some(request)
    }

    /// Union of original ground graph leaves for the shared player rig.
    /// The context-anim slot is chosen later and does not name a bank clip.
    pub(crate) fn animation_names(&self) -> std::collections::BTreeSet<&str> {
        let mut names = self.run.authored_leaves.iter().map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        for leaf in [&self.exits.brake, &self.exits.pivot]
            .into_iter().chain(self.entry.iter().flat_map(|state| &state.leaves))
        {
            names.extend([leaf.primary.as_str(), leaf.walk.as_str()]);
            if !leaf.alternate.is_empty() { names.insert(&leaf.alternate); }
        }
        if let Some(states)=&self.turn {
            for state in states {
                names.extend(state.turn.iter().chain(state.settle.iter()).map(String::as_str));
            }
        }
        names
    }
}

/// First evaluation of the stock IdleMode whose +128 input is zero.
/// The default frame range [0, 100) is clipped to the authored span
/// converted to the original 30 Hz clock (43810). 37195c increments
/// the counter, 371b50 takes its remainder, and 371a2c retains the
/// selected frame in +148. Negative/debug overrides are not admitted.
pub(crate) fn next_neutral_overlay_sample(counter: &mut i32, samples: usize, fps: f32) -> Option<f32> {
    if !fps.is_finite() || fps <= 0. || samples < 2 { return None; }
    let span = (((samples - 1) as f32) * (30. / fps)).min(100.) as i32;
    if span == 0 || *counter < 0 { return None; }
    let next = counter.checked_add(1)?;
    *counter = next;
    Some((next % span) as f32 / 30.)
}

/// Two independent ground-controller dampers (value and derivative).
/// The caller must supply the real tick and gates: 523100 == 1 drives
/// the first, while the live controller timestamp at +104 drives the
/// second. Native does not clamp their state; the speed reader clamps
/// the consumed factors later, so these writes cannot be replaced with
/// a linear interpolation or an instantaneous on/off setting.
#[derive(Clone, Copy, Debug, Default)]
#[allow(dead_code)]
pub(crate) struct GroundSpeedDampers {
    pub(crate) values: [f32; 2],
    pub(crate) derivatives: [f32; 2],
}

#[allow(dead_code)]
impl GroundSpeedDampers {
    pub(crate) fn step(&mut self, dt: f32, task_mode_is_one: bool, timestamp_live: bool) -> bool {
        if !dt.is_finite() || dt < 0. { return false; }
        let mut next = *self;
        // Original paths: 28edb4 / 28f5b8 at 5/s, 28ee18 /
        // 28f138 at 20/s. Their final stores differ: multiply toward
        // zero, FMA toward one.
        for (i, (rate, gate)) in [(5., task_mode_is_one), (20., timestamp_live)].into_iter().enumerate() {
            let (position, v) = ground_spring(self.values[i], self.derivatives[i],
                dt, rate, if gate { 1. } else { 0. }, gate);
            if !v.is_finite() || !position.is_finite() { return false; }
            next.values[i] = position;
            next.derivatives[i] = v;
        }
        *self = next;
        true
    }
}

fn ground_spring(value: f32, velocity: f32, dt: f32, rate: f32,
    target: f32, always_fuse: bool) -> (f32, f32)
{
    let input = value - target;
    let x = dt * rate;
    let x2 = x * x;
    let cubic = x * x2;
    let scale = 1. / cubic.mul_add(f32::from_bits(0x3e70_a3d7),
        x2.mul_add(f32::from_bits(0x3ef5_c28f), x) + 1.);
    let delta = dt * input.mul_add(rate, velocity);
    let derivative = scale * -delta.mul_add(rate, -velocity);
    let sum = input + delta;
    let position = if always_fuse { scale.mul_add(sum, target) } else { scale * sum };
    (position, derivative)
}

/// Only the retail task entry's blend writes. A subnode with neither
/// triggering flag leaves the previous producer alone. Do not infer it from
/// an index selected for loading, or from the normalized UC2 shadow record.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct GroundTaskBlend {
    last: Option<(u32, bool)>,
}

impl GroundTaskBlend {
    pub(crate) fn enter(&mut self, task: u32, native_flags: u32) {
        // 51fcb8 → (51fd64/51ff20/51ffa4) → 524288.
        if native_flags & 4 != 0 {
            self.last = Some((task, native_flags & 0x10 != 0));
        } else if native_flags & 8 != 0 {
            self.last = Some((task, false));
        }
    }

    pub(crate) fn last_write(self) -> Option<(u32, bool)> { self.last }
}

/// BCUS98103 GroundMoveController +104 is not its ordinary pressure
/// timestamp (+272). The native second spring tests this word for zero, not
/// how long it has been held. The +0x24 event checks the separate retail
/// debug option "Enable Sprint" (2B4550..2B4560, 10616488); neither a
/// resulting held button nor the ordinary stick timestamp enables it.
/// The direct +0x28 event clears the stamp independently of that option.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundBlendActivation(u64);

#[allow(dead_code)]
impl GroundBlendActivation {
    pub(crate) fn stamp(&mut self, native_enabled: bool, game_ticks: u64) {
        if native_enabled { self.0 = game_ticks; } // vslot +0x24 (2824e8)
    }

    pub(crate) fn clear(&mut self) { self.0 = 0; } // vslot +0x28 (282518)
    pub(crate) fn live(self) -> bool { self.0 != 0 } // 28ee0c..28ee14
}

/// Controller environment update 284334→284424. The normalized
/// projection's Y gives the angular magnitude. The direction-side dot
/// selects its sign. Do not use unsigned slope inclination, since uphill
/// falls on only one side of the subsequent speed clamp.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundSlopeDamper {
    pub(crate) value: f32,
    pub(crate) derivative: f32,
}

#[allow(dead_code)]
impl GroundSlopeDamper {
    /// 289ce4 calls the collision owner's support-normal getter (2ddfb0),
    /// which yields global up if its +134 byte is clear. 289cf8 then calls
    /// the GroundMove vslot +0x20. The rotation below is the movement
    /// frame at controller +16 -> +20, not the presented camera or bone.
    pub(crate) fn from_contact(&mut self, context: u32, dt: f32,
        movement_rotation: [f32; 4], contact_normal: Option<[f32; 3]>) -> bool
    {
        if context != GroundTurnDamper::CONTEXT {
            // 2840cc..2840f0 clears both slope spring slots and both
            // derivatives before the alternate context's downstream work.
            *self = Self::default();
            return true;
        }
        let Some((up,side))=Self::project_contact(movement_rotation,contact_normal) else{return false;};
        self.step(dt,up,side)
    }

    fn project_contact(movement_rotation:[f32;4],contact_normal:Option<[f32;3]>)->Option<(f32,f32)> {
        if !movement_rotation.iter().chain(contact_normal.iter().flatten()).all(|v|v.is_finite()) {
            return None;
        }
        let [x, y, z, w] = movement_rotation;
        let fx = x.mul_add(z, w * y) * 2.;
        let fy = z.mul_add(y, -(x * w)) * 2.;
        let fz = x.mul_add(x, y * y).mul_add(-2., 1.);
        let [nx, ny, nz] = contact_normal.unwrap_or([0., 1., 0.]);
        // 2842ac..2842dc: remove the lateral component along the
        // horizontal right axis without renormalizing the right axis.
        let side = (-fz * nx) + fx * nz;
        let px = nx - (-fz * side);
        let pz = nz - fx * side;
        let length2 = (px * px + ny * ny) + pz * pz;
        if !length2.is_finite() {return None;}
        let [a, b, c] = if length2 > f32::from_bits(0x0da2_4260) {
            // Host IEEE normalization, rather than claiming bit identity
            // to the PS3 VMX's reciprocal-square-root estimate + Newton.
            let inv = 1. / length2.sqrt();
            [px * inv, ny * inv, pz * inv]
        } else { [0., 1., 0.] };
        Some((b,(fx * a + fy * b) + fz * c))
    }

    fn target(projected_up:f32,direction_side_dot:f32)->Option<f32> {
        if !projected_up.is_finite() || !direction_side_dot.is_finite() {return None;}
        let angle=original_ground_acos(projected_up.clamp(-1.,1.))?;
        let magnitude=(angle.abs()*f32::from_bits(0x3f43_91d1)).clamp(0.,1.);
        Some(if direction_side_dot>0. {-magnitude}else{magnitude})
    }

    pub(crate) fn step(&mut self, dt: f32, projected_up: f32, direction_side_dot: f32) -> bool {
        if !dt.is_finite() || dt<0. {return false;}
        let Some(target)=Self::target(projected_up,direction_side_dot) else{return false;};
        let (value, derivative) = ground_spring(self.value, self.derivative, dt, 25., target, true);
        if !value.is_finite() || !derivative.is_finite() { return false; }
        *self = Self { value, derivative };
        true
    }
}

/// 284030 retains two independent environment springs. The retained
/// movement collision normal and the last primary PAT gate are separate
/// inputs: the +131 restriction redirects the 10/s stair spring to the
/// current signed slope; it does not change its 25/s sibling.
#[derive(Clone,Copy,Debug,Default,PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundSlopePorts {
    pub(crate) plane:GroundSlopeDamper, // position +136, derivative +128
    pub(crate) stair:GroundSlopeDamper, // position +140, derivative +132
}

#[allow(dead_code)]
impl GroundSlopePorts {
    pub(crate) fn from_owner(&mut self,context:GroundGraphOwner,dt:f32,
        rotation:[f32;4],contact:GroundSupportState)->Option<[f32;4]>
    {
        if context.generation==0 || !dt.is_finite() || dt<0. {return None;}
        if context.selector!=GroundTurnDamper::CONTEXT {
            *self=Self::default(); // 2840CC..2840F0 resets all four words.
            return Some([0.;4]);
        }
        let (up,side)=GroundSlopeDamper::project_contact(rotation,Some(contact.normal()))?;
        self.from_projection(dt,up,side,contact.restrict_fast_mix)
    }

    fn from_projection(&mut self,dt:f32,up:f32,side:f32,stair_active:bool)->Option<[f32;4]> {
        if !dt.is_finite() || dt<0. {return None;}
        let target=GroundSlopeDamper::target(up,side)?;
        let mut next=*self;
        let (v,d)=ground_spring(next.plane.value,next.plane.derivative,dt,25.,target,true);
        next.plane=GroundSlopeDamper{value:v,derivative:d};
        // 28442C follows the exact no-restriction zero target and
        // multiplies the final residual; 284488 feeds the signed slope
        // and fuses target addition.
        let (v,d)=ground_spring(next.stair.value,next.stair.derivative,dt,10.,
            if stair_active{target}else{0.},stair_active);
        next.stair=GroundSlopeDamper{value:v,derivative:d};
        let ports=next.graph_words()?;
        if !next.plane.derivative.is_finite() || !next.stair.derivative.is_finite(){return None;}
        *self=next;
        Some(ports)
    }

    /// 284100..2841C8 shapes the signed spring values. 283E38
    /// splits their signs and writes +52/+56/+60/+64 (group 0
    /// words 9..12); only the descending plane branch halves its gain.
    pub(crate) fn graph_words(self)->Option<[f32;4]> {
        let shaped=|v:f32|->Option<[f32;2]> {
            if !v.is_finite(){return None;}
            let left=1.-v.abs().min(1.);
            let amount=((-left).mul_add(left,1.)*2.).clamp(0.,1.);
            Some(if v>0.{[amount,0.]}else{[0.,amount]})
        };
        let [up,down]=shaped(self.plane.value)?;
        let [up_stair,down_stair]=shaped(self.stair.value)?;
        Some([up,down*0.5,up_stair,down_stair])
    }
}

/// The controller's signed turn-rate writer (`28ea20` and `28f314`).
/// The comparison immediate is sign-extended: `(context ^ b0410000)
/// == ffffbb0e` identifies `4fbebb0e`, also written by its original
/// context constructor at `287520..287530`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(dead_code)] // Requires the context and both original direction producers.
pub(crate) struct GroundTurnDamper {
    pub(crate) value: f32,
    pub(crate) derivative: f32,
}

#[allow(dead_code)]
impl GroundTurnDamper {
    pub(crate) const CONTEXT: u32 = 0x4fbe_bb0e;

    /// 28EA40..28EB70 maps +68 angular dampening from [-6,6]
    /// into two mutually exclusive additive pose factors (group 0
    /// words 2/5). Its sign flip reads *move-ctrl* +96 (28743C /
    /// 28FDFC), not the separately stored actor mirror from 2B7770.
    pub(crate) fn lean_words(self,active:GroundGraphOwner,move_ctrl_60:u32)->Option<[f32;2]> {
        if active.generation==0 || active.selector!=Self::CONTEXT || !self.value.is_finite(){
            return None;
        }
        let blend=((self.value+6.)*f32::from_bits(0x3daa_aaab)).clamp(0.,1.);
        let signed=(1.-blend).mul_add(-0.8,blend*0.8);
        let signed=if move_ctrl_60==1{-signed}else{signed};
        Some(if signed>0.{[signed,0.]}else{[0.,-signed]})
    }

    pub(crate) fn step(&mut self, context: u32, dt: f32, previous: [f32; 3], current: [f32; 3]) -> bool {
        if context != Self::CONTEXT {
            // The alternate branch clears +68, not the +64 derivative.
            self.value = 0.;
            return true;
        }
        if !dt.is_finite() || dt <= 0.
            || !previous.iter().chain(&current).all(|x| x.is_finite()) {
            return false;
        }
        let [x, y, z] = previous;
        let [i, j, k] = current;
        // The VMX dot accumulates X + Y first, then Z; separate
        // products are not fused into either addition.
        let dot = (x * i + y * j) + z * k;
        let Some(angle) = original_ground_acos(dot.clamp(-1., 1.)) else { return false; };
        // 28f3b0..28f434 rotate the previous direction around +Y:
        // vperm/vnmsubfp produce previous × UP = [−z, 0, x].
        let side = -z * i + x * k;
        let angular_rate = angle / dt;
        let target = if side < 0. { -angular_rate } else { angular_rate };
        let (value, derivative) = ground_spring(self.value, self.derivative, dt, 15., target, true);
        if !value.is_finite() || !derivative.is_finite() { return false; }
        *self = Self { value, derivative };
        true
    }
}

/// Original GroundMoveController input ingress (`28fe78`, vslot +0x1c).
/// The speed evaluator reads this stored `power`, not the raw stick
/// radius. The input producer supplies `strength` and the guest clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct GroundStickPower {
    pub(crate) power: f32,
    pub(crate) timestamp: i64,
}

#[allow(dead_code)]
impl GroundStickPower {
    pub(crate) fn write(&mut self, strength: f32, now: i64) -> bool {
        if !strength.is_finite() || !(0. ..=1.).contains(&strength) || now < 0 {
            return false;
        }
        // 28fee8 squares float argument f1 before any timestamp checks.
        let mut power = strength * strength;
        let mut timestamp = self.timestamp;
        if power == 0. { timestamp = 0; } // 28ffc0, same immediate zero write
        else if timestamp == 0 { timestamp = now; } // 290b20..290b40
        // A different controller virtual clears +264 without clearing
        // +272 (284b00 below). The cached timestamp is intentionally
        // consumed only when the previous power is zero.
        if self.power == 0. && now.saturating_sub(timestamp) > 74 && power < 0.5 {
            power = 0.; // 290bf0..290bfc (equality retains exactly 0.5)
        }
        *self = Self { power, timestamp };
        true
    }

    pub(crate) fn clear_power(&mut self) { self.power = 0.; }
}

/// Installed LocoAnimNode's independently initialized normalized phase
/// (+488) and playback pace (+484). Group 1 word1 (+100), word2 (+104)
/// and word4 (+112) default to (-1, 0, 1) at 372390..3723C0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundLeafStart {
    pub(crate) phase: GroundLeafPhase,
    pub(crate) pace: f32,
}

#[allow(dead_code)]
impl GroundLeafStart {
    pub(crate) fn bind(sample_count: u16, authored_fps: f32,
        frame_override: f32, phase_input: f32, pace_input: f32) -> Option<Self>
    {
        if !authored_fps.is_finite() || authored_fps <= 0. || sample_count == 0
            || ![frame_override, phase_input, pace_input].into_iter().all(f32::is_finite) {
            return None;
        }
        // 372818 uses +104 when +100 is negative; otherwise 372708
        // uses the authored whole 30 Hz frame count from 43810.
        let selected = if frame_override < 0. { phase_input } else {
            let frames_at_30 = (f32::from(sample_count - 1) * (30. / authored_fps)).trunc();
            frame_override / frames_at_30
        };
        // 372710 clamps phase (including the singleton 0/0). At
        // 372754 the distinct +112 rate is copied *without* this clamp.
        let phase = GroundLeafPhase(if selected >= 0. { selected.min(1.) } else { 0. });
        Some(Self { phase, pace: pace_input })
    }

    /// 3718E8..3718F4 -> 371B20 updates +484 when the live +136
    /// drive is >= the authored unset sentinel, not only when positive.
    /// A missing source leaves the previously bound pace unchanged.
    pub(crate) fn update_pace(&mut self, live_drive: f32) -> bool {
        if !live_drive.is_finite() || live_drive < -1000. { return false; }
        self.pace = live_drive;
        true
    }
}

/// The first phase of GroundMoveController::UpdateWalkMode (283188).
/// Its +96 timestamp is independent of the input writer's +272 timestamp
/// and is not a render-frame count. This specializes only to current and
/// requested RUN; wading and returning from WALK use different owners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GroundRunWalkClock {
    last_start: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GroundRunWalkDecision {
    Neutral,
    ContinueContext,
    RequestWalk,
}

#[allow(dead_code)]
impl GroundRunWalkClock {
    /// Returns only an early mode request. ContinueContext still falls
    /// through to the original environment/height query at 2832EC.
    pub(crate) fn sample(&mut self, power: f32, requested: u32, live: u32,
        now: u64) -> Option<GroundRunWalkDecision>
    {
        use GroundRunWalkDecision::*;
        if requested != sid("run") || live != sid("run") || !(0. ..=1.).contains(&power)
            || now < self.last_start { return None; }
        if power == 0. {
            // 2831F0 -> 2832A0 only initializes a missing timestamp.
            if self.last_start == 0 { self.last_start = now; }
            return Some(Neutral);
        }
        if power < f32::from_bits(0x3f73_3333) {
            // 283460 uses a strict lower-power comparison. At exactly
            // 30 ticks it remains on the environmental query path.
            if self.last_start == 0 { self.last_start = now; }
            if now-self.last_start > 30 { return Some(RequestWalk); }
        }
        Some(ContinueContext)
    }
}

/// Playback state for one admitted ordinary leaf, with distinct original
/// graph duration and source sampling interval. The caller owns graph tick,
/// animation selection, and receiver lifetime, not a fall-through timer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundLeafPlayback {
    start: GroundLeafStart,
    period: f32,
    source_span: f32,
    looping: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundLeafSample {
    pub(crate) before: GroundLeafPhase,
    pub(crate) after: GroundLeafPhase,
    pub(crate) source_seconds: f32,
}

#[allow(dead_code)]
impl GroundLeafPlayback {
    pub(crate) fn from_clip(samples: usize, fps: f32, looping: bool,
        frame_override: f32, initial_phase: f32, bind_pace: f32) -> Option<Self>
    {
        let period=GroundLeafPhase::period(samples,fps)?;
        let start=GroundLeafStart::bind(samples.try_into().ok()?,fps,
            frame_override,initial_phase,bind_pace)?;
        let source_span=(samples-1) as f32 / fps;
        (source_span.is_finite() && source_span>0.).then_some(Self {
            start, period, source_span, looping,
        })
    }

    pub(crate) fn current(&self) -> GroundLeafPhase { self.start.phase }

    /// Measured clips key joints on their authored FPS, which can differ
    /// from the length quantized by the graph clock. Do not convert the
    /// routed word back into pose seconds with the 30-Hz duration.
    pub(crate) fn tick(&mut self, dt: f32, live_drive: Option<f32>) -> Option<GroundLeafSample> {
        let mut leaf = self.start;
        if let Some(pace) = live_drive {
            if !pace.is_finite() { return None; }
            let _ = leaf.update_pace(pace);
        }
        let before=leaf.phase;
        let after=before.advance(self.period,dt,leaf.pace,self.looping)?;
        leaf.phase=after;
        self.start=leaf;
        Some(GroundLeafSample { before, after, source_seconds:after.routed_word()*self.source_span })
    }
}

/// Walk/Run-only outputs of GroundMoveController vslot +0x34 (285FC8).
/// 286220/2863D0 resolve and generation-bind `*move-ctrl*` before the
/// two writes; a caller lacking that live node cannot publish this pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroundGaitChange {
    pub(crate) live_mode: u32,
    pub(crate) move_ctrl_48: &'static str,
    pub(crate) move_ctrl_4c: u32,
    pub(crate) refresh_steady_run: bool,
}

#[allow(dead_code)]
impl GroundGaitChange {
    pub(crate) const UNSET:u32=0x403c_9d87;

    /// 2848B8..284934 explicitly invalidates the live mode and then
    /// invokes +0x34 with the current requested mode on Ground birth.
    /// Only this ownership edge is permitted to consume the sentinel.
    pub(crate) fn activate(requested: u32, active_graph: u32) -> Option<Self> {
        Self::ports(requested,active_graph)
    }

    pub(crate) fn change(previous: u32, next: u32, active_graph: u32) -> Option<Self> {
        if next == previous || ![sid("run"),sid("walk")].contains(&previous) { return None; }
        Self::ports(next,active_graph)
    }

    fn ports(next: u32, active_graph: u32) -> Option<Self> {
        let run = sid("run");
        let walk = sid("walk");
        let (motion, gate) = if next == walk { ("walk",1.0_f32.to_bits()) }
            else if next == run { ("bindpose-anim",0) } else { return None; };
        Some(Self { live_mode:next, move_ctrl_48:motion, move_ctrl_4c:gate,
            refresh_steady_run:active_graph==0x4fbe_bb0e })
    }
}

/// Path 28ee80→28ef8c / 28f1a4→28f28c. The two named fields belong
/// to the bound *move-ctrl* payload, not the player transform. In
/// particular, a non-zero +32 on a zero input frame is not velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct GroundMoveFactors {
    pub(crate) payload_1c: f32,
    pub(crate) payload_20: f32,
}

#[allow(dead_code)]
impl GroundMoveFactors {
    /// 28F1B8..28F284 then 28EF74/8C. In the original normal
    /// Run→Run case the ports are algebraically independent of the
    /// vslot +72 speed result; the WALK branch at 28FCE0 is not
    /// this case. No estimate of turn, slope or velocity
    /// is needed to retain these two pose-port inputs.
    pub(crate) fn from_normal_run_dampers(blends:[f32;2])->Option<Self> {
        if !blends.into_iter().all(f32::is_finite) {return None;}
        let source=blends[0].max(blends[1]).clamp(0.,1.);
        Some(Self{
            payload_1c: source * f32::from_bits(0x3f7a_e148),
            payload_20: source.mul_add(f32::from_bits(0x3f99_999a),1.-source),
        })
    }

    pub(crate) fn write(speed: f32, requested_mode: u32, live_mode: u32,
        walk_scale: f32, blends: [f32; 2]) -> Option<Self>
    {
        if [speed, walk_scale, blends[0], blends[1]].into_iter().any(|v| !v.is_finite()) {
            return None;
        }
        let run = requested_mode == sid("run");
        if run && live_mode==sid("run") {return Self::from_normal_run_dampers(blends);}
        let source = if run { blends[0].max(blends[1]).clamp(0., 1.) } else { 0. };
        let payload_1c = source * f32::from_bits(0x3f7a_e148);
        let payload_20 = if live_mode == sid("walk") {
            let walk = ((speed - 1.) * f32::from_bits(0x3ecc_cccd)).clamp(0., 1.);
            (1. - walk).mul_add(0.375, walk * 0.75)
        } else {
            let pace = source.mul_add(f32::from_bits(0x3f99_999a), 1. - source);
            if run { pace } else { walk_scale * pace }
        };
        payload_20.is_finite().then_some(Self { payload_1c, payload_20 })
    }
}

/// Scalar result of BCUS98103 GroundMoveController vslot +0x48
/// (0x282528). Its callers provide the controller's current input power
/// and live fields; this is not an animation root-speed estimate.
/// Do not supply synthetic zeroes for the live turn/slope fields.
#[derive(Clone, Copy)]
#[allow(dead_code)] // Called by the UC1 ground driver once the state writers are bound.
pub(crate) struct GroundSpeedInput {
    pub power: f32,
    pub requested_mode: u32,
    pub live_mode: u32,
    pub walk_scale: f32,
    pub run_scale: f32,
    /// Native controller offsets +0x74, +0x7c, +0x88 and +0x44.
    pub blends: [f32; 3],
    pub turn_delta: f32,
    /// Active frame's raw context byte at component +0x80 -> +0x83.
    pub restrict_fast_mix: bool,
}

#[allow(dead_code)]
impl GroundSpeedInput {
    pub(crate) fn evaluate(self) -> Option<f32> {
        let Self { power, requested_mode, live_mode, walk_scale, run_scale,
            blends: [left, right, slope], turn_delta, restrict_fast_mix } = self;
        if [power, walk_scale, run_scale, left, right, slope, turn_delta]
            .into_iter().any(|v| !v.is_finite()) {
            return None;
        }
        let unit = |v: f32| v.clamp(0., 1.);
        // 28272c compares the current power to 0.95 before rescaling.
        // The equality boundary produces zero rescaled power; the native
        // subsequent exact-zero test keeps this behavior.
        let (sample, mut low, mut a, mut mid, mut b) = if requested_mode != sid("run") {
            (power, 3., 5.5, 4., 6.)
        } else if power < 0.95 {
            (unit(power * f32::from_bits(0x3f86_bca2)),
                run_scale * 0.8, run_scale * 3., run_scale * 3., run_scale * 3.)
        } else {
            (unit((power - 0.95) * f32::from_bits(0x419f_fffe)),
                run_scale * 3., run_scale * 5.5, run_scale * 4., run_scale * 6.)
        };
        if live_mode == sid("walk") || live_mode == sid("wade-waist") {
            low = walk_scale * 1.8;
            (a, mid, b) = (low, low, low);
        } else if live_mode == sid("wade-ankle") {
            (low, a, mid, b) = (3., 4., 4., 4.);
        }
        if restrict_fast_mix { (a, b) = (mid, mid); }
        let (left, right, slope) = (unit(left), unit(right), unit(slope));
        let target = mid.mul_add(1. - left, a * left)
            .max(mid.mul_add(1. - right, b * right));
        let damping = if restrict_fast_mix { 0.88 } else { slope.mul_add(0.7, 1. - slope) };
        let v = (low.mul_add(1. - sample, sample * target) * damping * damping).min(b);
        let angle = turn_delta.abs();
        let result = if sample == 0. {
            0.
        } else if angle > 8. {
            unit((angle - 16.) * -0.125) * 2.5
        } else {
            let w = unit((angle - 8.) * f32::from_bits(0xbe63_8e39));
            (1. - w).mul_add(2.5, v * w)
        };
        result.is_finite().then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uc1_original_dry_fall_move_requires_fresh_support_and_exact_cutoffs() {
        let own = OrdinaryFallOwner {body:(12,0),incarnation:1};
        let mut supported=GroundSupportState::native_birth(false);
        assert!(supported.accept_primary(None).is_some());
        assert!(supported.accept_drop([0.,-0.2,0.]));
        let frame = OrdinaryDryFallFrame {owner:own,tick:100,old_player_start_y:8.,
            old_player_world_y:0.,fall_seconds:5.,player_mode_word:0,
            collision:(own,100,supported)};
        assert!(frame.ordinary_move_offer(own));
        assert!(!frame.ordinary_move_offer(OrdinaryFallOwner {incarnation:2,..own}));
        assert!(!OrdinaryDryFallFrame {collision:(OrdinaryFallOwner {body:(12,1),..own},100,supported),
            ..frame}.ordinary_move_offer(own));
        assert!(!OrdinaryDryFallFrame {collision:(own,99,supported),..frame}.ordinary_move_offer(own));
        assert!(!OrdinaryDryFallFrame {old_player_world_y:-0.01,..frame}.ordinary_move_offer(own));
        assert!(!OrdinaryDryFallFrame {fall_seconds:5.001,..frame}.ordinary_move_offer(own));
        assert!(!OrdinaryDryFallFrame {player_mode_word:i32::MIN,..frame}.ordinary_move_offer(own));
        let mut no = supported;
        assert!(no.accept_primary(None).is_some());
        assert!(no.accept_drop([0.06315613,-0.1467592,-0.38270760]));
        assert!(!OrdinaryDryFallFrame {collision:(own,100,no),..frame}.ordinary_move_offer(own));
    }

    #[test]
    #[ignore = "requires the original external UC1 proto graph"]
    fn uc1_retail_ordinary_landing_selects_exact_retail_graph_exports() -> Result<()> {
        let main = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let bytes = std::fs::read(main.ancestors().nth(4).context("installed UC1")?.join(PATH))?;
        let g = PlayerGraph::read(&bytes)?;
        for (drop, tier) in [(0., "soft"), (0.5,"soft"), (0.501,"medium"),
            (1.5,"medium"), (1.501,"hard")]
        {
            for (radius,fit,suffix) in [(0.,OrdinaryLandingFit::Pending,"idle"),
                (0.1,OrdinaryLandingFit::NativeMiss,"run"),(0.1,OrdinaryLandingFit::NativeHit,"idle")]
            {
                let name = format!("*fall-land-{tier}-{suffix}*");
                assert!(g.export(&name)? > 0);
                assert_eq!(ordinary_landing_pose(0,drop,0.,radius,fit),
                    Some(OrdinaryLandingPose::Request(sid(&name))));
            }
        }
        assert_eq!(ordinary_landing_pose(0,0.3,0.,0.1,OrdinaryLandingFit::Pending),
            Some(OrdinaryLandingPose::AwaitFit));
        for state in [0x32d5_2e7a,0x1e55_99ca] {
            assert_eq!(ordinary_landing_pose(state,0.3,0.,0.1,OrdinaryLandingFit::Pending),
                Some(OrdinaryLandingPose::Suppressed));
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires the original external UC1 proto graph"]
    fn uc1_retail_run_graph_orders_original_weighted_leaves() -> Result<()> {
        let disc = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN")
            .context("set ND_UC1_MAIN")?);
        let mut original = std::fs::read(disc.ancestors().nth(4).context("installed UC1")?.join(PATH))?;
        let run = RunTopology::read(&original)?;
        assert_eq!(run.stock_child_weights(1., [0.; 16]),
            Some([1., 0., 0., 0., 0., 0., 0., 0., 0.]));
        let mut ctx = [0.; 16];
        ctx[3] = 0.5; // move and tense trade their weight
        ctx[5] = 0.25; // lean-left keeps first-child weight
        ctx[2] = 0.5; // lean-right keeps first-child weight
        ctx[9] = 0.5; // uphill trades its weight
        ctx[10] = 0.5; // downslope keeps first-child weight
        ctx[12] = 0.25;
        ctx[11] = 0.5;
        ctx[15] = 0.25; // context leaf trades incoming weights
        assert_eq!(run.stock_child_weights(1., ctx), Some([
            0.0703125, 0.0703125, 0.03515625, 0.0703125, 0.140625,
            0.140625, 0.09375, 0.375, 0.25,
        ]));
        let mut root_only = [0.; 16];
        root_only[3] = 0.25;
        let mut roots = [None; 9];
        roots[0] = Some([1., 0.5, 2.]);
        roots[1] = Some([5., 1.5, 10.]);
        assert_eq!(run.stock_root_translation(roots, root_only), Some([2., 0.75, 4.]));
        roots[0] = None;
        assert_eq!(run.stock_root_translation(roots, root_only), Some([5., 1.5, 10.]));
        assert_eq!(run.stock_root_translation([None; 9], root_only), None);
        let mut transforms=[None;9];
        transforms[0]=Some(GroundAlignedTransform {
            translation:[1.,0.5,2.],rotation:[0.,0.,0.,1.],
        });
        transforms[1]=Some(GroundAlignedTransform {
            translation:[5.,1.5,10.],rotation:[0.,-1.,0.,0.],
        });
        // Orthogonal vectors have no sign flip: quarter of quaternion arc.
        let combined=run.stock_root_transform(transforms,root_only).unwrap();
        assert_eq!(combined.translation,[2.,0.75,4.]);
        let angle=std::f32::consts::FRAC_PI_2/4.;
        assert!((combined.rotation[1]+angle.sin()).abs()<1e-6);
        assert!((combined.rotation[3]-angle.cos()).abs()<1e-6);
        transforms[0]=None;
        assert_eq!(run.stock_root_transform(transforms,root_only),transforms[1]);
        assert_eq!(run.stock_root_transform([None;9],root_only),None);
        ctx[15] = f32::NAN;
        assert_eq!(run.stock_child_weights(1., ctx), None);
        assert_eq!(run.stock_root_translation(roots, ctx), None);
        assert_eq!(run.authored_leaves, ["move", "run-tense", "move-lean-l", "move-lean-r",
            "run-incline", "run-spine-down", "run-stairs-down", "run-stairs-up"]);
        assert_eq!(run.ordered_children[0..2], [(4, 2), (4, 3)]);
        assert_eq!(run.ordered_children[14..16], [(18, 16), (18, 17)]);
        assert_eq!(run.modifiers, [4, 6, 8, 10, 12, 14, 16, 18]);
        let owner=GroundGraphOwner{selector:0x4fbe_bb0e,generation:8};
        let input=GroundSpeedInput{power:1.,requested_mode:sid("run"),live_mode:sid("run"),
            walk_scale:1.,run_scale:1.,blends:[0.5,0.,0.],turn_delta:0.,restrict_fast_mix:false};
        let mut words=[0.;16];
        words[12]=0.25;
        let steady=run.prepare_steady(owner,input,words).context("native steady writer")?;
        assert_eq!(steady.speed,input.evaluate().unwrap());
        assert_eq!((steady.move_ctrl[3],steady.move_ctrl[4]),(0.49,1.1));
        assert_eq!(steady.move_ctrl[12],0.25);
        assert_ne!(steady.speed,steady.move_ctrl[4]);
        assert_eq!(steady.leaf_weights,run.stock_child_weights(1.,steady.move_ctrl).unwrap());
        assert!(run.prepare_steady(GroundGraphOwner{selector:0xc8fe_bd1f,..owner},input,words).is_none());
        // Ordering is functional; swapped children are not an equivalent blend.
        let children = PlayerGraph::read(&original)?.ptr(0x378ac + 52)?;
        original.swap(children + 3, children + 11);
        assert!(RunTopology::read(&original).is_err());
        Ok(())
    }

    #[test]
    fn uc1_original_idle_run_direction_handles_zero_axes_and_mirroring() {
        use IdleRunDirection::*;
        let choose = IdleRunDirection::from_controller_dots;
        for (forward, side, mirrored, expected) in [
            (1., 1., false, FrontLeft), (1., -1., false, FrontRight),
            (-1., 1., false, BackLeft), (-1., -1., false, BackRight),
            (1., -1., true, FrontLeft), (1., 1., true, FrontRight),
            (-1., -1., true, BackLeft), (-1., 1., true, BackRight),
            (0., -0., false, BackLeft), (-0., 1., true, BackRight),
            (1., -0., false, FrontLeft), (1., 0., true, FrontLeft),
        ] {
            assert_eq!(choose(forward, side, mirrored), Some(expected));
        }
        assert_eq!(choose(f32::NAN, 0., false), None);
        assert_eq!(choose(1., f32::INFINITY, false), None);
    }

    #[test]
    fn uc1_idle_run_transition_window_preserves_wrapped_and_inclusive_inputs() {
        let window=GroundHandoff{target_selector:17,active_range:[0.9,0.1],flags:0,
            fade:GroundTransitionFade{primary_span:0.3,secondary_span:-1.,curve:0}};
        for (input, valid) in [(0.,true),(0.1,true),(0.11,false),(0.89,false),
            (0.9,true),(1.,true),(f32::NAN,false)] {
            assert_eq!(window.candidate(input),valid.then_some(17));
        }
        let single=GroundHandoff{active_range:[0.3,0.3],..window};
        assert_eq!(single.candidate(0.3),Some(17));
        assert_eq!(single.candidate(0.29),None);
        assert_eq!(single.candidate(0.31),None);
    }

    #[test]
    fn uc1_idle_run_clock_reads_a_real_leaf_word_not_a_fade_weight() {
        let wire=PlayerWire::read([0x0002_0005,0x0101_0303,0x0000_0100]);
        assert_eq!(wire,PlayerWire::IDLE_RUN_CLOCK);
        assert_ne!(PlayerWire::read([0x0002_0001,0x0100_0303,0x0108_0100]),wire);
        let period=GroundLeafPhase::period(4,24.).unwrap();
        // (4−1)*30/24=3.75 → 3 exact ticks by native conversion.
        assert_eq!(period.to_bits(),(3.*f32::from_bits(0x3d08_8889)).to_bits());
        let first=GroundLeafPhase::at(0.).unwrap();
        let handoff=GroundHandoff{target_selector:17,active_range:[0.9,100_000_000.],flags:1,
            fade:GroundTransitionFade{primary_span:0.3,secondary_span:-1.,curve:0}};
        let half=first.advance(period,period*0.5,1.,false).unwrap();
        assert_eq!(half.routed_word(),0.5);
        assert_eq!(handoff.candidate(half.routed_word()),None);
        let finished=half.advance(period,period*0.5,1.,false).unwrap();
        assert_eq!(handoff.candidate(finished.routed_word()),Some(17));
        assert_eq!(finished.advance(period,period,1.,false),Some(finished));
        assert_eq!(first.advance(period,0.,1.,true),Some(first));
        assert_eq!(first.advance(period,period,1.,true),Some(first));
        assert_eq!(first.advance(period,0.25*period,-1.,true),GroundLeafPhase::at(0.75));
        assert_eq!(finished.advance(period,0.25*period,1.,true),GroundLeafPhase::at(0.25));
        assert!(GroundLeafPhase::period(1,30.).is_none());
    }

    #[test]
    fn uc1_idle_run_fade_uses_each_authored_channel_on_graph_tick() {
        let default=GroundTransitionFade{primary_span:0.3,secondary_span:-1.,curve:0};
        let mut fade=default.start().unwrap();
        assert_eq!(fade.progress,[0.,0.]);
        assert_eq!(fade.tick(0.15),Some([0.5,0.5]));
        assert_eq!(fade.tick(f32::NAN),None);
        assert_eq!(fade.tick(0.),Some([0.5,0.5]));
        assert_eq!(fade.tick(0.15),Some([1.,1.]));
        let mut immediate=GroundTransitionFade{secondary_span:0.,..default}.start().unwrap();
        assert_eq!(immediate.tick(0.),Some([0.,1.]));
        let mut other=GroundTransitionFade{secondary_span:0.6,curve:1,..default}.start().unwrap();
        assert_eq!(other.tick(0.15),Some([0.734_375,0.301_269_53]));
        assert!(GroundTransitionFade{primary_span:0.,..default}.start().is_none());
    }

    #[test]
    #[ignore = "requires the original external UC1 proto graph and clear executable"]
    fn uc1_retail_idle_run_direction_binds_stock_walk_and_run_clip_pairs() -> Result<()> {
        use IdleRunDirection::*;
        let disc = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN")
            .context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (address,expected) in [
            (0x2903dc,0x3c00_afdc),(0x2903e0,0x6000_5d91),(0x2903ec,0x419e_0bdc),
            (0x2903f0,0x6d20_b5ed),(0x2903f8,0x419e_0bd0),(0x290408,0x4be6_7e91),
            (0x291088,0x9009_006c),(0x29108c,0x9009_0030),(0x2910b0,0x4be6_7899),
            (0x291108,0x3d20_25a7),(0x291110,0x6129_67cf),(0x2911e4,0x4be6_76d5),
        ] {
            assert_eq!(word(&elf,address-0x10000)?,expected,"retail held-run phase ingress {address:x}");
        }
        let mut original = std::fs::read(disc.ancestors().nth(4).context("installed UC1")?.join(PATH))?;
        for (direction, leaves, timing) in [
            (FrontLeft, [["idle^move", "idle^walk-l"], ["idle^move-l", "idle^90-l^walk"]], [0.45, 0.2]),
            (FrontRight, [["idle^move-b", "idle^walk-r"], ["idle^move-r", "idle^90-r^walk"]], [0.85, 0.5]),
            (BackLeft, [["idle^move-l", "idle^90-l^walk"], ["idle^move-180-b", "idle^180-l^walk"]], [0.35, 0.35]),
            (BackRight, [["idle^move-r", "idle^90-r^walk"], ["idle^move-180", "idle^180-r^walk"]], [0.85, 0.5]),
        ] {
            let admitted = IdleRunTopology::read(&original, direction)?;
            for (leaf, [run, walk]) in admitted.leaves.iter().zip(leaves) {
                assert_eq!(leaf.selected(sid("run"), true, true), run);
                assert_eq!(leaf.selected(sid("walk"), false, false), walk);
                assert_eq!(leaf.selected(sid("wade-waist"), true, true), walk);
                assert!(leaf.alternate.is_empty());
            }
            assert_eq!(admitted.outgoing, timing);
            assert_eq!(admitted.run_handoff,GroundHandoff {
                target_selector:0x4fbe_bb0e,active_range:[0.9,100_000_000.],flags:1,
                fade:GroundTransitionFade{primary_span:0.3,secondary_span:-1.,curve:0},
            });
            for (input, valid) in [(0.89,false),(0.9,true),(1.0,true),
                (100_000_000.,true),(100_000_008.,false),(f32::NAN,false)] {
                assert_eq!(admitted.run_handoff.candidate(input), valid.then_some(0x4fbe_bb0e));
            }
            let request = IdleRunRequest { direction, state:direction.id().2, move_ctrl_2c:0.25 };
            assert_eq!(admitted.select_pose(request,sid("run"),false,false),
                Some([(leaves[0][0],0.75),(leaves[1][0],0.25)]));
            assert_eq!(admitted.select_pose(request,sid("walk"),true,true),
                Some([(leaves[0][1],0.75),(leaves[1][1],0.25)]));
            assert_eq!(admitted.select_pose(IdleRunRequest{state:0,..request},sid("run"),false,false),None);
            let raw=[Some([1.,2.,3.]),Some([5.,6.,7.])];
            assert_eq!(admitted.stock_root_translation(request,raw),Some([2.,3.,4.]));
            assert_eq!(admitted.stock_root_translation(request,[None,raw[1]]),raw[1]);
            assert_eq!(admitted.stock_root_translation(request,[raw[0],None]),raw[0]);
            assert_eq!(admitted.stock_root_translation(request,[None,None]),None);
            assert_eq!(admitted.stock_root_translation(IdleRunRequest{state:0,..request},raw),None);
            let a=GroundAlignedTransform {translation:[1.,2.,3.],rotation:[0.,0.,0.,1.]};
            let b=GroundAlignedTransform {translation:[5.,6.,7.],rotation:[0.,-0.6,0.,-0.8]};
            let entry=admitted.stock_root_transform(request,[Some(a),Some(b)]).unwrap();
            let angle=0.8_f32.acos()*0.25;
            assert_eq!(entry.translation,[2.,3.,4.]);
            assert!((entry.rotation[1]-angle.sin()).abs()<1e-6);
            assert!((entry.rotation[3]-angle.cos()).abs()<1e-6);
            assert_eq!(admitted.stock_root_transform(request,[None,Some(b)]),Some(b));
            assert_eq!(admitted.stock_root_transform(request,[None,None]),None);
            assert_eq!(admitted.stock_root_transform(IdleRunRequest{state:0,..request},
                [Some(a),Some(b)]),None);
            let long_branch=matches!(direction,BackLeft|BackRight);
            let clock=|name:&str|->Option<GroundClipClock>{
                if name==leaves[0][0] {Some(GroundClipClock{frames:11,fps:15.,looping:false})}
                else if name==leaves[1][0] {Some(GroundClipClock{
                    frames:if long_branch{14}else{11},fps:15.,looping:false})}else{None}
            };
            assert!(admitted.bind_entry(request,sid("run"),false,false,|_|None).is_none());
            let mut live=admitted.bind_entry(request,sid("run"),false,false,clock)
                .context("stock directional leaf clocks")?;
            let tick=1./30.;
            let outgoing=GroundGraphOwner{selector:direction.internal_selector(),generation:11};
            assert_eq!(live.candidate(&admitted),None);
            assert!(live.steady_departure(&admitted,outgoing).is_none());
            let [a,b]=live.tick(&admitted,sid("run"),false,false,17.*tick).unwrap();
            assert_eq!((a.0,a.1,b.0,b.1),(leaves[0][0],0.75,leaves[1][0],0.25));
            assert_eq!(a.2.before.routed_word(),0.);
            assert_eq!(b.2.before.routed_word(),0.);
            assert_eq!(live.candidate(&admitted),None);
            assert!(live.tick(&admitted,sid("walk"),false,false,tick).is_none());
            assert_eq!(live.candidate(&admitted),None);
            let [a,b]=live.tick(&admitted,sid("run"),false,false,2.*tick).unwrap();
            assert!(a.2.after.routed_word()>0.9);
            assert_eq!(b.2.after.routed_word()<0.9,long_branch);
            assert_eq!(live.candidate(&admitted),Some(0x4fbe_bb0e));
            let (steady,mut fade)=live.steady_departure(&admitted,outgoing)
                .context("real first directional clock admits ordinary run")?;
            assert_eq!(steady,GroundGraphOwner{selector:0x4fbe_bb0e,..outgoing});
            assert_eq!(fade.tick(0.15),Some([0.5;2]));
            assert_eq!(fade.tick(0.15),Some([1.;2]));
            assert!(live.steady_departure(&admitted,GroundGraphOwner{generation:0,..outgoing}).is_none());
            assert!(live.steady_departure(&admitted,steady).is_none());

            if matches!(direction,FrontLeft|FrontRight) {
                // Independent native handoff inputs, not the host's two
                // displayed roots or a newly chosen steady-state speed.
                let body=GroundCollisionBody{id:13,generation:outgoing.generation-1,
                    registered_position:[2.,0.5,3.],contact_offset:[0.;3]};
                let previous=GroundEntryVelocity::step(outgoing.selector,sid("run"),[1.,0.,0.],
                    [1.,0.,0.],4.,0.025).context("actual original directional +160/+180 law")?;
                let seed=GroundSteadyVelocitySeed::from_directional_handoff(&live,&admitted,outgoing,
                    outgoing,body,previous).context("same holder transfers native collision command word")?;
                let moved=GroundCollisionBody{registered_position:[20.,0.5,30.],..body};
                let measured=GroundTurnFacingGate{
                    word_7c:0,word_80:0,phase_70:0.,start_74:0.,end_78:0.,
                };
                let next=seed.first_step(steady,moved,sid("run"),4.,[0.,0.,1.],0.025,measured).unwrap();
                assert_eq!(previous.magnitude,1.375);
                assert_eq!(next.vector_160,[0.,0.,1.375],"do not recalculate +16 from resulting roots");
                assert!(seed.first_step(steady,GroundCollisionBody{id:14,..body},sid("run"),
                    4.,[0.,0.,1.],0.025,measured).is_none());
                assert!(GroundSteadyVelocitySeed::from_directional_handoff(&live,&admitted,outgoing,
                    steady,body,previous).is_none(),"stale or wrong publisher cannot hand off prior velocity");
                let foreign=GroundEntryVelocity::step(if direction==FrontRight{FrontLeft}else{FrontRight}
                    .internal_selector(),sid("run"),[1.,0.,0.],[1.,0.,0.],4.,0.025).unwrap();
                assert!(GroundSteadyVelocitySeed::from_directional_handoff(&live,&admitted,outgoing,
                    outgoing,body,foreign).is_none(),"correct magnitude from the wrong graph is not a receipt");
            } else {
                assert!(GroundEntryVelocity::step(outgoing.selector,sid("run"),[1.,0.,0.],
                    [1.,0.,0.],4.,0.025).is_none(),"rear entry does not use the front velocity law");
            }

            let run=RunTopology::read(&original)?;
            let base=GroundGraphOwner{selector:sid("*player-base*"),..outgoing};
            let mut move_ctrl=GroundMoveControlBirth::read(&PlayerGraph::read(&original)?)?.words;
            // Deliberately not the constructor default or outgoing clock.
            // Controlled input to detect conflating the two native ports.
            move_ctrl[8]=0.375;
            let mounted_clock=|name:&str|run.authored_leaves.iter().position(|n|n==name)
                .map(|i|GroundClipClock{frames:11+i,fps:15.,looping:true});
            let (incoming,mut fade,mut continued)=run.bind_steady_after_directional_run(&live,&admitted,
                outgoing,sid("run"),base,&move_ctrl,mounted_clock)
                .context("steady source preserves base phase, not outgoing leaf time")?;
            assert_eq!(incoming,steady);
            assert_eq!(fade.tick(0.15),Some([0.5;2]));
            let packet=GroundSteadyPacket{speed:0.,move_ctrl,
                leaf_weights:run.stock_child_weights(1.,move_ctrl).unwrap()};
            let mounted=continued.tick(&run,incoming,packet,0.1).context("first held run leaf clocks")?;
            assert!(mounted.iter().all(|leaf|leaf.sample.before.routed_word()==0.375));
            assert_ne!(mounted[0].sample.after,mounted[1].sample.after);
            let mut published=move_ctrl;
            assert!(continued.publish_phase_on_native_run(outgoing,base,&mut published).is_none());
            assert!(continued.publish_phase_on_native_run(incoming,
                GroundGraphOwner{generation:base.generation+1,..base},&mut published).is_none());
            assert_eq!(published,move_ctrl);
            let phase=mounted[0].sample.after.routed_word();
            let write=continued.publish_phase_on_native_run(incoming,base,&mut published)
                .context("stock active Run copies its actual move output to +48 and +108")?;
            assert_eq!(write,GroundSteadyPhasePublication{move_ctrl_30:phase,move_ctrl_6c:phase});
            let mut expected=move_ctrl;
            expected[8]=phase;
            assert_eq!(published,expected);
            let frozen=continued.release_sample(incoming);
            let fading=fade;
            assert!(continued.advance_bound_frame(&run,incoming,outgoing,packet,&mut fade,0.05).is_none());
            assert_eq!(continued.release_sample(incoming),frozen);
            assert_eq!(fade,fading);
            let actual=continued.advance_bound_frame(&run,incoming,base,packet,&mut fade,0.075)
                .context("actual run owns its packet, feedback and independent fade")?;
            assert!((actual.fade[0]-0.84375).abs()<1e-6 && actual.fade[0]==actual.fade[1]);
            assert_eq!(actual.feedback.move_ctrl_30,actual.leaves[0].sample.after.routed_word());
            assert!(run.bind_steady_after_directional_run(&live,&admitted,outgoing,sid("walk"),
                base,&move_ctrl,mounted_clock).is_none());
            assert!(run.bind_steady_after_directional_run(&live,&admitted,outgoing,sid("run"),
                GroundGraphOwner{generation:base.generation+1,..base},&move_ctrl,mounted_clock).is_none());
            assert!(run.bind_steady_after_directional_run(&live,&admitted,outgoing,sid("run"),
                outgoing,&move_ctrl,mounted_clock).is_none());
            let control=live.move_ctrl_release_word(&admitted).expect("actual shared first leaf phase");
            assert!(control.routed_word()>=0.9);
            assert!(matches!(stock_directional_ground_stop(direction.internal_selector(),
                control.routed_word(),None),Some(GroundDirectionalStop::Regular{..})));
            let exits=GroundExitTopology::read(&original)?;
            let mut brake=exits.bind_directional_brake(None,
                &admitted,&live,sid("run"),None,|name|
                (name=="move^idle2").then_some(GroundClipClock{frames:26,fps:15.,looping:false}))
                .context("stock regular running brake residence")?;
            assert_eq!(brake.name,"move^idle2");
            assert_eq!(brake.leaf.current().routed_word(),0.);
            assert_eq!(brake.entry_fade.tick(0.1),Some([0.5,0.5]));
            assert!(exits.brake_to_idle.candidate(brake.leaf.tick(0.4,None).unwrap()
                .after.routed_word()).is_none());
            assert_eq!(exits.brake_to_idle.candidate(brake.leaf.tick(0.2,None).unwrap()
                .after.routed_word()),Some(0xc8fe_bd1f));
            let wrong=if direction==FrontLeft{FrontRight}else{FrontLeft};
            let wrong_graph=IdleRunTopology::read(&original,wrong)?;
            assert_eq!(live.candidate(&wrong_graph),None);
            assert_eq!(live.move_ctrl_release_word(&wrong_graph),None);
        }
        let graph = PlayerGraph::read(&original)?;
        let (name, state, _) = BackRight.id();
        let params = graph.ptr(graph.state(name, state)? + 20)?;
        original[params + 12..params + 16].copy_from_slice(&0u32.to_be_bytes());
        assert!(IdleRunTopology::read(&original, BackRight).is_err());
        Ok(())
    }

    #[test]
    fn uc1_original_idle_run_direction_selects_alternate_only_with_both_native_gates() {
        let clip = WalkModeClip { primary: "primary".into(), alternate: "alternate".into(),
            walk: "walk".into() };
        for (a, b, clip_expected) in [
            (false, false, "primary"), (false, true, "primary"),
            (true, false, "primary"), (true, true, "alternate"),
        ] {
            assert_eq!(clip.selected(sid("run"), a, b), clip_expected);
            assert_eq!(clip.selected(sid("walk"), a, b), "walk");
            assert_eq!(clip.selected(sid("wade-waist"), a, b), "walk");
        }
    }

    #[test]
    #[ignore = "requires original UC1 external proto graph"]
    fn uc1_retail_run_brake_and_pivot_tracks_are_resident_candidates() -> Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let data=std::fs::read(disc.ancestors().nth(4).context("installed UC1")?.join(PATH))?;
        let exits=GroundExitTopology::read(&data)?;
        assert_eq!(exits.brake.selected(sid("run"),true,true),"move^idle2");
        assert_eq!(exits.brake.selected(sid("walk"),true,true),"walk^idle");
        assert_eq!(exits.pivot.selected(sid("run"),false,true),"move^turn-180^move");
        assert_eq!(exits.pivot.selected(sid("run"),true,true),"run^turn-180-slide^run");
        assert_eq!(exits.pivot.selected(sid("wade-waist"),true,true),"walk^180^walk");
        for (exit, threshold, fade, target) in [
            (&exits.brake_to_idle,0.3,2.,0xc8fe_bd1f),
            (&exits.pivot_to_run,0.9,0.1,0x4fbe_bb0e),
            (&exits.pivot_to_idle,0.3,0.2,0xc8fe_bd1f),
        ] {
            assert_eq!(exit.active_range,[threshold,100_000_000.]);
            assert_eq!(exit.fade,GroundTransitionFade{primary_span:fade,secondary_span:-1.,curve:0});
            assert_eq!(exit.candidate(threshold-0.01),None);
            assert_eq!(exit.candidate(threshold),Some(target));
        }
        let catalog=OrdinaryGroundGraphs::read(&data)?;
        let mut control=catalog.move_control_birth;
        assert_eq!(control.walk_clip,"bindpose-anim");
        assert_eq!(control.words[4],1.);
        assert_eq!(control.words.iter().filter(|&&x|x!=0.).count(),1);
        assert_eq!(control.entry_fence,GroundEntryFence::default());
        let change=GroundGaitChange::activate(sid("walk"),sid("*idle*")).context("stock walk setter")?;
        control.apply_gait(change);
        assert_eq!((control.walk_clip,control.words[4],control.words[15]),("walk",1.,1.));
        let wanted=catalog.animation_names();
        assert_eq!(wanted.len(),37);
        let direction=IdleRunDirection::FrontRight;
        let fr=catalog.entry(direction);
        let entry=IdleRunRequest{direction,state:direction.id().2,move_ctrl_2c:0.};
        let mut playing=fr.bind_entry(entry,sid("run"),false,false,|_|
            Some(GroundClipClock{frames:8,fps:15.,looping:false})).context("stock directional animation sources")?;
        let owner=GroundGraphOwner{selector:direction.internal_selector(),generation:7};
        let turn=catalog.early_turn_request(owner,&playing,0.5,-0.8,0,sid("run"))
            .context("early original direct turn request")?;
        assert_eq!(turn.selector,0xd3cc_3416);
        assert!(catalog.turn_for(turn).unwrap().turn.iter().all(|clip|wanted.contains(clip.as_str())));
        assert!(catalog.early_turn_request(owner,&playing,0.99,-0.02,0,sid("run")).is_none());
        assert!(catalog.early_turn_request(owner,&playing,0.5,-0.8,0,sid("walk")).is_none());
        assert!(catalog.early_turn_request(GroundGraphOwner{generation:0,..owner},
            &playing,0.5,-0.8,0,sid("run")).is_none());
        let _=playing.tick(fr,sid("run"),false,false,0.2).unwrap();
        assert!(catalog.early_turn_request(owner,&playing,0.5,-0.8,0,sid("run")).is_none(),
            "late physical release belongs to the independent regular stop");
        for direction in [IdleRunDirection::FrontLeft, IdleRunDirection::FrontRight,
            IdleRunDirection::BackLeft, IdleRunDirection::BackRight] {
            assert_eq!(catalog.entry(direction).direction, direction);
        }
        for c in [exits.brake.primary,exits.brake.walk,exits.pivot.primary,
            exits.pivot.alternate,exits.pivot.walk] {
            assert!(wanted.contains(c.as_str()),"{c} absent from installation-driven player residency");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires original UC1 graph and clear executable"]
    fn uc1_retail_steady_controller_ports_preserve_lean_owner_and_pace() -> Result<()> {
        let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(main.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (address,expected) in [
            (0x28ea40,0xc1bf_0044),(0x28ea44,0xc01e_8300),(0x28ea4c,0xc11e_8684),
            (0x28ea5c,0xc17e_82bc),(0x28ea6c,0xc0fe_8598),(0x28ea74,0xedad_0232),
            (0x28ea98,0xefec_59fa),(0x28eaec,0x8009_0060),(0x28eaf8,0xffe0_f850),
            (0x28eb6c,0xd3e9_0018),(0x28eb70,0xd1a9_0024),(0x28f678,0xd1a9_0018),
            (0x28f67c,0xd009_0024),(0x28743c,0x900b_0060),(0x28fdfc,0x912b_0060),
            (0x7952b0,6.0f32.to_bits()),(0x795634,0x3daa_aaab),
            (0x79526c,0.8f32.to_bits()),(0x795548,(-0.8f32).to_bits()),
        ] {
            assert_eq!(word(&elf,address-0x10000)?,expected,"retail lean producer {address:x}");
        }
        let path=main.ancestors().nth(4).context("installed UC1")?.join(PATH);
        let original=std::fs::read(path)?;
        let graphs=OrdinaryGroundGraphs::read(&original)?;
        let active=GroundGraphOwner{selector:sid("*run*"),generation:1};
        let turn=|value|GroundTurnDamper{value,derivative:0.};
        assert_eq!(turn(0.).lean_words(active,0),Some([0.,0.]));
        for rate in [-9.,-6.,-3.,3.,6.,9.] {
            let first=turn(rate).lean_words(active,0).unwrap();
            let flipped=turn(rate).lean_words(active,1).unwrap();
            let want=(rate.abs()/6f32).min(1.)*0.8;
            assert!((first[usize::from(rate<0.)]-want).abs()<1e-6);
            assert_eq!(first,[flipped[1],flipped[0]]);
            assert_eq!(turn(rate).lean_words(active,2),Some(first),"native +96 compares exactly one");
        }
        let input=GroundSpeedInput{power:1.,requested_mode:sid("run"),live_mode:sid("run"),
            walk_scale:1.,run_scale:1.,blends:[0.;3],turn_delta:0.,restrict_fast_mix:false};
        let mut words=graphs.move_control_birth.words;
        words[8]=0.375;
        let quiet=GroundSpeedDampers::default();
        let flat=GroundSlopePorts::default();
        let vote=GroundSupportState::native_birth(false);
        let stationary_turn=turn(0.);
        let run=graphs.run.prepare_steady_controllers(active,input,words,quiet,stationary_turn,flat,vote,0)
            .context("exact baseline speed and pose port output")?;
        assert!((run.speed-4.).abs()<1e-6);
        assert_eq!((run.move_ctrl[3],run.move_ctrl[4],run.move_ctrl[8]),(0.,1.,0.375));
        assert_eq!(run.leaf_weights,[1.,0.,0.,0.,0.,0.,0.,0.,0.]);
        let speed=GroundSpeedDampers{values:[0.5,0.],derivatives:[0.,0.]};
        let slope=GroundSlopePorts{plane:GroundSlopeDamper{value:-0.25,derivative:0.},stair:GroundSlopeDamper::default()};
        let modified=graphs.run.prepare_steady_controllers(active,input,words,speed,turn(3.),slope,vote,0)
            .context("separate lean, down-plane and pacing wires")?;
        assert!((modified.move_ctrl[2]-0.4).abs()<1e-6);
        assert_eq!(modified.move_ctrl[5],0.);
        assert_eq!(modified.move_ctrl[9..13],[0.,0.4375,0.,0.]);
        assert_eq!((modified.move_ctrl[3],modified.move_ctrl[4],modified.move_ctrl[8]),(0.49,1.1,0.375));
        assert!(modified.leaf_weights[2]==0. && modified.leaf_weights[3]>0. && modified.leaf_weights[5]>0.);
        assert!(modified.leaf_weights.iter().sum::<f32>()>1.,
            "preserve additive weights without normalizing into ordinary pose blend");
        assert!(graphs.run.prepare_steady_controllers(GroundGraphOwner{generation:0,..active},
            input,words,quiet,stationary_turn,flat,vote,0).is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires original UC1 clear executable"]
    fn uc1_retail_steady_slope_ports_keep_both_dampers_and_four_destinations() -> Result<()> {
        let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(main.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (address,expected) in [
            (0x2840c0,0x6c60_b041),(0x2840e4,0x901f_008c),(0x2841b8,0xec42_28bc),
            (0x2841bc,0xec21_287c),(0x2841c8,0x4bff_fc70),(0x2843b0,0x8809_0083),
            (0x284420,0xd168_0000),(0x284424,0xd1bf_0088),(0x284428,0x409e_0060),
            (0x284478,0xd009_0000),(0x28447c,0xd15f_008c),(0x2844cc,0xed80_3b3a),
            (0x2844dc,0xd19f_008c),(0x283ee8,0xd163_0038),(0x283f00,0xd003_0034),
            (0x283f3c,0xd163_0040),(0x283f4c,0xd003_003c),(0x283fd0,0xedad_0032),
            (0x283fd4,0xd1a3_0038),(0x284028,0xd1a3_0040),
            (0x7953e0,0.5f32.to_bits()),(0x795418,25.0f32.to_bits()),(0x795420,10.0f32.to_bits()),
        ] {
            assert_eq!(word(&elf,address-0x10000)?,expected,"retail slope receiver word {address:x}");
        }
        let pair=|first,second|GroundSlopePorts{plane:GroundSlopeDamper{value:first,derivative:0.},
            stair:GroundSlopeDamper{value:second,derivative:0.}};
        assert_eq!(pair(0.25,-0.25).graph_words(),Some([0.875,0.,0.,0.875]));
        assert_eq!(pair(-0.25,0.25).graph_words(),Some([0.,0.4375,0.875,0.]));
        assert_eq!(pair(1.3,-1.3).graph_words(),Some([1.,0.,0.,1.]));
        assert_eq!(pair(-1.4,1.4).graph_words(),Some([0.,0.5,1.,0.]));

        let owner=GroundGraphOwner{selector:sid("*run*"),generation:11};
        let mut contact=GroundSupportState::native_birth(false);
        let mut state=GroundSlopePorts::default();
        assert!(contact.accept_world_normal([0.,0.8,0.6],0x17));
        let rotation=[0.,0.,0.,1.];
        let free=state.from_owner(owner,0.025,rotation,contact).context("free slope")?;
        assert!(free[1]>0. && free[3]==0.);
        assert!(contact.accept_primary(Some(GroundSupportHit{native_pat:0x1017,normal_y:0.8})).is_none());
        let mut gated=GroundSlopePorts::default();
        let restricted=gated.from_owner(owner,0.025,rotation,contact).context("restricted slope")?;
        assert_eq!(free[1],restricted[1]);
        assert!(restricted[3]>0. && restricted[3]<restricted[1]);
        assert!(state.stair.derivative==0. && gated.stair.derivative<0.);
        let entering=gated.stair.value;
        assert!(contact.accept_primary(Some(GroundSupportHit{native_pat:0x17,normal_y:0.8})).is_none());
        assert!(gated.from_owner(owner,0.025,rotation,contact).is_some());
        assert_ne!(gated.stair.value,entering,"clearing PAT keeps independent residual and derivative");
        let unchanged=gated;
        assert!(gated.from_owner(GroundGraphOwner{generation:0,..owner},0.025,rotation,contact).is_none());
        assert_eq!(gated,unchanged);
        assert_eq!(gated.from_owner(GroundGraphOwner{selector:sid("*idle*"),..owner},0.025,rotation,contact),
            Some([0.;4]));
        assert_eq!(gated,GroundSlopePorts::default());
        Ok(())
    }

    #[test]
    #[ignore = "requires original UC1 proto graph"]
    fn uc1_retail_fr_to_steady_retains_an_independently_advancing_outgoing_clock() -> Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let data=std::fs::read(disc.ancestors().nth(4).context("installed UC1")?.join(PATH))?;
        let graphs=OrdinaryGroundGraphs::read(&data)?;
        let direction=IdleRunDirection::FrontRight;
        let entry=graphs.entry(direction);
        let request=IdleRunRequest{direction,state:direction.id().2,move_ctrl_2c:0.};
        let owner=GroundGraphOwner{selector:direction.internal_selector(),generation:8};
        let base=GroundGraphOwner{selector:sid("*player-base*"),..owner};
        let mut old=entry.bind_entry(request,sid("run"),false,false,
            |name|Some(GroundClipClock{frames:if name=="idle^move-b"{17}else{27},fps:15.,looping:false}))
            .context("exact sole original FR source route with directed clocks")?;
        let period=GroundLeafPhase::period(17,15.).context("first directed clock's native period")?;
        old.tick(entry,sid("run"),false,false,period*0.91).context("qualifying original first leaf")?;
        let at=old.move_ctrl_release_word(entry).unwrap().routed_word();
        assert!((0.9..1.).contains(&at));
        let move_ctrl=graphs.move_control_birth.words;
        let (active,mut fade,mut live)=graphs.run.bind_steady_after_directional_run(&old,entry,owner,
            sid("run"),base,&move_ctrl,|_|Some(GroundClipClock{frames:11,fps:15.,looping:true}))
            .context("original independent phase and fade")?;
        let packet=GroundSteadyPacket{speed:0.,move_ctrl,
            leaf_weights:graphs.run.stock_child_weights(1.,move_ctrl).unwrap()};
        assert!(live.advance_from_flat_fr(&graphs.run,active,base,&mut old,entry,
            GroundGraphOwner{generation:9,..owner},packet,&mut fade,0.025).is_none());
        assert_eq!(old.move_ctrl_release_word(entry).unwrap().routed_word(),at);
        assert_eq!(live.release_sample(active).unwrap().routed_word(),0.);
        let (first,prior)=live.advance_from_flat_fr(&graphs.run,active,base,&mut old,entry,
            owner,packet,&mut fade,0.025).context("retained independent source sample")?;
        let (clip,prior)=prior.context("old leaf remains active during the new fade")?;
        assert_eq!(clip,"idle^move-b");
        assert_eq!(prior.before.routed_word(),at);
        assert!(prior.after.routed_word()>at);
        assert_eq!(first.leaves[0].sample.before.routed_word(),0.);
        assert_eq!(first.feedback.move_ctrl_30,first.leaves[0].sample.after.routed_word());
        let (last,prior)=live.advance_from_flat_fr(&graphs.run,active,base,&mut old,entry,
            owner,packet,&mut fade,0.3).context("authored .3s separate retirement")?;
        assert_eq!(last.fade,[1.,1.]);
        assert!(prior.is_none());
        Ok(())
    }

    #[test]
    fn ground_dual_contact_filter_uses_signed_score_q15_and_slot_order() {
        let make = |slot: u16, normal: [i16; 3], surface: u16, score: f32| {
            let mut row = [0u8; 0x20];
            for (at, word) in [0,2,4].into_iter().zip(normal) {
                row[at..at+2].copy_from_slice(&word.to_be_bytes());
            }
            row[6..8].copy_from_slice(&surface.to_be_bytes());
            row[14..16].copy_from_slice(&slot.to_be_bytes());
            row[28..32].copy_from_slice(&score.to_be_bytes());
            GroundDualContactRow::read(row)
        };
        let edge = make(0, [-32768, 0, 0], 0x17, -0.0005).unwrap();
        let rows = [
            make(0, [-32768, 0, 0], 0x4444, f32::from_bits(0xba83_126f)).unwrap(),
            make(0, [0, 32767, 0], 0x1234, 0.9).unwrap(), // flat deck, neutral dot
            edge,
            make(0, [-2000, 0, 0], 0x9999, -0.0005).unwrap(), // strict tie
            make(0, [32767, 0, 0], 0x7777, 0.95).unwrap(), // outward
            make(1, [-32768, 0, 0], 0x8000, -0.0009).unwrap(),
        ];
        assert_eq!(select_ground_dual_contact_rows([1., 0., 0.], &rows),
            Some([Some(edge), Some(rows[5])]));
        assert_eq!(select_ground_dual_contact_rows([0.; 3], &rows), Some([None; 2]));
        assert_eq!(select_ground_dual_contact_rows([f32::MIN_POSITIVE, 0., 0.], &rows), None);
        assert_eq!(select_ground_dual_contact_rows([1., 0., 0.], &[rows[5], edge]), None);
        assert!(make(2, [-1, 0, 0], 0, 0.).is_none());
        assert!(make(0, [-1, 0, 0], 0, f32::NAN).is_none());
    }

    #[test]
    #[ignore = "requires original clear UC1 executable"]
    fn uc1_retail_dual_contact_selection_reads_exact_ordered_q15_fields() -> Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (at, w) in [
            (0x301D78,0xa009_000e), (0x301DB4,0x13e3_028c), (0x301DD0,0x1000_024e),
            (0x301DE8,0x100f_034a), (0x301E5C,0xa01d_0006), (0x301F34,0x912b_0000),
            (0x7993EC,0x1001_cde0),
        ] { assert_eq!(word(&elf,at-0x10000)?,w,"original dual contact producer/reducer {at:x}"); }
        assert_eq!(word(&elf,0x7c0000+0x1cde0)?,0xba83_126f);
        Ok(())
    }

    #[test]
    #[ignore = "requires original clear UC1 executable"]
    fn uc1_retail_run_damper_uses_original_game_clock_and_distinct_sprint_stamp() -> Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (at, w) in [
            (0x28EA30,0x837e_82a0),(0x28EDA4,0x4829_435d),(0x28EDB0,0x419e_0808),
            (0x28EDB4,0xc13b_0000),(0x2829D8,0xf81b_0068),(0x28EE0C,0xe81f_0068),
            (0x28EE14,0x409e_0324),(0x79cfb0-32096,0x1018_b044),(0x7afcf8-32768,0x1071_6598),
        ] { assert_eq!(word(&elf,at-0x10000)?,w,"original game clock/sprint gate {at:x}"); }
        for (at,w) in [(0x100a8728,sid("run")),(0x100a872c,1_f32.to_bits()),
            (0x100a8730,1_f32.to_bits()),(0x100a8738,sid("run"))] {
            assert_eq!(word(&elf,at-0x10000000+0x7c0000)?,w,"original cold Run/Walk tunable {at:x}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires original clear UC1 executable"]
    fn uc1_retail_normal_run_ports_have_distinct_speed_and_turn_owners() -> Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (at,w) in [
            (0x28F1B8,0xc19f_0074),(0x28F1C0,0xc01f_007c),(0x28F1CC,0x8149_0048),
            (0x28F1D4,0xffed_032e),(0x28F280,0xec00_6b3a),(0x28F28C,0x4bff_fcd0),
            (0x28EF74,0xd009_0020),(0x28EF88,0xec00_02f2),(0x28EF8C,0xd009_001c),
            (0x28F314,0x391f_0030),(0x28F31C,0x393f_0090),(0x28F330,0x7fe0_40ce),
            (0x28F334,0x7fa0_48ce),(0x28F464,0xd3ff_0044),(0x28EB78,0x391f_0090),
            (0x28EB7C,0x395f_0030),(0x28EBA8,0x7fa0_51ce),(0x285D64,0x7c00_49ce),
            (0x29024C,0x4bff_5545),(0x79cfb0-31728,0x3f99_999a),(0x79cfb0-31720,0x3f7a_e148),
        ] {assert_eq!(word(&elf,at-0x10000)?,w,"source-separated Run port and turn owner {at:x}");}
        let input=[0.72,0.43];
        let ports=GroundMoveFactors::from_normal_run_dampers(input).context("original port source")?;
        assert_eq!(ports.payload_1c,0.72_f32*0.98_f32);
        assert_eq!(ports.payload_20,0.72_f32.mul_add(1.2,1.-0.72_f32));
        assert_eq!(GroundMoveFactors::write(1.,sid("run"),sid("run"),1.,input),Some(ports));
        assert_eq!(GroundMoveFactors::write(5.5,sid("run"),sid("run"),1.,input),Some(ports));
        assert_ne!(GroundMoveFactors::write(1.,sid("run"),sid("walk"),1.,input),Some(ports));
        Ok(())
    }

    #[test]
    #[ignore = "requires original clear UC1 executable"]
    fn uc1_retail_ordinary_ground_facing_preserves_signed_residual()->Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (at,w) in [(0x285A68,0xedbd_4828),(0x285A84,0xec1f_6828),(0x285A88,0xfc00_6b2e),
            (0x285ABC,0xff9d_0000),(0x285AC0,0x419d_01c8),(0x285C88,0xefdd_f028),
            (0x285CA8,0x484d_6db9),(0x285D0C,0x484d_6d55),(0x285D64,0x7c00_49ce),
        ] {assert_eq!(word(&elf,at-0x10000)?,w,"signed original orientation path {at:x}");}
        let owner=GroundGraphOwner{selector:sid("*run*"),generation:41};
        let target=glam::Vec3::new(0.02_f32.sin(),0.,0.02_f32.cos()).to_array();
        let normal=GroundTurnFacing::bind_owner(owner.selector,owner,target,-2.,
            GroundFacingLimit::OrdinaryStep).unwrap();
        let mut early=GroundTurnFacing{limit:GroundFacingLimit::EarlyTurnStep,..normal};
        let mut facing=normal;
        let g=GroundTurnFacingGate{word_7c:0,word_80:1,phase_70:0.,start_74:0.,end_78:0.};
        let base=glam::Vec3::Z.to_array();
        let (next,_)=facing.advance(owner,base,g,0.026,1.).context("original signed extrapolation")?;
        let angle=original_ground_acos(target[2]).unwrap();
        let (remaining,derivative)=ground_spring(angle,-2.,0.026,11.,0.,false);
        assert!(remaining<0.);
        assert!((next[0].atan2(next[2])-(angle-remaining)).abs()<4e-6);
        assert_eq!(facing.derivative,derivative);
        assert!(early.advance(owner,base,g,0.026,1.).is_none(),"independent early-turn branch unchanged");
        Ok(())
    }

    #[test]
    #[ignore = "requires original clear UC1 executable"]
    fn uc1_retail_ground_birth_stamps_three_direction_words_from_actor_rotation()->Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        assert_eq!(word(&elf,0x100a87bc-0x100a0000+0x860000)?,0x7b8bf8);
        assert_eq!(word(&elf,0x7b8bf8-0x10000)?,0x284878);
        for (at,w) in [(0x284C68,0x391f_0090),(0x284CA0,0xedad_4b7a),
            (0x284CC0,0xedad_033a),(0x284CF8,0x7c00_41ce),(0x284D00,0x7c00_b1ce),
            (0x284D04,0x7c00_51ce),(0x284D08,0x9167_0000),(0x284D0C,0x93bf_0044),
            (0x284D14,0x93bf_00d8),(0x7953B8,(-2_f32).to_bits()),
        ] {assert_eq!(word(&elf,at-0x10000)?,w,"normal Ground activation at {at:x}");}
        let q=glam::Quat::from_euler(glam::EulerRot::YXZ,0.3,-0.15,0.2);
        let birth=GroundControllerAxisBirth::from_old_player_rotation(q.to_array()).unwrap();
        assert_eq!(birth.previous_30,birth.facing_90);
        assert_eq!(birth.desired_c0,birth.facing_90);
        assert!(((q*glam::Vec3::Z)-glam::Vec3::from_array(birth.facing_90)).length()<3e-7);
        assert!(birth.facing_90[1]>0.);
        assert!(GroundControllerAxisBirth::from_old_player_rotation([0.,0.,0.,0.]).is_none());
        assert!(GroundControllerAxisBirth::from_old_player_rotation([0.,0.,0.,f32::NAN]).is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires original clear UC1 executable"]
    fn uc1_retail_type_e_sphere_margin_separates_horizon_and_geometry() -> Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        // +92 is the parent command's horizon, read separately by 5F68C0.
        // The Type-E path's radius-W staging adds its own .01 vector;
        // it reaches two block bounds tests and the 5FDCB8/BC near-cut
        // comparisons before PAT/normal output, not the +92 horizon.
        for (at, w) in [
            (0x5D7A9C,0xec00_0828),(0x5D7ABC,0xd009_005c),
            (0x5F68C0,0x3929_005c),(0x5F878C,0x1042_c9c6),(0x5F87A8,0x1042_c1c6),
            (0x5F6998,0x1143_128c),(0x5F69A4,0x116a_580a),
            (0x5FDCB8,0x11a0_72c6),(0x5FDCBC,0x1180_f2c6),
            (0x7b34a8-32500,0x1006_9b70),
        ] { assert_eq!(word(&elf,at-0x10000)?,w,"original Type-E horizon or geometric staging {at:x}"); }
        for i in 0..4 { assert_eq!(word(&elf,0x7c0000+0x69b70+4*i)?,0x3c23_d70a); }
        Ok(())
    }

    #[test]
    #[ignore = "requires original clear UC1 executable"]
    fn uc1_retail_steady_velocity_uses_last_published_word_and_current_body_axis() -> Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (at,w) in [
            (0x284F48,0x8148_0080),(0x284F54,0x394a_0010),(0x284F6C,0x7c20_50ce),
            (0x28501C,0x8003_0080),(0x285028,0x8003_007c),(0x28503C,0x381f_00b4),
            (0x28504C,0xc99e_8000),(0x2850AC,0x391f_0090),(0x2850C8,0x393f_00a0),
            (0x2856F0,0xefff_0372),(0x2856F4,0xefde_0332),(0x795454,15_f32.to_bits()),
            (0x795428,0x38d1_b717),(0x2852bc,0xd01f_00b4),
            (0x2ddfa0,0x3923_0010),(0x2ddfa4,0x7c40_49ce),
            (0x2e0d40,0x3943_0010),(0x2e0d60,0x7d00_50ce),(0x2e0e58,0x1048_106e),
            (0x2e0c50,0x4bff_fda1),(0x2de8e0,0x9125_0004),(0x2de8e8,0x9165_0008),
        ] {assert_eq!(word(&elf,at-0x10000)?,w,"original steady velocity word {at:x}");}
        let live=GroundGraphOwner{selector:sid("*run*"),generation:23};
        let gate=GroundTurnFacingGate{word_7c:0,word_80:1,phase_70:0.5,start_74:0.2,end_78:0.8};
        let run=|from,dt,words|GroundSteadyVelocity::step(live,sid("run"),from,
            4.,[0.,0.,2.],[1.,0.,0.],dt,words).unwrap();
        assert_eq!(run(1.,0.05,gate).vector_160,[1.75,0.,0.]);
        assert_eq!(run(8.,0.5,gate).vector_160,[4.,0.,0.]);
        let measured=GroundTurnFacingGate{word_80:0,..gate};
        assert_eq!(run(4.,0.5,measured).vector_160,[2.,0.,0.]);
        let blend=GroundTurnFacingGate{word_7c:1,..measured};
        assert!((run(4.,0.5,blend).scalar_180-3.).abs()<1e-6);
        let joined=GroundTurnFacingGate{start_74:0.6,end_78:0.6,..blend};
        let offset=run(4.,0.5,joined);
        assert_eq!(offset.window_start_74,0.6-f32::from_bits(0x38d1_b717));
        assert_eq!(offset.scalar_180,2.);
        assert!(GroundSteadyVelocity::step(GroundGraphOwner{generation:0,..live},sid("run"),
            1.,4.,[0.;3],[1.,0.,0.],0.05,gate).is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires original UC1 graph and clear executable"]
    fn uc1_retail_steady_release_uses_first_move_phase_and_original_foot_side() -> Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (address,expected) in [
            (0x28d470,0x6c60_b041),(0x28d474,0x2f80_bb0e),(0x28d478,0x419e_0c30),
            (0x28f07c,0x6c60_b041),(0x28f080,0x2f80_bb0e),(0x28f084,0x419e_07bc),
            (0x28f88c,0x8063_0010),(0x28f894,0x786b_0020),(0x28f8a4,0xc3eb_0070),
            (0x28f95c,0x8063_0010),(0x28f964,0xd3e9_006c),(0x28f968,0xd3e9_0030),
            (0x28e120,0x3800_0000),(0x28e128,0x900a_0044),(0x28e194,0xc01e_8388),
            (0x28e198,0xc1a9_0070),(0x28e1a0,0x419c_0010),(0x28e1a4,0xc01e_8534),
            (0x28e1ac,0x419c_002c),(0x28e1bc,0x4802_95b5),(0x28e1c4,0x6864_0001),
            (0x28e1d0,0x4802_9471),(0x28e238,0x3d20_9951),(0x28e240,0x6129_941e),
            (0x28e24c,0xd00b_000c),(0x28e254,0x900b_0008),(0x28e264,0x900b_0010),
            (0x795338,0.1f32.to_bits()),(0x7954e4,0.6f32.to_bits()),(0x794fd8,0.2f32.to_bits()),
        ] {
            assert_eq!(word(&elf,address-0x10000)?,expected,"retail steady phase/brake word {address:x}");
        }
        let original=std::fs::read(disc.ancestors().nth(4).context("installed UC1")?.join(PATH))?;
        let graphs=OrdinaryGroundGraphs::read(&original)?;
        let owner=GroundGraphOwner{selector:sid("*run*"),generation:9};
        let frame=|_:&str| Some(GroundClipClock{frames:11,fps:15.,looping:true});
        let brake_clip=|name:&str| (name=="move^idle2")
            .then_some(GroundClipClock{frames:26,fps:15.,looping:false});
        for (phase,flip) in [(0.0,true),(0.09999,true),(0.1,false),(0.35,false),
            (0.59999,false),(0.6,true),(0.95,true)] {
            let steady=graphs.run.bind_steady(owner,phase,frame).context("exact steady release path")?;
            for mirror in 0..2 {
                let mut stopped=graphs.exits.bind_steady_brake(&steady,owner,sid("run"),GroundOrdinaryIntent::GoIdle,
                    mirror,brake_clip).context("owner-backed ordinary steady release")?;
                assert_eq!((stopped.mirror,stopped.owner.selector,stopped.owner.generation),
                    (mirror^u32::from(flip),sid("*run-idle*"),owner.generation));
                let base=GroundGraphOwner{selector:sid("*player-base*"),..owner};
                assert_eq!(graphs.exits.brake_control_block_word(stopped.owner,base),Some(1));
                assert_eq!(graphs.exits.brake_control_block_word(owner,base),None);
                assert_eq!(graphs.exits.brake_control_block_word(stopped.owner,
                    GroundGraphOwner{generation:base.generation+1,..base}),None);
                assert_eq!(stopped.playback.leaf.current().routed_word(),0.);
                assert_eq!(stopped.playback.entry_fade.tick(0.1),Some([0.5;2]));
                assert_eq!(stopped.playback.entry_fade.tick(0.1),Some([1.;2]));
                assert!(!stopped.playback.short && !stopped.playback.to_idle);
                assert!(stopped.playback.idle_handoff.candidate(0.3).is_some());
            }
            let stale=GroundGraphOwner{generation:10,..owner};
            assert!(steady.release_sample(stale).is_none());
            assert!(graphs.exits.bind_steady_brake(&steady,stale,sid("run"),GroundOrdinaryIntent::GoIdle,
                0,brake_clip).is_none());
            assert!(graphs.exits.bind_steady_brake(&steady,owner,sid("walk"),GroundOrdinaryIntent::GoIdle,
                0,brake_clip).is_none());
            assert!(graphs.exits.bind_steady_brake(&steady,owner,sid("run"),GroundOrdinaryIntent::Retain,
                0,brake_clip).is_none());
        }
        Ok(())
    }

    #[test]
    fn uc1_ground_directional_stop_preserves_all_three_native_admission_results() {
        use GroundDirectionalStop::*;
        let evaluate=stock_directional_ground_stop;
        let threshold=0.866_025_4;
        for direction in [IdleRunDirection::FrontLeft,IdleRunDirection::FrontRight,
            IdleRunDirection::BackLeft,IdleRunDirection::BackRight]
        {
            let selector=direction.internal_selector();
            assert_eq!(evaluate(selector,0.,Some((1.,threshold))),
                Some(Short{selector:0xa61f_b0fc,explicit_packet:[u32::MAX,0x3ecc_cccd,0xbf80_0000,0]}));
            assert_eq!(evaluate(selector,0.2,None),
                Some(Regular{selector:0x9951_941e,explicit_packet:[u32::MAX,0x3e4c_cccd,0xbf80_0000,0]}));
            for dot in [-1.,0.,threshold] {
                assert_eq!(evaluate(selector,0.,Some((dot,threshold))),Some(RequestTurn));
            }
            assert_eq!(evaluate(selector,f32::NAN,None),None);
            assert_eq!(evaluate(selector,0.,None),None,"cannot choose early stop without owned heading");
        }
        assert_eq!(evaluate(0x4fbe_bb0e,0.,None),None,"steady run owns a distinct path");
    }

    #[test]
    #[ignore = "requires original UC1 external proto graph and clear executable"]
    fn uc1_retail_regular_idle_return_requires_real_logical_request_and_phase() -> Result<()> {
        let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let root=main.ancestors().nth(4).context("stock UC1")?;
        let graphs=OrdinaryGroundGraphs::read(&std::fs::read(root.join(PATH))?)?;
        let owner=GroundGraphOwner{selector:sid("*run-idle*"),generation:1};
        let threshold=GroundLeafPhase::at(0.3).unwrap();
        let before=GroundLeafPhase::at(0.29).unwrap();
        for request in [0,sid("*idle*"),sid("run")] {
            assert!(graphs.regular_idle_return(owner,request,threshold).is_none());
        }
        assert!(graphs.regular_idle_return(owner,sid("idle"),before).is_none());
        assert!(graphs.regular_idle_return(GroundGraphOwner{generation:0,..owner},
            sid("idle"),threshold).is_none());
        assert!(graphs.regular_idle_return(GroundGraphOwner{selector:sid("*run-idle-short*"),..owner},
            sid("idle"),threshold).is_none());
        let mut fade=graphs.regular_idle_return(owner,sid("idle"),threshold).context("mounted idle handoff")?;
        assert_eq!(fade.tick(0.),Some([0.;2]));
        assert_eq!(fade.tick(1.),Some([0.5;2]));
        assert_eq!(fade.tick(1.),Some([1.;2]));
        let short=GroundGraphOwner{selector:sid("*run-idle-short*"),..owner};
        assert!(graphs.short_idle_return(owner,sid("idle"),threshold).is_none());
        assert!(graphs.short_idle_return(short,sid("idle"),before).is_none());
        let mut short_fade=graphs.short_idle_return(short,sid("idle"),threshold)
            .context("mounted distinct short-to-idle candidate")?;
        assert_eq!(short_fade.tick(0.),Some([0.;2]));
        assert_eq!(short_fade.tick(1.),Some([0.5;2]));
        assert_eq!(short_fade.tick(1.),Some([1.;2]));
        let elf=std::fs::read(main.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (at,expected) in [(0x79bcbc,0x100a_b288),(0x7bbea0,0x0036_ccf8),
            (0x29109c,0x4bff_bea5),(0x28d360,0x93e9_0004),
            (0x36cd68,0x9009_0004),(0x36cd6c,0x93a9_0008)] {
            assert_eq!(word(&elf,at-0x10000)?,expected,"retail idle command receipt {at:x}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires original UC1 external proto graph and clear executable"]
    fn uc1_retail_directional_stop_reads_original_short_leaf_and_consumer() -> Result<()> {
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let mut data=std::fs::read(disc.ancestors().nth(4).context("installed UC1")?.join(PATH))?;
        let stop=GroundShortBrakeTopology::read(&data)?;
        let take=stop.initial_phase.routed_word();
        assert_eq!(take,0.28);
        assert_eq!(stop.clip.selected(sid("run"),true,true),"move^idle2");
        assert_eq!(stop.clip.selected(sid("walk"),false,false),"walk^idle");
        assert_eq!(stop.to_idle.candidate(take),None);
        assert_eq!(stop.to_idle.candidate(0.3),Some(0xc8fe_bd1f));
        let installed=OrdinaryGroundGraphs::read(&data)?;
        let entry=installed.entry(IdleRunDirection::FrontRight);
        assert!(installed.short_brake.is_some());
        let direction=IdleRunDirection::FrontRight;
        let request=IdleRunRequest{direction,state:direction.id().2,move_ctrl_2c:0.};
        let clock=|name:&str|match name {
            "idle^move-b" | "idle^move-r" => Some(GroundClipClock{frames:11,fps:15.,looping:false}),
            "move^idle2" => Some(GroundClipClock{frames:26,fps:15.,looping:false}),
            _=>None,
        };
        let mut held=entry.bind_entry(request,sid("run"),false,false,clock)
            .context("original early FR branch")?;
        held.tick(entry,sid("run"),false,false,0.125).context("early active playback")?;
        assert!(installed.exits.bind_directional_brake(Some(&stop),entry,&held,sid("run"),None,clock).is_none());
        assert!(installed.exits.bind_directional_brake(Some(&stop),entry,&held,sid("run"),Some(0.6),clock).is_none(),
            "a short misaligned stop goes to native RequestTurn, not a forced brake");
        let mut brake=installed.exits.bind_directional_brake(Some(&stop),entry,&held,sid("run"),Some(1.),clock)
            .context("native short-stop direct request from the loaded FR clock")?;
        assert_eq!((brake.name.as_str(),brake.leaf.current().routed_word()),("move^idle2",0.28));
        assert_eq!(brake.entry_fade.tick(0.2),Some([0.5,0.5]));
        assert_eq!(brake.entry_fade.tick(0.2),Some([1.,1.]));
        let graph=PlayerGraph::read(&data)?;
        let at=graph.state("*run-idle-short*","run-idle-short")?;
        let args=graph.ptr(at+20)?;
        data[args+4..args+8].copy_from_slice(&0u32.to_be_bytes());
        assert!(GroundShortBrakeTopology::read(&data).is_err(),"losing the exact initializer cannot substitute phase zero");
        let elf=std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        for (address,expected) in [
            (0x28d098,0x8169_0070),(0x28d0a4,0x8149_005c),(0x28d4f8,0xc009_0070),
            (0x28d500,0x409c_01c4),(0x28d5d0,0x409d_001c),(0x28d5d8,0xc03e_8630),
            (0x28d5e8,0x419d_095c),(0x28d5f4,0x4bff_f1d5),(0x28d734,0xd3eb_000c),
            (0x28dfa0,0x801e_83b4),(0x28dfa8,0xc01e_83b8),(0x28dfb8,0xd00b_000c),
            (0x28dfd0,0x900b_0010),(0x187a4,0x38c9_000c),(0x187bc,0x816a_0048),
            (0x79bcbc,0x100a_b288),(0x36cda8,0x8149_0044),(0x36f96c,0x7cdb_3378),
            (0x36fa48,0x7b69_0020),(0x36fa5c,0x4801_3555),
            (0x289cf8,0x8149_0020),(0x2840c0,0x6c60_b041),(0x2840c8,0x419e_0108),
            (0x2840e4,0x901f_008c),(0x2840e8,0x901f_0088),(0x2841c8,0x4bff_fc70),
            (0x283fa4,0xd163_0034),
            (0x57d64,0x892a_0005),(0x57d98,0x892a_0006),(0x57ddc,0x4870_6f05),
            (0x1a010,0x9169_0004),(0x3723b4,0x9065_0000),(0x372818,0xc01f_0068),
            (0x37281c,0xd01f_01e8),(0x794fd8,0x3e4c_cccd),(0x795368,0x3ecc_cccd),
            (0x7955e0,0x3f06_0a92),
        ] {
            assert_eq!(word(&elf,address-0x10000)?,expected,"original selective brake owner at {address:x}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "uses the installed original UC1 navigation within its pose graph"]
    fn uc1_original_logical_run_search_uses_only_live_first_hop_priority() -> Result<()> {
        use IdleRunDirection::*;
        let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("ND_UC1_MAIN")?);
        let path=main.ancestors().nth(4).context("original game")?.join(PATH);
        let data=std::fs::read(path)?;
        let routes=GroundRoutes::read(&PlayerGraph::read(&data)?)?;
        let idle=sid("*idle*");let run=sid("run");
        let ids=[FrontRight,FrontLeft,BackLeft,BackRight].map(IdleRunDirection::internal_selector);
        let start=routes.records.iter().find(|r|r.0==idle).unwrap();
        assert_eq!(routes.records.len(),721);
        assert_eq!(routes.records.iter().map(|r|r.2.len()).sum::<usize>(),1298);
        assert_eq!(start.2[..4].iter().map(|e|routes.records[e.0].0).collect::<Vec<_>>(),ids);
        assert!(start.2.iter().all(|e|routes.records[e.0].1!=run));
        assert_eq!(routes.successor(idle,run,&ids),Some(ids[0]));
        assert_eq!(routes.successor(idle,run,&[ids[3]]),Some(ids[3]));
        assert_eq!(routes.successor(idle,run,&[ids[2],ids[1]]),Some(ids[1]));
        assert_eq!(routes.successor(idle,run,&[sid("*not-a-live-neighbor*")]),Some(ids[0]));
        assert_eq!(routes.successor(idle,sid("idle"),&ids),None);
        let graphs=OrdinaryGroundGraphs::read(&data)?;
        let source=GroundGraphOwner {selector:idle,generation:19};
        let (direct,fade)=graphs.initial_run_offer(source,GroundRunKick::RetireAndRequestRun,None,0.25)
            .context("stock logical go-run offer")?;
        assert_eq!((direct.direction,direct.move_ctrl_2c),(FrontRight,0.25));
        assert_eq!(fade.progress,[0.,0.]);
        let directional=IdleRunRequest {direction:BackLeft,state:BackLeft.id().2,move_ctrl_2c:0.75};
        let (by_actor,_)=graphs.initial_run_offer(source,GroundRunKick::DirectionalIdleRun,
            Some(directional),0.25).context("stock directional offer")?;
        assert_eq!(by_actor,directional);
        assert!(graphs.initial_run_offer(source,GroundRunKick::KeepPending,Some(directional),0.25).is_none());
        Ok(())
    }

    #[test]
    #[ignore="uses the installed UC1 authored angular turn-phase links"]
    fn uc1_retail_turn_phase_keeps_original_coefficient_while_heading_changes() -> Result<()> {
        let main = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("ND_UC1_MAIN")?);
        let usrdir=main.ancestors().nth(2).context("installed UC1 USRDIR")?;
        let graph=std::fs::read(main.ancestors().nth(4).context("installed UC1 root")?.join(PATH))?;
        let topology=GroundIdleTurnTopology::read(&graph,IdleRunDirection::FrontRight)?;
        let request=GroundIdleTurnRequest::from_native_dots(0.5,-0.8,0).context("front-right turn")?;
        let old=GroundGraphOwner{selector:request.selector,generation:7};
        let clock=|name:&str| topology.turn.iter().any(|n|n==name).then_some(
            GroundClipClock{frames:8,fps:15.,looping:false});
        let mut previous=0.;
        for (i,heading) in [0.5,0.8,0.95,0.99,1.].into_iter().enumerate() {
            let (pair,offer)=topology.sample_turn_by_orientation(request,old,heading,clock)
                .context("orientation-bound native turn sample")?;
            let [(left,a,t),(right,b,u)]=pair;
            assert_eq!([left,right],topology.turn.each_ref().map(String::as_str));
            assert_eq!([a,b],[1.-request.clip_mix,request.clip_mix]);
            assert_eq!(t,u);
            if i==0 {
                assert!((t*15./7.-request.controller_angle_remainder).abs()<1e-6);
            } else {
                assert!(t>previous);
            }
            previous=t;
            if let Some(offer)=offer {
                assert!(t*15./7.>=0.9);
                assert!(offer.commit(GroundGraphOwner{generation:8,..old},None,|_|true).is_none());
                let (_,fade)=offer.commit(old,None,|id|id==topology.to_settle.target_selector)
                    .context("owned original settle handoff")?;
                assert_eq!(fade.progress,[0.;2]);
            } else {
                assert!(t*15./7.<0.9);
            }
            if i==4 {assert_eq!(t,7./15.);}
        }
        assert!(topology.sample_turn_by_orientation(request,GroundGraphOwner{generation:0,..old},1.,clock).is_none());
        assert!(topology.sample_turn_by_orientation(request,old,1.,|_|None).is_none());

        let (_,offer)=topology.sample_turn_by_orientation(request,old,1.,clock)
            .context("original turn at aligned end")?;
        let offer=offer.context("original settle is eligible")?;
        let settle_clock=|name:&str|topology.settle.iter().any(|clip|clip==name).then_some(
            GroundClipClock{frames:6,fps:15.,looping:false});
        let mut settle=topology.bind_settle(request,old,offer,settle_clock)
            .context("stock settle transition with correct old weak registration")?;
        let settle_owner=GroundGraphOwner{selector:topology.to_settle.target_selector,..old};
        assert!(settle.tick(&topology,old,0.).is_none());
        let (mix,start,posted)=settle.tick(&topology,settle_owner,0.).unwrap();
        assert_eq!(mix,0.);
        assert_eq!(start.map(|(n,_,_)|n),topology.settle.each_ref().map(String::as_str));
        assert!(start.iter().all(|(_,_,phase)|phase.source_seconds==0.) && posted.is_none());
        let (mid_mix,mid,_)=settle.tick(&topology,settle_owner,0.05).unwrap();
        assert_eq!(mid_mix,0.5);
        assert!(mid.iter().all(|(_,_,phase)|(phase.source_seconds-0.05).abs()<1e-6));
        let (mix,finish,done)=settle.tick(&topology,settle_owner,0.3).unwrap();
        assert_eq!(mix,1.);
        assert!(finish.iter().all(|(_,_,sample)|sample.after.routed_word()==1.));
        let done=done.context("original settle reached full phase")?;
        assert!(settle.commit_idle(&topology,GroundGraphOwner{generation:9,..settle_owner},done).is_none());
        let (next,mut fade)=settle.commit_idle(&topology,settle_owner,done)
            .context("current settle's first leaf grants stock neutral")?;
        assert_eq!(next,GroundGraphOwner{selector:sid("*idle*"),..settle_owner});
        assert_eq!(fade.tick(1.),Some([0.5;2]));
        assert_eq!(fade.tick(1.),Some([1.;2]));

        let elf=std::fs::read(usrdir.join("EBOOT.elf"))?;
        let vtable=0x100a_87b8usize-0x100a_0000+0x86_0000;
        assert_eq!(u32::from_be_bytes(elf[vtable..vtable+4].try_into()?),0x7b_8c58);
        for (at,raw) in [(0x7b8c58,0x0028_e860),(0x28ce68,0xd009_0014),(0x28eda0,0xd009_0014),
            (0x28ecdc,0xc009_0028),(0x372818,0xc01f_0068),(0x37194c,0xc3df_0090)] {
            let offset=at-0x10000;
            assert_eq!(u32::from_be_bytes(elf[offset..offset+4].try_into()?),raw,"{at:#x}");
        }
        Ok(())
    }

    #[test]
    #[ignore="reads the mounted UC1 active turn-facing spring and body dispatch"]
    fn uc1_retail_turn_facing_uses_measured_cap_and_exact_live_gate() -> Result<()> {
        let request=GroundIdleTurnRequest::from_native_dots(0.,-1.,0).context("stock turn")?;
        let active=GroundGraphOwner{selector:request.selector,generation:4};
        let mut motion=GroundTurnFacing::bind(request,active,[1.,0.,0.],-40.).unwrap();
        let enabled=GroundTurnFacingGate{word_7c:0,word_80:1,phase_70:0.,start_74:0.,end_78:0.};
        assert!(motion.advance(GroundGraphOwner{generation:5,..active},[0.,0.,1.],enabled,0.025,1.).is_none());
        assert_eq!(motion.derivative,-40.);
        let run=motion.obstacle_shapes(active,[0.,10.,0.],sid("run")).unwrap();
        let walk=motion.obstacle_shapes(active,[0.,10.,0.],sid("walk")).unwrap();
        assert_eq!(run.map(|r|r.sphere_center),[[0.,10.7,0.],[0.,11.4,0.]]);
        assert_eq!(walk.map(|r|r.sphere_center),run.map(|r|r.sphere_center));
        assert_eq!(run.map(|r|r.delta),[[0.7,0.,0.];2]);
        assert_eq!(walk.map(|r|r.delta),[[0.5,0.,0.];2]);
        assert_eq!(run[0].probe,GroundCollisionProbe{query_word:3986,surface_mask:0x0400,
            surface_expected:0,radius:0.2,tolerance:0.});
        assert_ne!(run[0].probe,GroundCollisionMove::WORLD_MOTION);
        assert!(motion.obstacle_shapes(active,[0.,10.,0.],sid("wade-waist")).is_none());
        use GroundFacingProbeResult::{Miss,HitNormalY};
        let permits=GroundTurnFacing::accepts_direct_probe_pair;
        assert!(permits(Some(Miss),Some(Miss)));
        assert!(permits(Some(HitNormalY(0.50001)),Some(Miss)));
        assert!(permits(Some(Miss),Some(HitNormalY(1.))));
        assert!(!permits(Some(HitNormalY(0.5)),Some(Miss)));
        assert!(!permits(Some(Miss),Some(HitNormalY(f32::NAN))));
        assert!(!permits(Some(Miss),None));

        let (facing,dot)=motion.advance(active,[0.,0.,1.],enabled,0.025,0.)
            .context("bounded original turn-facing step")?;
        let cap=0.025*f32::from_bits(0x4096_cbe4);
        assert!((dot-cap.sin()).abs()<1e-6);
        assert_eq!(facing[1],0.);
        let q=glam::Quat::from_array(GroundTurnFacing::planar_orientation(facing).unwrap());
        assert!((q*glam::Vec3::Z).distance(glam::Vec3::from_array(facing))<1e-6);
        assert_eq!(q*glam::Vec3::Y,glam::Vec3::Y);
        assert!(GroundTurnFacing::planar_orientation([0.,1.,0.]).is_none());
        assert!(motion.derivative>-40.);

        let blocked=GroundTurnFacingGate{word_80:0,..enabled};
        let mut motion=GroundTurnFacing::bind(request,active,[1.,0.,0.],0.).unwrap();
        let (not_moved,dot)=motion.advance(active,[0.,0.,1.],blocked,0.025,1.).unwrap();
        assert_eq!(not_moved,[0.,0.,1.]);
        assert_eq!(dot,0.);
        assert!(motion.derivative<0.,"original derivative evolves before its admission gate");
        let interpolated=GroundTurnFacingGate{word_7c:1,phase_70:0.45,start_74:0.2,end_78:0.7,..blocked};
        assert!((interpolated.fraction().unwrap()-0.5).abs()<1e-6);
        assert!(motion.advance(active,[-1.,0.,0.],enabled,0.025,0.).is_none());

        let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("ND_UC1_MAIN")?);
        // Unlike the early-turn head, the original directional entry
        // owns the ordinary 4*pi cap. Same target, time and derivative
        // isolate the dispatch difference on the mounted exact graph.
        let direction=IdleRunDirection::FrontRight;
        let data=std::fs::read(main.ancestors().nth(4).context("installed UC1")?.join(PATH))?;
        let entry=IdleRunTopology::read(&data,direction)?;
        let entry_owner=GroundGraphOwner{selector:direction.internal_selector(),generation:active.generation};
        let request=IdleRunRequest{state:direction.id().2,direction,move_ctrl_2c:0.};
        assert!(GroundTurnFacing::bind_directional_entry(&entry,request,active,[1.,0.,0.],-40.).is_none());
        let mut entry_facing=GroundTurnFacing::bind_directional_entry(&entry,request,entry_owner,
            [1.,0.,0.],-40.).context("mounted exact directional-entry steering owner")?;
        assert_eq!(entry_facing.obstacle_shapes(entry_owner,[0.,10.,0.],sid("run")),Some(run));
        let power=0.0125;
        let (_,entry_dot)=entry_facing.advance(entry_owner,[0.,0.,1.],enabled,0.025,power)
            .context("bounded directional-entry facing")?;
        let entry_cap=0.025*f32::from_bits(0x4149_0fdb);
        assert!((entry_dot-entry_cap.sin()).abs()<1e-6 && entry_dot>cap.sin());
        let mut no_power=GroundTurnFacing::bind_directional_entry(&entry,request,entry_owner,
            [1.,0.,0.],-40.).unwrap();
        let (_,entry_no_input)=no_power.advance(entry_owner,[0.,0.,1.],enabled,0.025,0.)
            .context("same entry head with independently admitted retained target")?;
        assert_eq!(entry_no_input,entry_dot,"power does not replace the original clock once this receiver is admitted");
        let run_owner=GroundGraphOwner{selector:sid("*run*"),..entry_owner};
        let steady=RunTopology::read(&data)?;
        let base=GroundGraphOwner{selector:sid("*player-base*"),..run_owner};
        assert_eq!(steady.control_block_word(run_owner,base),Some(1));
        assert_eq!(steady.control_block_word(run_owner,GroundGraphOwner{generation:base.generation+1,..base}),None);
        assert_eq!(steady.control_block_word(base,base),None);
        let mut held=GroundTurnFacing::bind_steady(&steady,run_owner,[1.,0.,0.],-40.).unwrap();
        assert_eq!(held.advance(run_owner,[0.,0.,1.],enabled,0.025,1.).unwrap().1,entry_dot);
        let idle=NeutralIdle::read(&data)?;
        let idle_owner=GroundGraphOwner{selector:idle.selector,..active};
        let mut idle_motion=GroundTurnFacing::bind_neutral(&idle,idle_owner,[1.,0.,0.],-40.)
            .context("mounted *idle* original two-field steering gate")?;
        assert_eq!(idle_motion.obstacle_shapes(idle_owner,[0.,10.,0.],sid("run")),Some(run));
        let (_,idle_dot)=idle_motion.advance(idle_owner,[0.,0.,1.],enabled,0.025,power).unwrap();
        assert_eq!(idle_dot,entry_dot);
        assert!(GroundTurnFacing::bind_neutral(&idle,entry_owner,[1.,0.,0.],0.).is_none());
        let fence=GroundEntryFence{block_80:1,..Default::default()};
        use GroundPostFacingIngress::{GoIdle,OrdinaryRun,ReversalOwner};
        let run_mode=sid("run");
        assert_eq!(fence.post_facing_ingress(0.,run_mode,f32::NAN,f32::NAN),Some(GoIdle));
        assert_eq!(fence.post_facing_ingress(1.,run_mode,-0.51,2.5),Some(OrdinaryRun));
        assert_eq!(fence.post_facing_ingress(1.,run_mode,-0.5,2.51),Some(OrdinaryRun));
        assert_eq!(fence.post_facing_ingress(1.,run_mode,-0.51,2.51),Some(ReversalOwner));
        assert_eq!(GroundEntryFence::default().post_facing_ingress(1.,run_mode,-0.51,2.51),Some(OrdinaryRun));
        let elf=std::fs::read(main.ancestors().nth(2).context("original UC1 USRDIR")?.join("EBOOT.elf"))?;
        let word=|a:usize|u32::from_be_bytes(elf[a-0x10000..a-0xfffc].try_into().unwrap());
        // The original OldPlayer *does* register its own target
        // capsules separately. The category is 0x20; the secondary
        // 0x1000 flag on +204 still cannot enter the 3986 aggregate.
        assert_eq!(sid("*player-capsule-settings*"),0x5f63_8927);
        assert_eq!(run[0].probe.query_word & (0x20|0x1000),0);
        for (a,w) in [(0x282998,0x38ba_00b0),(0x2829ec,0x9005_0000),
            (0x2c150c,0x3c80_5f63),(0x2c1524,0x6084_8927),
            (0x2c1598,0x3800_0020),(0x2c1668,0x9001_009c),(0x2c16c8,0x4bd9_5429),
            (0x2c16e4,0x6129_1000),(0x56bbc,0x813b_0000),(0x56bc4,0x912b_00cc),(0x56bc8,0x912b_00d0),
            (0x28fee8,0xefc1_0072),(0x2858d8,0x839e_82a0),(0x2859dc,0xc3dc_0000),
            (0x285c14,0xc01e_84b8),(0x285c18,0xed3e_0032),
            (0x795250,0x1018_b044),(0x795468,0x4149_0fdb),
            (0x29024c,0x4bff_5545),(0x29029c,0x4842_32a5),
            (0x2902f0,0x901d_0014),(0x2902f8,0x90fd_001c),
            (0x2901b4,0x419e_03b4),(0x29056c,0x3c00_b5ed),(0x290698,0x9001_00b0),
            (0x2906ac,0x4807_0e55),(0x290750,0x409d_0b50),(0x29075c,0xc01e_869c),(0x290858,0x9001_0080),
            (0x290cb0,0xc01e_853c),(0x290d14,0xc01f_00b4),(0x290d18,0xc1be_8330),
            (0x7954ec,0xbf00_0000),(0x7952e0,0x4020_0000),
            (0x290868,0x4807_0c99),(0x290874,0x419c_f950),(0x29091c,0x419d_f8a8),(0x794fd0,0x100a_8738),
            (0x795298,0x3f33_3333),(0x79564c,0x3fb3_3333),(0x794fd8,0x3e4c_cccd),
            (0x285934,0xd189_0000),(0x285a60,0xed2d_0032),(0x285d64,0x7c00_49ce),
            (0x795470,0x4096_cbe4),(0x7954b8,0x4130_0000),(0x7954ac,0x3a83_126f)] {
            assert_eq!(word(a),w,"retail turn actor-facing path at {a:#x}");
        }
        Ok(())
    }

    #[test]
    #[ignore="uses the installed UC1 original misaligned turn states and EBOOT"]
    fn uc1_retail_misaligned_ground_release_has_four_turn_and_settle_pairs() -> Result<()> {
        use IdleRunDirection::*;
        let main = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("ND_UC1_MAIN")?);
        let disc = main.ancestors().nth(2).context("original UC1 USRDIR")?;
        let graph = std::fs::read(main.ancestors().nth(4).context("original UC1 root")?.join(PATH))?;
        for (dir,heading,side,mirror,names) in [
            (FrontRight,0.5,-0.8,0,["idle^turn-30-r-o^idle","idle^turn-90-r-o^idle"]),
            (FrontLeft,0.5,-0.8,1,["idle^turn-30-l-o^idle","idle^turn-90-l-o^idle"]),
            (BackRight,-0.5,-0.8,0,["idle^turn-90-r-o^idle","idle^turn-180-r-o^idle"]),
            (BackLeft,-0.5,-0.8,1,["idle^turn-90-l-o^idle","idle^turn-180-l-o^idle"]),
        ] {
            let request=GroundIdleTurnRequest::from_native_dots(heading,side,mirror).context("native quadrant")?;
            assert_eq!(request.direction,dir);
            assert_eq!(request.explicit_packet,[u32::MAX,0x3e4c_cccd,(-1_f32).to_bits(),0]);
            let topology=GroundIdleTurnTopology::read(&graph,dir)?;
            let samples=topology.select_pose(request,false).context("native turn clip split")?;
            assert_eq!(samples.map(|sample|sample.0),names);
            assert!((samples.iter().map(|s|s.1).sum::<f32>()-1.).abs()<1e-6);
            assert!((0. ..1.).contains(&request.clip_mix));
            assert!((0. ..=1.).contains(&request.controller_angle_remainder));
            let settle=topology.select_pose(request,true).context("native settle clip split")?;
            assert!(settle.iter().zip(names).all(|(actual,name)|actual.0.strip_suffix("-settle")==Some(name)));
            assert_eq!(topology.to_settle.candidate(0.8),None);
            assert_eq!(topology.to_settle.candidate(0.9),Some(GroundIdleTurnTopology::selectors(dir).3));
            assert_eq!(topology.to_idle.candidate(0.9),None);
            assert_eq!(topology.to_idle.candidate(1.),Some(sid("*idle*")));
        }
        let elf=std::fs::read(disc.join("EBOOT.elf"))?;
        let w=|at:usize|u32::from_be_bytes(elf[at-0x10000..at-0x10000+4].try_into().unwrap());
        for (at,expected) in [
            (0x28d5f4,0x4bff_f1d5),(0x28caa0,0x4be6_bea9),(0x28cbe4,0x4be6_bcd5),
            (0x7953a0,0x3f22_f983),(0x7953a8,0x3fc9_0fdb),(0x7955e0,0x3f06_0a92),
            (0x7955e8,0x3f74_7645),(0x7955f0,0x4049_0fdb),(0x7955fc,0x3db2_b8c2),
        ] { assert_eq!(w(at),expected,"native idle turn expression at {at:#x}"); }
        Ok(())
    }

    #[test]
    #[ignore="uses installed UC1 explicit edge declarations and clear EBOOT"]
    fn uc1_retail_explicit_idle_turn_inherits_no_default_fade_or_foreign_owner() -> Result<()> {
        use IdleRunDirection::*;
        let main = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("ND_UC1_MAIN")?);
        let graph = std::fs::read(main.ancestors().nth(4).context("original UC1 root")?.join(PATH))?;
        let file = PlayerGraph::read(&graph)?;
        let elf = std::fs::read(main.ancestors().nth(2).context("original USRDIR")?.join("EBOOT.elf"))?;
        let word=|a:usize|u32::from_be_bytes(elf[a-0x10000..a-0xfffc].try_into().unwrap());
        for (a,w) in [(0x28d5d8,0xc03e_8630),(0x28d5e8,0x419d_095c),
            (0x28cb08,0xd00b_000c),(0x28cb0c,0x930b_0004),(0x28cb10,0x900b_0008),
            (0x28cb14,0x3c00_bf80),(0x28cb18,0x912b_0014),(0x28cb1c,0x900b_0010)] {
            assert_eq!(word(a),w,"explicit original turn packet at {a:#x}");
        }
        let rear=GroundIdleTurnRequest::from_native_dots(-0.078,0.995,0).context("real rear-left admission")?;
        assert_eq!(rear.direction,BackLeft);
        assert_eq!(rear.entry_blend_cannot_overlap_settle(-0.078),Some(true));
        let front=GroundIdleTurnRequest::from_native_dots(0.5,-0.8,0).context("different front term")?;
        assert_eq!(front.entry_blend_cannot_overlap_settle(0.5),Some(false),
            "do not claim an unported three-way old-entry/turn/settle stack");
        for entry in [FrontLeft, FrontRight, BackLeft, BackRight] {
            let paths = GroundIdleTurnRoutes::read(&file, entry)?;
            let owner = GroundGraphOwner{selector:entry.internal_selector(),generation:7};
            let early = GroundLeafPhase::at(0.125).unwrap();
            for (exit, x, z) in [(FrontRight,0.5,-0.8),(FrontLeft,0.5,0.8),
                (BackRight,-0.5,-0.8),(BackLeft,-0.5,0.8)]
            {
                let (motion,target,mut fade)=paths.request(owner,early,x,z,0)
                    .context("live original explicit branch")?;
                assert_eq!(motion.direction,exit);
                assert_eq!((target.selector,target.generation),(GroundIdleTurnTopology::selectors(exit).2,7));
                assert_eq!(fade.tick(0.1),Some([0.5;2]), "explicit .2s packet, not GRAF .1s fallback");
                assert_eq!(fade.tick(0.1),Some([1.;2]));
            }
            assert!(paths.request(owner,early,0.95,-0.3,0).is_none(),"aligned uses short brake");
            assert!(paths.request(owner,GroundLeafPhase::at(0.2).unwrap(),0.5,-0.8,0).is_none(),
                "normal release phase uses regular brake");
            assert!(paths.request(GroundGraphOwner{generation:0,..owner},early,0.5,-0.8,0).is_none());
            assert!(paths.request(GroundGraphOwner{selector:sid("*idle*"),..owner},early,0.5,-0.8,0).is_none());
        }
        Ok(())
    }

    #[test]
    fn uc1_ground_run_request_status_does_not_treat_missing_as_inactive() {
        use GroundRunKick::*;
        for (frame, next) in [(-1,RetireAndRequestRun),(0,DirectionalIdleRun),
            (1,KeepPending),(2,RetireAndRequestRun),(3,RetireAndRequestRun)] {
            assert_eq!(GroundRunKick::from_graph_request_status(frame),next);
        }
    }

    #[test]
    fn uc1_retail_type_zero_request_uses_only_latest_exact_owner_and_stock_status() {
        use GroundRunKick::*;
        let live=GroundRequestController { actor:7,generation:21 };
        let stale=GroundRequestController { generation:20,..live };
        let foreign=GroundRequestController { actor:8,..live };
        let kick=|last| GroundRunKick::from_graph_request_status(GroundType0Request::latest_state(last,live));
        let stock=|state| GroundType0Request::enqueue(live,-1,state);
        assert_eq!(kick(None),RetireAndRequestRun);
        assert_eq!(kick(Some(stock(0))),DirectionalIdleRun); // GoIdle f8948(0)
        assert_eq!(kick(Some(stock(1))),KeepPending); // GoRun f8948(1)
        assert_eq!(kick(Some(stock(-2))),RetireAndRequestRun);
        assert_eq!(kick(Some(GroundType0Request::enqueue(stale,-1,0))),RetireAndRequestRun);
        assert_eq!(kick(Some(GroundType0Request::enqueue(foreign,-1,0))),RetireAndRequestRun);
        assert_eq!(kick(Some(GroundType0Request::enqueue(live,1,0))),KeepPending);
    }

    #[test]
    fn uc1_original_run_fence_uses_raw_power_then_exact_move_ctrl_slots() {
        use GroundOrdinaryIntent::*;
        use GroundRunKick::*;
        let actor=GroundRequestController { actor:17,generation:61 };
        let live=sid("run");
        let idle=GroundType0Request::enqueue(actor,-1,0);
        let mut fence=GroundEntryFence::default();
        const BLOCK:GroundEntryFence=GroundEntryFence {sample_70:3.,start_74:1.,end_78:3.,
            interpolate_7c:1,block_80:0};
        assert_eq!(fence.intent(0.,live,Some(idle),actor),Some(GoIdle));
        assert_eq!(fence.intent(1.,live,None,actor),Some(Run(RetireAndRequestRun)));
        assert_eq!(fence.intent(0.5,live,Some(idle),actor),Some(Run(DirectionalIdleRun)));
        assert_eq!(fence.intent(1.,sid("walk"),Some(idle),actor),None);
        let mut block=BLOCK;
        assert_eq!(block.intent(0.,live,Some(idle),actor),Some(GoIdle));
        assert_eq!(block.intent(1.,live,Some(idle),actor),Some(Retain));
        assert_eq!(GroundEntryFence {sample_70:2.,..BLOCK}.intent(1.,live,Some(idle),actor),
            Some(Run(DirectionalIdleRun)));
        let mut same=GroundEntryFence {sample_70:1.,end_78:1.,..BLOCK};
        assert_eq!(same.intent(1.,live,Some(idle),actor),Some(Retain));
        assert_eq!(same.start_74,1.-f32::from_bits(0x38d1_b717));
        assert_eq!(GroundEntryFence {start_74:0.,sample_70:0.,..BLOCK}.intent(1.,live,Some(idle),actor),
            Some(Retain));
        assert_eq!(GroundEntryFence {interpolate_7c:0,block_80:1,..BLOCK}.intent(1.,live,Some(idle),actor),
            Some(Retain));
    }

    #[test]
    fn uc1_idle_run_request_keeps_actor_axes_separate_from_support_axes_and_mirror_word() {
        use IdleRunDirection::*;
        let q = [0., 0., 0., 1.];
        let choose = IdleRunRequest::from_frame;
        let request = choose([0.,0.,1.],q,[0.,0.,-1.],0).unwrap();
        assert_eq!((request.direction,request.state,request.move_ctrl_2c),(FrontLeft,0xfd73_9138,1.));
        let turning = choose([0.,0.,1.],q,[0.,0.,1.],0).unwrap();
        assert_eq!((turning.direction,turning.state,turning.move_ctrl_2c),(FrontLeft,0xfd73_9138,0.));
        for (mirror, direction) in [(0,FrontRight),(1,FrontLeft),(2,FrontRight)] {
            assert_eq!(choose([-0.6,0.,0.8],q,[0.,0.,1.],mirror).unwrap().direction,direction);
        }
        let q = [0.,1.,0.,0.];
        assert_eq!(choose([0.,0.,1.],q,[0.,0.,1.],0).unwrap().direction,BackLeft);
        assert!(choose([0.,0.,1.],q,[0.,0.,2.],0).is_none(), "invalid nonunit dot is not a valid dispatch");
        assert!(choose([0.,0.,1.],q,[0.,0.,f32::NAN],0).is_none());
    }

    #[test]
    fn uc1_original_idle_run_turn_uses_two_half_turn_ranges() {
        assert_eq!(idle_run_turn_parameter(1.), Some(0.));
        assert_eq!(idle_run_turn_parameter(0.), Some(0.));
        assert_eq!(idle_run_turn_parameter(-1.), Some(1.));
        let b = f32::from_bits(0x3f35_04f3);
        for (dot, expected) in [(0.5, 2. / 3.), (-0.5, 1. / 3.),
            (b, 0.5), (-b, 0.5), (1e-6, 0.999_999_34), (-1e-6, 0.000_000_66)] {
            let actual = idle_run_turn_parameter(dot).unwrap();
            assert!((actual - expected).abs() < 2e-6, "{dot} -> {actual}, expected {expected}");
        }
        for invalid in [f32::NAN, f32::NEG_INFINITY, 1.0001, -1.0001] {
            assert_eq!(idle_run_turn_parameter(invalid), None);
        }
    }

    #[test]
    fn uc1_original_ground_speed_blends_preserve_both_native_derivatives() {
        let mut states = GroundSpeedDampers::default();
        assert!(states.step(1. / 30., true, true));
        assert_eq!(states.values.map(f32::to_bits), [0x3c48_0d44, 0x3e14_9ec0]);
        assert_eq!(states.derivatives.map(f32::to_bits), [0x3f34_9fdb, 0x40da_d850]);
        assert!(states.step(1. / 30., true, false));
        assert_eq!(states.values.map(f32::to_bits), [0x3d34_fa5a, 0x3e76_c85d]);
        assert_eq!(states.derivatives.map(f32::to_bits), [0x3f98_ee39, 0x3e34_edc8]);
        assert!(states.step(1. / 30., true, false));
        assert!(states.derivatives[0] > 1.5 && states.derivatives[1] < -1.6);
        let saved = states.values;
        assert!(!states.step(f32::NAN, false, false));
        assert_eq!(states.values, saved);
    }

    #[test]
    fn uc1_original_ground_speed_slope_has_signed_target_and_bounded_filter() {
        let mut positive = GroundSlopeDamper::default();
        let mut negative = GroundSlopeDamper::default();
        assert!(positive.step(1. / 30., 0.5, -0.5));
        assert!(negative.step(1. / 30., 0.5, 0.5));
        assert!(positive.value > 0.1 && positive.value < 0.3);
        assert_eq!(positive.value, -negative.value);
        assert_eq!(positive.derivative, -negative.derivative);
        let mut clamped = GroundSlopeDamper::default();
        assert!(clamped.step(1. / 30., 1.000_01, -0.5));
        assert_eq!(clamped.value, 0.);
        assert!(clamped.step(1. / 30., -1.000_01, -0.5));
        let mut max = GroundSlopeDamper::default();
        assert!(max.step(1. / 30., 0., -0.5));
        assert_eq!(clamped.value, max.value);
        assert!(!max.step(1. / 30., 0., f32::NAN));
    }

    #[test]
    fn uc1_original_ground_slope_input_projects_contact_in_movement_frame() {
        let mut both = [GroundSlopeDamper::default(); 2];
        let ctx = GroundTurnDamper::CONTEXT;
        let dt = 1. / 30.;
        let identity = glam::Quat::IDENTITY.to_array();
        // Equal longitudinal tilt, mirrored; side lean does not alter the
        // normalized longitudinal projection, despite the input normals'
        // unequal raw length.
        for (slot, normal) in both.iter_mut().zip([[0.43, 0.8660254, 0.5], [-0.28, 0.8660254, -0.5]]) {
            assert!(slot.from_contact(ctx, dt, identity, Some(normal)));
        }
        assert_eq!(both[0].value.to_bits() ^ 0x8000_0000, both[1].value.to_bits());
        assert!(both[0].value < -0.05);
        let before = both[0];
        assert!(!both[0].from_contact(ctx, f32::NAN, identity, Some([0., 1., 0.])));
        assert_eq!(both[0], before);
        assert!(both[0].from_contact(0, dt, identity, None));
        assert_eq!(both[0], GroundSlopeDamper::default());
        let mut turn = GroundSlopeDamper::default();
        let toward_x = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2).to_array();
        assert!(turn.from_contact(ctx, dt, toward_x, Some([0.5, 0.8660254, 0.])));
        assert!((turn.value - before.value).abs() < 1e-6);
        let mut flat = GroundSlopeDamper::default();
        assert!(flat.from_contact(ctx, dt, identity, None));
        assert_eq!(flat, GroundSlopeDamper::default());
    }

    #[test]
    fn uc1_original_ground_turn_keeps_context_sign_and_derivative() {
        let mut right = GroundTurnDamper::default();
        let mut left = GroundTurnDamper::default();
        let forward = [0., 0., 1.];
        let ctx = GroundTurnDamper::CONTEXT;
        assert_eq!(ctx ^ 0xb041_0000, 0xffff_bb0e);
        assert!(right.step(ctx, 1. / 30., forward, [-1., 0., 0.]));
        assert!(left.step(ctx, 1. / 30., forward, [1., 0., 0.]));
        assert!(right.value > 4. && right.derivative > 200.);
        assert_eq!(right.value, -left.value);
        assert_eq!(right.derivative, -left.derivative);
        let same = GroundTurnDamper::default();
        let mut straight = same;
        assert!(straight.step(ctx, 1. / 30., forward, forward));
        assert_eq!(straight, same);
        let saved = right;
        assert!(!right.step(ctx, 0., forward, forward));
        assert_eq!(right, saved);
        assert!(right.step(0xb041_bb0e, 1. / 30., forward, [1., 0., 0.]));
        assert_eq!(right.value, 0.);
        assert_eq!(right.derivative, saved.derivative);
        assert!(right.step(ctx, 1. / 30., forward, forward));
        assert!(right.value > 0., "re-entered native context consumes the preserved derivative");
    }

    #[test]
    fn uc1_original_ground_stick_power_squares_and_uses_cached_timestamp_only_when_zero() {
        let mut input = GroundStickPower::default();
        assert!(input.write(0.5, 1000));
        assert_eq!(input, GroundStickPower { power: 0.25, timestamp: 1000 });
        assert!(input.write(0.5, 2000));
        assert_eq!(input.power, 0.25, "held input bypasses the re-entry threshold");
        input.clear_power();
        assert_eq!(input.timestamp, 1000);
        assert!(input.write(0.5, 1074));
        assert_eq!(input.power, 0.25, "comparison is strictly greater than 74 ticks");
        input.clear_power();
        assert!(input.write(0.5, 1075));
        assert_eq!(input.power, 0.);
        assert!(input.write(0.75, 1076));
        assert_eq!(input.power, 0.5625);
        assert!(input.write(0., 1077));
        assert_eq!(input, GroundStickPower::default());
        assert!(input.write(0.5, 1078));
        assert_eq!(input, GroundStickPower { power: 0.25, timestamp: 1078 });
        let saved = input;
        assert!(!input.write(f32::NAN, 1079));
        assert_eq!(input, saved);
    }

    #[test]
    fn ground_blend_producers_keep_native_gates_and_independent_clock() {
        for f in 0..0x100 {
            let expected = match f & 0x1c {
                0x14 | 0x1c => Some((7, true)),
                0x04 | 0x08 | 0x0c | 0x18 => Some((7, false)),
                _ => None,
            };
            let mut mode = GroundTaskBlend::default();
            mode.enter(7, f);
            assert_eq!(mode.last_write(), expected, "native flags {f:#x}");
        }
        let mut mode = GroundTaskBlend::default();
        mode.enter(10, 0x14);
        mode.enter(11, 0x10);
        assert_eq!(mode.last_write(), Some((10, true)));
        mode.enter(12, 4);
        assert_eq!(mode.last_write(), Some((12, false)));
        let mut second = GroundBlendActivation::default();
        second.stamp(true, 0);
        assert!(!second.live());
        second.stamp(false, 185);
        assert!(!second.live());
        second.stamp(true, 186);
        second.stamp(false, 500);
        assert_eq!(second, GroundBlendActivation(186));
        assert!(second.live());
        second.clear();
        assert!(!second.live());
    }

    #[test]
    fn stock_run_leaf_binds_phase_override_and_pace_to_distinct_words() {
        let f = GroundLeafStart::bind;
        let phase = |n, fps, over, seed, pace| f(n,fps,over,seed,pace)
            .map(|start| (start.phase.routed_word(), start.pace));
        assert_eq!(phase(11,15.,-1.,0.,1.), Some((0.,1.)));
        assert_eq!(phase(11,15.,-1.,0.75,1.2), Some((0.75,1.2)));
        assert_eq!(phase(11,15.,-1.,1.2,0.8), Some((1.,0.8)));
        assert_eq!(phase(11,15.,-1.,-0.2,-1.), Some((0.,-1.)));
        assert_eq!(phase(11,15.,5.,0.98,1.25), Some((0.25,1.25)));
        assert_eq!(phase(21,30.,5.,0.,0.75), Some((0.25,0.75)));
        assert_eq!(phase(4,24.,1.,0.,1.), Some((1./3.,1.)));
        assert_eq!(phase(1,30.,0.,1.,0.), Some((0.,0.)));
        assert_eq!(phase(1,30.,1.,0.,2.), Some((1.,2.)));
        assert_eq!(phase(1,f32::NAN,-1.,0.6,1.), None);
        let mut leaf=f(11,15.,-1.,0.75,1.2).unwrap();
        assert!(!leaf.update_pace(-1001.));
        assert!(!leaf.update_pace(f32::NAN));
        assert_eq!((leaf.phase.routed_word(),leaf.pace),(0.75,1.2));
        let movement=GroundMoveFactors::write(1.,sid("run"),sid("walk"),1.,[0.;2]).unwrap();
        assert!(leaf.update_pace(movement.payload_20)); // original +32 -> leaf +136
        assert_eq!((leaf.phase.routed_word(),leaf.pace),(0.75,0.375));
        assert!(leaf.update_pace(-1000.)); // native comparison is >=, not >
        assert_eq!(leaf.pace,-1000.);
    }

    #[test]
    fn original_running_low_power_can_request_walk_only_after_tick_thirty() {
        use GroundRunWalkDecision::*;
        let run=sid("run");
        let walk=sid("walk");
        let mut clock=GroundRunWalkClock::default();
        assert_eq!(clock.sample(0.,run,run,100),Some(Neutral));
        assert_eq!(clock.sample(0.,run,run,124),Some(Neutral));
        assert_eq!(clock.last_start,100);
        assert_eq!(clock.sample(0.8,run,run,130),Some(ContinueContext));
        assert_eq!(clock.sample(0.95,run,run,131),Some(ContinueContext));
        assert_eq!(clock.sample(0.8,run,run,131),Some(RequestWalk));
        assert_eq!(clock.sample(0.8,run,walk,132),None);
        assert_eq!(clock.sample(0.8,walk,run,132),None);
        assert_eq!(clock.sample(0.8,run,run,99),None);
        let mut fresh=GroundRunWalkClock::default();
        assert_eq!(fresh.sample(1.,run,run,100),Some(ContinueContext));
        assert_eq!(fresh.last_start,0);
        assert_eq!(fresh.sample(0.9,run,run,131),Some(ContinueContext));
        assert_eq!(fresh.sample(0.9,run,run,161),Some(ContinueContext));
        assert_eq!(fresh.sample(0.9,run,run,162),Some(RequestWalk));
    }

    #[test]
    fn original_run_offer_has_no_fade_until_the_current_graph_accepts_it() {
        let transition=GroundHandoff { target_selector:0x4fbe_bb0e, active_range:[0.9,100_000_000.],flags:0,
            fade:GroundTransitionFade{primary_span:0.3,secondary_span:-1.,curve:0} };
        let source=GroundGraphOwner { selector:IdleRunDirection::FrontLeft.internal_selector(),generation:6 };
        assert!(transition.offer(source,GroundLeafPhase::at(0.89).unwrap()).is_none());
        let admitted=transition.offer(source,GroundLeafPhase::at(0.9).unwrap()).unwrap();
        let stale=GroundGraphOwner{generation:7,..source};
        let desired=Some(sid("*run*"));
        assert!(admitted.commit(stale,desired,|_|panic!("stale candidate must not resolve")).is_none());
        assert!(admitted.commit(source,desired,|_|false).is_none());
        assert!(admitted.commit(source,None,|_|panic!("unnamed candidate must not resolve")).is_none());
        let (target,fade)=admitted.commit(source,desired,|s|s==0x4fbe_bb0e).unwrap();
        assert_eq!(target,0x4fbe_bb0e);
        assert_eq!(fade.progress,[0.,0.]);
        let repeated=GroundGraphOwner{selector:target,..source};
        let offer=transition.offer(repeated,GroundLeafPhase::at(1.).unwrap()).unwrap();
        assert!(offer.commit(repeated,Some(sid("*idle*")),|_|true).is_none());
        assert!(offer.commit(repeated,desired,|_|true).is_some());
        let autonomous=GroundHandoff { flags:1,..transition };
        assert!(autonomous.offer(source,GroundLeafPhase::at(0.9).unwrap()).unwrap().commit(source,None,|_|true).is_some());
    }

    #[test]
    fn ground_leaf_playback_keeps_original_phase_and_authored_sample_independent() {
        let mut leaf=GroundLeafPlayback::from_clip(4,24.,false,-1.,0.,1.).unwrap();
        let p=GroundLeafPhase::period(4,24.).unwrap();
        let start=leaf.current();
        let half=leaf.tick(p*0.5,None).unwrap();
        assert_eq!(half.before,start);
        assert_eq!(half.after.routed_word(),0.5);
        assert_eq!(half.source_seconds,0.0625); // authored half of 3/24 s
        assert_ne!(half.source_seconds,p*0.5);
        assert_eq!(leaf.current(),half.after);
        assert!(leaf.tick(f32::NAN,Some(0.25)).is_none());
        assert_eq!(leaf.current(),half.after);
        let end=leaf.tick(p*0.5,Some(2.)).unwrap();
        assert_eq!(end.before,half.after);
        assert_eq!(end.after.routed_word(),1.);
        assert_eq!(end.source_seconds,0.125);
    }

    #[test]
    fn original_walk_run_setter_writes_separate_live_mode_and_context() {
        let f=GroundGaitChange::change;
        let (run,walk)=(sid("run"),sid("walk"));
        assert_eq!(f(run,run,0x4fbe_bb0e), None);
        assert_eq!(f(run,walk,0x4fbe_bb0e), Some(GroundGaitChange {
            live_mode:walk, move_ctrl_48:"walk", move_ctrl_4c:0x3f80_0000,
            refresh_steady_run:true,
        }));
        assert_eq!(f(walk,run,IdleRunDirection::FrontLeft.internal_selector()), Some(GroundGaitChange {
            live_mode:run, move_ctrl_48:"bindpose-anim", move_ctrl_4c:0,
            refresh_steady_run:false,
        }));
        assert_eq!(f(walk,sid("wade-waist"),0x4fbe_bb0e),None);
        assert_eq!(f(GroundGaitChange::UNSET,walk,0xc8fe_bd1f),None);
        assert_eq!(GroundGaitChange::activate(walk,0xc8fe_bd1f),Some(GroundGaitChange {
            live_mode:walk,move_ctrl_48:"walk",move_ctrl_4c:0x3f80_0000,
            refresh_steady_run:false,
        }));
        assert!(GroundGaitChange::activate(sid("wade-ankle"),0xc8fe_bd1f).is_none());
    }

    #[test]
    fn ground_speed_emits_original_two_move_ctrl_fields_not_velocity() {
        let f = GroundMoveFactors::write;
        let run = sid("run");
        let walk = sid("walk");
        let wade = sid("wade-ankle");
        assert_eq!(f(0., 0, 0, 1.5, [1., 1.]), Some(GroundMoveFactors { payload_1c: 0., payload_20: 1.5 }));
        assert_eq!(f(1., 0, walk, 9., [1., 1.]), Some(GroundMoveFactors { payload_1c: 0., payload_20: 0.375 }));
        assert_eq!(f(7., 0, walk, 9., [1., 1.]), Some(GroundMoveFactors { payload_1c: 0., payload_20: 0.75 }));
        assert_eq!(f(2.25, run, walk, 9., [0.5, -1.]), Some(GroundMoveFactors { payload_1c: 0.49, payload_20: 0.5625 }));
        assert_eq!(f(4., run, wade, 9., [1.1, 0.6]), Some(GroundMoveFactors { payload_1c: 0.98, payload_20: 1.2 }));
        assert_eq!(f(4., run, 0, 9., [-0.25, -0.75]), Some(GroundMoveFactors { payload_1c: 0., payload_20: 1. }));
        assert_eq!(f(4., run, 0, 9., [-0.25, f32::NAN]), None);
    }

    #[test]
    fn uc1_ground_quaternion_near_lane_preserves_unnormalized_original_weights() {
        let a=GroundAlignedTransform {translation:[1.,2.,3.],rotation:[0.,0.,0.,1.]};
        let threshold=f32::from_bits(0x3f7f_be77);
        let b=GroundAlignedTransform {translation:[5.,6.,7.],rotation:[-0.02,0.,0.,-threshold]};
        let both=blend_aligned_transform([Some(a),Some(b)],0.25).unwrap().unwrap();
        assert_eq!(both.rotation,[0.005,0.,0.,threshold.mul_add(0.25,0.75)]);
        assert_ne!(both.rotation.into_iter().map(|x|x*x).sum::<f32>(),1.);
        let negative=GroundAlignedTransform {rotation:[0.,0.,0.,-1.],..b};
        assert_eq!(blend_aligned_transform([Some(a),Some(negative)],0.5)
            .unwrap().unwrap().rotation,a.rotation);
        let spherical=GroundAlignedTransform {rotation:[0.02,0.,0.,
            f32::from_bits(threshold.to_bits()-1)],..b};
        assert_ne!(blend_aligned_transform([Some(a),Some(spherical)],0.25)
            .unwrap().unwrap().rotation[0],0.005);
    }

    #[test]
    fn uc1_physical_heading_resolves_native_axes_before_direction_hysteresis() {
        let (dots,world)=stock_project_ground_ingress(0.8,[0.6,0.7,0.8],[0.,0.,1.],[1.,0.,0.]).unwrap();
        assert!((dots[0]-0.64).abs()<1e-6 && (dots[1]-0.48).abs()<1e-6);
        assert_eq!(world,[dots[1],0.,dots[0]]);
        let mut stick=GroundDesiredAxis {desired:[1.,0.,0.],average_power:0.};
        assert_eq!(stick.tick(0.64,world),Some(true));
        assert!((glam::Vec3::from_array(stick.desired)-glam::Vec3::new(0.6,0.,0.8)).length()<1e-6);
        assert_eq!(stick.average_power,0.32);
        let old=stick.desired;
        assert_eq!(stick.tick(stick.average_power*f32::from_bits(0x3f33_3333),[0.,0.,-1.]),Some(false));
        assert_eq!(stick.tick(0.,[0.,0.,-1.]),Some(false));
        assert_eq!(stick.desired,old);
    }

    #[test]
    fn uc1_physical_front_entry_uses_velocity_spring_not_aligned_clip_distance() {
        let fr=IdleRunDirection::FrontRight.internal_selector();
        let run=sid("run");
        let step=GroundEntryVelocity::step(fr,run,[0.;3],[0.,0.,1.],4.,1./30.).unwrap();
        assert_eq!(step,GroundEntryVelocity{selector:fr,vector:[0.,0.,0.5],magnitude:0.5});
        let next=GroundEntryVelocity::step(fr,run,[0.,0.5,0.],[0.,0.,1.],0.5,0.1).unwrap();
        assert_eq!(next,GroundEntryVelocity{selector:fr,vector:[0.,0.,0.5],magnitude:0.5});
        let close=[0.,0.,0.00005];
        assert_eq!(GroundEntryVelocity::step(fr,run,close,[0.;3],0.,1.).unwrap().vector,close);
        assert!(GroundEntryVelocity::step(fr,sid("walk"),[0.;3],[0.,0.,1.],4.,1.).is_none());
        assert!(GroundEntryVelocity::step(IdleRunDirection::BackRight.internal_selector(),
            run,[0.;3],[0.,0.,1.],4.,1.).is_none());
    }

    #[test]
    fn uc1_native_outer_move_fade_uses_identity_for_lone_input() {
        let half=std::f32::consts::FRAC_1_SQRT_2;
        let p=GroundAlignedTransform {translation:[0.,0.5,1.],rotation:[0.,half,0.,half]};
        let out=stock_faded_move_offset(None,Some(p),0.25).unwrap();
        assert_eq!(out.translation,[0.,0.125,0.25]);
        assert!((out.rotation[1]-(std::f32::consts::FRAC_PI_4*0.25).sin()).abs()<1e-6);
        let out=stock_faded_move_offset(Some(p),None,0.75).unwrap();
        assert_eq!(out.translation,[0.,0.125,0.25]);
        assert!((out.rotation[1]-(std::f32::consts::FRAC_PI_4*0.25).sin()).abs()<1e-6);
        assert_eq!(stock_faded_move_offset(None,None,0.25),None);
        assert_eq!(stock_faded_move_offset(None,Some(p),f32::NAN),None);
    }

    #[test]
    fn uc1_original_locator_output_prioritizes_anim_and_only_rotates_move_translation() {
        let half=std::f32::consts::FRAC_1_SQRT_2;
        let orient=[0.,half,0.,half];
        let movement=GroundAlignedTransform {translation:[0.,0.5,1.],rotation:[0.,0.,0.,1.]};
        let animation=GroundAlignedTransform {translation:[-1.,2.,3.],rotation:[half,0.,0.,half]};
        assert_eq!(stock_loco_motion_output(orient,Some(movement),Some(animation)),Some(animation));
        assert_eq!(stock_loco_motion_output(orient,None,Some(animation)),Some(animation));
        assert_eq!(stock_loco_motion_output(orient,None,None),None);
        let out=stock_loco_motion_output(orient,Some(movement),None).unwrap();
        assert_eq!(out.rotation,movement.rotation);
        assert!((glam::Vec3::from_array(out.translation)-glam::Vec3::new(1.,0.5,0.)).length()<1e-6);
    }

    #[test]
    fn uc1_ground_prepared_world_endpoint_and_adjusted_ratio_match_directed_plate() {
        let from=[2.9292755,1.1518167,8.478628];
        let request=[0.11716723,0.,-0.070103124];
        let setup=GroundOrdinaryPrepared914::world(from,request).unwrap();
        assert_eq!(setup.unit.map(f32::to_bits),[0x3f5bae78,0,0xbf037036]);
        assert_eq!(setup.distance.to_bits(),0x3e0bd08b);
        // Q11 mode-5 stock clip W in metres, verified separately.
        let clip=f32::from_bits(0x3d1d6842);
        let ratio=setup.reduced_fraction(clip).unwrap();
        assert_eq!(ratio.to_bits(),0x3e901af2);
        assert_ne!(ratio, clip/setup.distance);
        assert!(setup.reduced_fraction(setup.distance).is_none());
        assert!(setup.reduced_fraction(0.).is_none());
        assert!(GroundOrdinaryPrepared914::world(from,[0.;3]).is_none());
    }

    #[test]
    fn uc1_ground_positive_contact_retries_from_advanced_lifted_center() {
        // Deliberately directed adjusted-time/normal control, not the
        // unknown native result of the live sixth Dive plate query.
        // Actual retail 2DE8F8 publishes these exact four next-query
        // words after the controlled positive-time PAT17 receipt.
        let center=[2.9292755,1.1518167,8.478628,0.];
        let delta=[0.11716723,0.,-0.070103124,0.];
        let row=GroundDualContactRow{slot:0,normal_q15:[-9222,31426,-1055],
            surface:0x17,point_offset:[0.;3],signed_score:0.};
        let fraction=0.270258317;
        let retry=GroundOrdinaryPositiveLowerRetry::from_reduced(center,delta,row,fraction).unwrap();
        assert_eq!(retry.lifted_center.map(f32::to_bits),[0x403d800e,0x3f936ebb,0x41075adc,0]);
        assert_eq!(retry.residual.map(f32::to_bits),[0x3da6746f,0x3cb4be9e,0xbd5a162b,0xba422b20]);
        assert!(GroundOrdinaryPositiveLowerRetry::from_reduced(center,delta,row,0.).is_none());
        assert!(GroundOrdinaryPositiveLowerRetry::from_reduced(center,delta,row,1.).is_none());
        assert!(GroundOrdinaryPositiveLowerRetry::from_reduced(center,delta,
            GroundDualContactRow{slot:1,..row},fraction).is_none());
        assert!(GroundOrdinaryPositiveLowerRetry::from_reduced(center,delta,
            GroundDualContactRow{surface:0x97,..row},fraction).is_none());
        assert!(GroundOrdinaryPositiveLowerRetry::from_reduced(center,delta.map(|v|-v),
            row,fraction).is_none());
    }

    #[test]
    fn uc1_ground_original_zero_time_edge_response_retries_without_moving_the_start() {
        let body=GroundCollisionBody{id:19,generation:0,
            registered_position:[0.7394087,0.650390625,9.7864275],contact_offset:[0.;3]};
        let request=GroundCollisionMove::from_velocity(body,[0.096341975,0.,-0.05697165],1.).unwrap();
        // Directed original Type-E 5F6618 lower-slot row for this
        // exact held-W crossing, independently fed to 2DE8F8.
        let row=GroundDualContactRow{slot:0,normal_q15:[-96,32761,658],surface:0x17,
            point_offset:[0x3ac0f3ef,0xbf000000,0xbc24a73e].map(f32::from_bits),
            signed_score:f32::from_bits(0xb8d86000)};
        assert_eq!(select_ground_dual_contact_rows(request.requested_delta,&[row]),Some([Some(row),None]));
        let mut slide=GroundOrdinarySinglePlaneSlide::new(request);
        assert_eq!(slide.complete_miss().unwrap(),(request.after_certified_miss().unwrap(),None));
        assert!(slide.complete_stalled().is_none());
        assert!(slide.accept_zero_lower(row,0.001,true).is_none());
        assert!(slide.accept_zero_lower(row,0.,false).is_none());
        assert!(slide.accept_zero_lower(GroundDualContactRow{slot:1,..row},0.,true).is_none());
        let deck_normal=Some([-96i16,32761,658].map(|v|f32::from(v)/32768.));
        for guest in [
            [0.09634562581777573,0.0014260861789807677,-0.05694764107465744],
            [0.09634563326835632,0.001426108181476593,-0.05694764852523804],
            [0.09634564071893692,0.0014261084143072367,-0.056947652250528336],
        ] {
            assert_eq!(select_ground_dual_contact_rows(slide.retry().unwrap().requested_delta,
                &[row]),Some([Some(row),None]));
            assert!(slide.accept_zero_lower(row,0.,true).is_some());
            let retry=slide.retry().unwrap();
            assert_eq!(retry.initial_world_shape().unwrap().sphere_center,
                request.initial_world_shape().unwrap().sphere_center);
            assert_eq!(retry.requested_delta,guest);
        }
        assert!(slide.accept_zero_lower(GroundDualContactRow{normal_q15:[-97,32761,658],..row},0.,true).is_none());
        assert_eq!(select_ground_dual_contact_rows(slide.retry().unwrap().requested_delta,
            &[row]),Some([None,None]));
        let (accepted,normal)=slide.complete_miss().unwrap();
        let guest=[0x3dc550e0,0x3abaec00,0xbd694200].map(f32::from_bits);
        assert_eq!(accepted,guest);
        assert_eq!(normal,deck_normal);
        assert!(slide.accept_zero_lower(row,0.,true).is_some());
        assert!(slide.accept_zero_lower(row,0.,true).is_some());
        assert!(slide.retry().is_none() && slide.complete_miss().is_none());
        assert_eq!(slide.complete_stalled(),Some(([0.;3],deck_normal)));
    }

    #[test]
    fn ground_collision_keep_sweep_origin_and_owned_result_separate() {
        let body=GroundCollisionBody{id:19,generation:0,registered_position:[9.,3.,18.],
            contact_offset:[0.,0.75,0.25]};
        assert!(GroundCollisionMove::from_velocity(GroundCollisionBody{id:0,..body},[0.;3],0.).is_none());
        let request=GroundCollisionMove::from_velocity(body,[2.,0.,-4.],0.125).unwrap();
        assert_eq!(stock_idle_motion_begin([2.,-0.2,-4.]),Some([2.,0.,-4.]));
        assert_eq!(stock_idle_motion_begin([2.,f32::NAN,-4.]),None);
        assert_eq!(request.origin,[9.,3.75,18.25]);
        assert_eq!(request.requested_delta,[0.25,0.,-0.5]);
        let shape=request.initial_world_shape().expect("shape request is not a movement receipt");
        assert_eq!(shape.sphere_center,[9.,4.25,18.25]);
        assert_eq!(shape.delta,request.requested_delta);
        assert_eq!(shape.probe,GroundCollisionMove::WORLD_MOTION);
        let upper = GroundCollisionWorldSweep{sphere_center:[9.,5.,18.25],..shape};
        assert_eq!(request.world_shapes(body,0,0),Some(GroundCollisionShapeBatch::Dual([shape,upper])));
        let rounded=GroundCollisionMove::from_velocity(
            GroundCollisionBody{registered_position:[32.,32768.,-12.],..body},[0.0000001,0.0000001,0.],1.).unwrap();
        assert_eq!(rounded.after_certified_miss(),Some([0.;3]));
        assert_ne!(rounded.after_certified_miss(),Some(rounded.requested_delta));
        for (global,owner) in [(0,1),(1,0),(255,255)] {
            assert_eq!(request.world_shapes(body,global,owner),Some(GroundCollisionShapeBatch::Single(shape)));
        }
        assert!(request.world_shapes(GroundCollisionBody{generation:1,..body},0,0).is_none());
        assert!(request.world_shapes(GroundCollisionBody{registered_position:[9.,3.125,18.],..body},0,0).is_none());
        let negative_contact=GroundCollisionBody{contact_offset:[0.,-0.5,0.],..body};
        let received=GroundCollisionMove::from_velocity(negative_contact,[0.;3],0.1).unwrap();
        assert_eq!(received.initial_world_shape().unwrap().sphere_center,body.registered_position);
        assert_ne!(GroundCollisionMove::support_at(received.origin,false).unwrap().origin,
            received.initial_world_shape().unwrap().sphere_center);
        assert_eq!(GroundCollisionMove::WORLD_MOTION,GroundCollisionProbe{
            query_word:914,surface_mask:0x0400,surface_expected:0,
            radius:0.5,tolerance:0.001});
        assert_eq!(GroundCollisionMove::WORLD_MOTION.surface_filter(),(0x0400,0));
        assert_eq!(GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(0x0417),None);
        assert_eq!(GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(0x1017),Some(0x1017));
        // Operation numbers and surface admission are independent:
        // alternate physical movement still stores +8=0x400.
        let alternate=GroundCollisionProbe{query_word:786,..GroundCollisionMove::WORLD_MOTION};
        assert_eq!(alternate.job_flags(),0x02);
        assert_eq!(alternate.surface_filter(),(0x0400,0));
        assert_eq!(GroundCollisionMove::WORLD_MOTION.job_flags(),0x12);
        for (had_support,radius,drop) in [(false,0.05,-0.7),(true,0.1,-0.4)] {
            let support=GroundCollisionMove::support_at(request.origin,had_support).unwrap();
            assert_eq!(support.probe,GroundCollisionProbe{query_word:786,surface_mask:0,
                surface_expected:0,radius,tolerance:0.});
            assert_eq!(support.probe.surface_filter(),(0,0));
            assert_eq!(support.probe.type_e_candidate_pat(0x0417),Some(0x0417));
            assert_eq!(support.probe.job_flags(),0x02);
            assert_eq!(support.origin,[9.,4.1,18.25]);
            assert_eq!(support.delta,[0.,drop,0.]);
        }
        let updated=GroundCollisionBody{registered_position:[9.,3.125,18.],..body};
        let accepted=[0.125,0.25,0.];
        let support=request.support_after_sweep(updated,accepted,true).unwrap();
        assert_eq!(support.origin,[9.125,4.475,18.25]);
        assert_ne!(support.origin,GroundCollisionMove::support_at(request.origin,true).unwrap().origin);
        assert!(request.support_after_sweep(GroundCollisionBody{generation:8,..updated},accepted,true).is_none());
        assert!(request.support_after_sweep(updated,[0.,f32::NAN,0.],true).is_none());
        assert_eq!(request.finish(updated,accepted),Some([9.125,3.375,18.]));
        assert_eq!(request.finish(GroundCollisionBody{generation:8,..updated},request.requested_delta),None);
        let idle=GroundCollisionMove::from_velocity(body,[0.;3],0.125).unwrap();
        assert_eq!(idle.requested_delta,[0.;3]);
        assert_eq!(idle.finish(updated,[0.;3]),Some(updated.registered_position),
            "an independent support result is not cancelled by a zero velocity");
        assert!(GroundCollisionMove::from_velocity(body,[f32::NAN,0.,0.],0.125).is_none());
    }

    #[test]
    fn ground_support_owns_pat_speed_gate_and_secondary_drop_separately() {
        let mut state=GroundSupportState::native_birth(false);
        let ground=|pat,y|Some(GroundSupportHit{native_pat:pat,normal_y:y});
        assert!(state.supported,"original +134 starts set");
        assert_eq!(state.accept_primary(None),Some([0.,-0.5,0.]));
        assert_eq!(state.accept_primary(ground(0,0.3)),None,"fresh support does not test normal-y");
        assert_eq!(state.accept_primary(ground(0,0.4)),Some([0.,-0.5,0.]));
        assert!(state.accept_drop([0.,-0.4,0.]) && !state.supported,".4 is a strict cutoff");
        assert!(state.accept_drop([0.,-0.39,0.]) && state.supported);
        assert_eq!(state.accept_primary(ground(1<<7,1.)),Some([0.,-0.5,0.]));
        assert_eq!(state.accept_primary(ground((1<<12)|(1<<7),0.1)),None);
        assert!(state.restrict_fast_mix && state.supported);
        assert_eq!(state.accept_primary(None),Some([0.,-0.5,0.]));
        assert!(state.restrict_fast_mix,"miss cannot clear +131");
        assert!(state.accept_drop([0.,-0.1,0.]) && state.supported && state.restrict_fast_mix);
        assert_eq!(state.accept_primary(ground(0,0.8)),None);
        assert!(state.supported && !state.restrict_fast_mix);
        let sloped=[0.,0.6,0.8];
        assert!(!state.accept_world_normal(sloped,1<<7));
        assert!(!state.accept_world_normal([1.,0.,0.],0));
        assert!(state.accept_world_normal(sloped,0));
        assert!(!state.accept_world_normal([0.9,0.3,0.],0));
        assert!(!state.accept_world_normal([0.9,0.4,0.],0), "2DEFFC is strict against TOC .4");
        assert_eq!(state.normal(),sloped,"failed world candidates cannot replace +0");
        let above=f32::from_bits(0.4_f32.to_bits()+1);
        assert!(state.accept_world_normal([0.9,above,0.],0));
        assert_eq!(state.normal(),[0.9,above,0.]);
        assert!(state.accept_world_normal(sloped,0));
        assert_eq!(state.normal(),sloped);
        assert_eq!(state.accept_primary(ground(0,0.95)),None);
        assert_eq!(state.normal(),sloped,"the primary probe votes but cannot publish the world normal");
        assert_eq!(state.accept_primary(None),Some([0.,-0.5,0.]));
        assert_eq!(state.normal(),[0.,1.,0.],"unsupported long drop returns global up");
        assert!(state.accept_world_normal([1.,0.,0.],(1<<12)|(1<<7)));
        assert_eq!(state.normal(),[0.,1.,0.],"a world sweep does not set support");
        assert!(state.accept_drop([0.,-0.1,0.]));
        assert_eq!(state.normal(),[1.,0.,0.],"the newly valid flag exposes the retained world result");
    }

    #[test]
    #[ignore = "uses the original installed UC1 PPU ground input implementation"]
    fn uc1_retail_ground_input_and_turn_sources_preserve_typed_writers() -> Result<()> {
        let disc = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN")
            .context("set ND_UC1_MAIN")?);
        let elf = std::fs::read(disc.ancestors().nth(2).context("stock USRDIR")?.join("EBOOT.elf"))?;
        let word = |address: usize| -> u32 {
            u32::from_be_bytes(elf[address - 0x10000..address - 0x10000 + 4].try_into().unwrap())
        };
        // Decoded threshold, gait setter, and two distinct initial
        // animation clock inputs (BCUS98103 clear executable).
        let retail_data = |address: usize| {
            u32::from_be_bytes(elf[address - 0x1000_0000 + 0x7c_0000..
                address - 0x1000_0000 + 0x7c_0000 + 4].try_into().unwrap())
        };
        for lane in 0..4 {
            assert_eq!(retail_data(0x1007_8620+lane*4),0x3f7f_be77);
        }
        for (at,instruction) in [
            (0x376e94,0x4838_81ed), (0x6ff140,0x1063_f4ea), (0x6ff158,0x1021_04ea),
            (0x6ff220,0x1231_0ac6), (0x6ff354,0x1084_0c6a), (0x6ff358,0x1042_046a),
            (0x6ff360,0x1063_512e), (0x6ff364,0x1040_18ae),
            (0x370928,0x813f_0144), (0x3709fc,0x817f_0148), (0x370a54,0x9150_0000),
            (0x370ab4,0x9130_0010), (0x2b8dfc,0x8169_0070), (0x2b8e08,0x8149_0008),
            (0x2b8e74,0x7c20_49ce), (0x2b8ea8,0x7c00_39ce),
            (0x37fdd0,0xf821_fe11), (0x37ff40,0x93e4_001c), (0x380064,0x1021_602e),
            (0x38012c,0x4837_ef55), (0x380414,0x11ad_602e), (0x380598,0x11ad_602e),
            (0x38063c,0x9086_001c), (0x370ea4,0x4833_c89d), (0x6ad7e0,0xd1ab_0008),
        ] {assert_eq!(word(at),instruction,"original quaternion producer at {at:x}");}
        assert_eq!(retail_data(0x100a_8728), sid("run")); // requested
        assert_eq!(retail_data(0x100a_8738), sid("run")); // live
        assert_eq!(retail_data(0x100a_87a8 + 0x34), 0x7b_8c10);
        assert_eq!(word(0x7b_8c10), 0x28_5fc8);
        // The second speed spring is gated by the original separate
        // 'Enable Sprint' variable, not physical pressure. The retail
        // opt-in lives in zero-initialized storage, beyond file-backed data.
        assert_eq!(word(0x795244),0x1061_6488);
        assert_eq!(word(0x796a50),0x1061_6488);
        let label=word(0x796a4c) as usize-0x1000_0000+0x7c_0000;
        assert_eq!(&elf[label..label+14],b"Enable Sprint\0");
        let be64=|offset:usize|u64::from_be_bytes(elf[offset..offset+8].try_into().unwrap());
        let writable_load=64+3*56;
        let base=be64(writable_load+16);
        assert!(0x1061_6488>=base+be64(writable_load+32)
            && 0x1061_6488<base+be64(writable_load+40));
        for (at,instruction) in [
            (0x2824f4,0x8809_0000),(0x28250c,0xf803_0068),(0x28251c,0xf803_0068),
            (0x2b455c,0x80de_8500),(0x2b4560,0x4bdc_ab19),(0x7f0cc,0x937d_002c),
        ] {assert_eq!(word(at),instruction,"retail sprint enable owner at {at:x}");}
        for (at, instruction) in [
            (0x2832dc,0x419c_0154), (0x283444,0x2fa0_001e), (0x283448,0x409d_fe98),
            (0x283480,0xf803_0060), (0x2848b8,0x3c00_403c), (0x2848c8,0x6000_9d87),
            (0x284900,0x900a_0000), (0x284918,0x8089_0000), (0x28491c,0x812b_0034),
            (0x28600c,0x908b_0000), (0x286070,0x7f80_1800),
            (0x286294,0x9009_004c), (0x286298,0x9169_0048), (0x286444,0x9009_004c),
            (0x286448,0x9169_0048), (0x371ac0,0x419c_00e0), (0x372818,0xc01f_0068),
            (0x372754,0xd01f_01e4),
            (0x28fee8,0xefc1_0072), (0x290304,0x419e_0d94), (0x29109c,0x4bff_bea5),
            (0x290360,0x8003_0080), (0x290364,0x2f80_0001), (0x29036c,0x8003_007c),
            (0x290378,0xc1a3_0074), (0x290388,0xc183_0078), (0x2903a0,0xc003_0070),
            (0x2903d4,0x419e_0864), (0x290408,0x4be6_7e91), (0x290438,0x4bff_3319),
            (0x281fe8,0x3860_0084), (0x282030,0x3cc0_3f80), (0x282048,0x90c9_0010),
            (0x282074,0x90e9_0038), (0x282038,0x9009_003c),
            (0x2820a8,0x900b_0020), (0x2820ac,0x910b_002c), (0x282084,0x910b_0030),
        ] { assert_eq!(word(at),instruction,"retail instruction at {at:x}"); }
        for (at,instruction) in [
            (0x2851a8,0xc01e_84a4), (0x2851b0,0x391f_00c0), (0x2851e0,0x11ad_006e),
            (0x2851ec,0xedad_0032), (0x285250,0xed20_002c), (0x285254,0xff89_5000),
            (0x285264,0x409d_0018), (0x28526c,0xec00_4824), (0x2852bc,0xd01f_00b4),
            (0x2852f8,0x7c00_31ce), (0x29026c,0x389f_00a0), (0x290278,0x4804_dd29),
            (0x2ddfa4,0x7c40_49ce), (0x2e0d60,0x7d00_50ce), (0x2e0e58,0x1048_106e),
        ] {assert_eq!(word(at),instruction,"original collision velocity producer at {at:x}");}
        for (at,expected) in [
            (0x2e0c50,0x4bff_fda1),(0x2e0ab8,0x1041_000a),(0x2e0abc,0x4bff_de3d),
            (0x28281c,0x1000_0b2c),(0x28282c,0x1021_032c),
            (0x282848,0x104d_106a),(0x28284c,0x4805_b755),
            (0x2e0ae4,0x3979_0070),(0x2e0af0,0x7c00_58ce),
            (0x2e0b28,0x1041_000a),(0x2e0b2c,0x1042_f80a),
            (0x2e0b30,0x4bff_f599),(0x2e0b64,0x3979_0070),(0x2e0bc8,0x1042_f80a),
            (0x2de8b0,0x1001_004a),(0x2de8e0,0x9125_0004),
            (0x2de8e8,0x9165_0008),(0x2de8ec,0x90e5_000c),
            (0x2de9ec,0x3d60_3f00),(0x2de9fc,0x7966_002c),(0x2dea70,0x13a2_080a),
            (0x2deb08,0x105d_ec84),(0x2deb10,0x107f_fc84),(0x2deb3c,0x4bff_f49d),
            (0x2deb50,0x419c_0590),(0x2df118,0x1040_984a),
            (0x2e0aa8,0x3940_0000),(0x2deaf8,0x3800_0392),(0x2de2fc,0xc05e_8064),
            (0x2de30c,0x4802_31f5),(0x300ce0,0x1000_606a),(0x2e0160,0xc03e_8044),
            (0x2e01b4,0x3800_0312),(0x2e00d8,0x8803_0086),(0x2e03d4,0xc03e_8024),
            (0x2e0428,0x3800_0312),(0x2dec34,0x419e_03a4),(0x2dec74,0x7c00_f9ce),
            (0x2df000,0x419d_fc44),(0x2ddfb8,0x8803_0086),(0x2ddfd0,0x7c40_18ce),
            (0x2ddf4c,0x3960_0001),(0x2ddf7c,0x9963_0086),(0x2ddf98,0x7c20_19ce),
            (0x7980ec,0x0000_0000),(0x7980b8,0x3f00_0000),(0x7980cc,0x3eb3_3333),
            (0x7980d4,0xbecc_cccd),(0x7980dc,0x3dcc_cccd),(0x7980f4,0xbf33_3333),
            (0x7980fc,0x3d4c_cccd),(0x79811c,0x3a83_126f),
            (0x2e01fc,0x7809_a7e2),(0x2e0208,0x7800_cfe2),(0x2e020c,0x993f_0083),
            (0x2e0218,0x993f_0086),(0x2e0238,0x3c00_bf00),(0x2e02d0,0x4bff_e629),
            (0x2e036c,0x409c_000c),(0x2e0374,0x981f_0086),(0x2e0484,0xff8d_0000),
            (0x2e04c8,0x981f_0083),
            (0x5d7dd0,0x5408_e77a),(0x5d7dd4,0x540a_eef6),(0x5d7dd8,0x540b_cfbc),
            (0x5d7ddc,0x5409_bf38),(0x5d7de8,0x5408_deb4),(0x5d7dec,0x540a_ce30),
            (0x5d7df0,0x5407_cdac),(0x5d7df8,0x5400_cdee),(0x5d808c,0x901f_0060),
            // Request family is separate from the two surface
            // halfwords and never aliases the returned PAT word.
            (0x2deb18,0x3800_0400),(0x2deb2c,0x9001_0088),(0x2deb34,0x9261_0084),
            // The two independent bytes choose the batch; the second
            // sphere's original offset and both radii are explicit.
            (0x2de000,0x817e_8060),(0x2de018,0x880b_0000),(0x2de0e4,0x409e_020c),
            (0x2de0e8,0x8903_0085),(0x2de0f0,0x409e_0200),(0x2de0f8,0xc03e_8064),
            (0x2de0fc,0x3d20_3f40),(0x2de11c,0x3f20_3f00),(0x2de138,0x1002_080a),
            (0x2de150,0x38a0_0002),(0x2de154,0x9321_0110),(0x2de158,0x9321_01a0),
            (0x2de164,0x4802_383d),(0x798118,0x1061_7200),(0x79811c,0x3a83_126f),
            (0x2e01dc,0x9161_00a4),(0x2e01e0,0x9161_00a8),
            (0x2e0450,0x9161_0074),(0x2e0454,0x9161_0078),
            (0x300d58,0x801b_0008),(0x300d5c,0xb003_000c),
            (0x300d70,0x801b_0004),(0x300d74,0xb003_000e),
            (0x301394,0xa01f_0006),(0x301398,0x901b_002c),
        ] {
            assert_eq!(word(at),expected,"stock collision/registered transform acceptance at {at:#x}");
        }
        // Exact sphere dispatch, not the neighboring ray SIMD job.
        assert_eq!(word(0x7b0cb0-32760),0x7c50a8);
        assert_eq!(word(0x7c50a8),0x5ffd80);
        let shuffle_at=0x1006c170-0x1000_0000+0x7c_0000;
        assert_eq!(&elf[shuffle_at..shuffle_at+16],
            &[2,3,18,19,6,7,22,23,10,11,26,27,14,15,30,31]);
        for (at,instruction) in [
            (0x541298,0x4809_6969),(0x5ffdd0,0x4bff_f651),(0x5ff2a8,0x4bff_7371),
            (0x5f68ac,0xb0a1_3620),(0x5f68b0,0xb181_3630),(0x5f7c90,0x7c00_e8ce),
            (0x5f86a4,0x1263_b046),(0x5fc99c,0x10e9_7404),(0x5fc9dc,0x1127_7046),
            (0x5fdf64,0x1021_18ab),(0x5fdf78,0x1000_18ab),(0x5ff694,0x7c20_51ce),
        ] {assert_eq!(word(at),instruction,"stock sphere raw tag to contact +6 at {at:#x}");}
        for (at,instruction) in [
            (0x29005c,0x1180_62c6), (0x290070,0x101f_482e), (0x290078,0x100b_032a),
            (0x290080,0xc17e_82e8), (0x29008c,0xff80_f000), (0x290094,0xedbe_682a),
            (0x2900cc,0xd1bf_00d8), (0x290b4c,0x7c00_41ce), (0x2b4bd4,0xd123_034c),
            (0x2b4c04,0xd1a3_0350), (0x2b4c2c,0xec09_583a), (0x2b4c30,0xed89_533a),
            (0x2b4c34,0xed29_6a3a), (0x2b0e3c,0x483f_f31d), (0x2b0e58,0xf81f_0328),
        ] {assert_eq!(word(at),instruction,"original desired direction at {at:x}");}
        assert_eq!(word(0x795298),0x3f33_3333);
        assert_eq!(word(0x7953e0),0x3f00_0000);
        assert_eq!(retail_data(0x1000_0940),0x0da2_4260);
        assert_eq!(word(0x795428),0x38d1_b717);
        assert_eq!(word(0x795454),0x4170_0000);
        assert_eq!(word(0x795260), 0x3f73_3333); // ordinary run power <0.95
        assert_eq!(word(0x79be8c), 0); // fmod negative-only adjustment
        assert_eq!(word(0x79bea4), (-1000_f32).to_bits()); // pace override comparison
        assert_eq!(word(0x7954c0), 0x1003_1c10);
        assert_eq!(word(0x795194), 0x1001_4d50);
        assert_eq!(retail_data(0x1003_1c10), u32::from_be_bytes(*b"walk"));
        assert_eq!(retail_data(0x1001_4d50), u32::from_be_bytes(*b"bind"));
        // Ground springs read distinct native conditions. These are exact
        // retail instructions, not reasons inferred from the host bindings.
        assert_eq!(word(0x51fd64), 0x813f_0028);
        assert_eq!(word(0x51fd68), 0x5520_077a);
        assert_eq!(word(0x51fd74), 0x5520_06f6);
        assert_eq!(word(0x51ff20), 0x5520_0738);
        assert_eq!(word(0x51ffa8), 0x4800_42e1);
        assert_eq!(word(0x5242bc), 0x906b_0000);
        assert_eq!(word(0x28eda4), 0x4829_435d);
        assert_eq!(word(0x28edac), 0x2f83_0001);
        assert_eq!(word(0x2824f4), 0x8809_0000);
        assert_eq!(word(0x282508), 0xe80b_0008);
        assert_eq!(word(0x28250c), 0xf803_0068);
        assert_eq!(word(0x28251c), 0xf803_0068);
        assert_eq!(word(0x28ee0c), 0xe81f_0068);
        // The scalar becomes two float writes to the move-ctrl payload.
        assert_eq!(word(0x28eec8), 0xffc0_0890);
        assert_eq!(word(0x28f1f4), 0xffc0_0890);
        assert_eq!(word(0x28eee8), 0x6084_21ee);
        assert_eq!(word(0x28f214), 0x6084_21ee);
        assert_eq!(word(0x28ef74), 0xd009_0020);
        assert_eq!(word(0x28ef8c), 0xd009_001c);
        assert_eq!(word(0x376afc), 0x801f_0064);
        assert_eq!(word(0x376b10), 0xd003_0058);
        assert_eq!(word(0x376b34), 0xc1bf_0060);
        assert_eq!(word(0x376b40), 0xd003_0058);
        assert_eq!(word(0x376b6c), 0xec0c_0028);
        assert_eq!(word(0x376b78), 0xd1a3_0058);
        assert_eq!(word(0x376ce8), 0x8089_001c);
        assert_eq!(word(0x376cfc), 0x80ab_001c);
        assert_eq!(word(0x376db8), 0x1021_604a);
        assert_eq!(word(0x376dcc), 0x1021_602e);
        assert_eq!(word(0x376e04), 0x913f_0000);
        assert_eq!(word(0x376e08), 0x90ff_0008);
        assert_eq!(word(0x376e94), 0x4838_81ed);
        assert_eq!(word(0x376f44), 0x901f_0000);
        // ANIM input port 1.2 -> node +104 -> +488 -> ClipPlayer +20
        // (normal no-frame-override path). Node +100 defaults to -1.
        assert_eq!(word(0x1a528), 0x397f_0060);
        assert_eq!(word(0x1a554), 0x9169_0004);
        assert_eq!(word(0x371508), 0x3c60_bf80);
        assert_eq!(word(0x371524), 0x9065_0000);
        assert_eq!(word(0x3726d8), 0xc3ff_0064);
        assert_eq!(word(0x372818), 0xc01f_0068);
        assert_eq!(word(0x37281c), 0xd01f_01e8);
        assert_eq!(word(0x372740), 0x4bcd_1541);
        assert_eq!(word(0x43c8c), 0xd023_0014);
        assert_eq!(word(0x784634), 30_f32.to_bits());
        for (a, value) in [(0x795368, 0.4_f32), (0x7953c0, 1.2),
            (0x7953c8, 0.98), (0x7953d0, 0.75), (0x7953d8, 0.375)] {
            assert_eq!(word(a), value.to_bits());
        }
        // The player owns the actual GroundMoveController at +236.
        assert_eq!(word(0x2c19a4), 0x907f_00ec);
        assert_eq!(word(0x2897c8), 0x814f_00ec);
        // OldPlayer +1240 input object, then radial map, magnitude/direction
        // postprocess, and projection through the current movement basis.
        assert_eq!(word(0x289638), 0x3863_04d8);
        assert_eq!(word(0x28969c), 0x4be9_38fd);
        assert_eq!(word(0x11d03c), 0x4bfb_27ed);
        assert_eq!(word(0x11d090), 0x4bff_f3d1);
        assert_eq!(word(0x11c4cc), 0xed80_002c);
        assert_eq!(word(0x11c568), 0xd3df_0274);
        assert_eq!(word(0x11d0bc), 0xd1bd_027c);
        assert_eq!(word(0x2896b4), 0x4802_b4e5);
        assert_eq!(word(0x2b4c3c), 0xd184_0298);
        assert_eq!(word(0x78b748), 0.5f32.to_bits());
        assert_eq!(word(0x78b750), 1.0f32.to_bits());
        // +1876 magnitude, +1904 world direction.
        assert_eq!(word(0x2897c4), 0x3969_0770);
        assert_eq!(word(0x2897dc), 0xc029_0754);
        assert_eq!(word(0x2897f8), 0x8128_001c);
        assert_eq!(word(0x289820), 0x1040_0484);
        // Power ingress and its eventual speed callback use the same +264.
        assert_eq!(word(0x28fee8), 0xefc1_0072);
        assert_eq!(word(0x28fff4), 0xd3df_0108);
        assert_eq!(word(0x28ee9c), 0xc03f_0108);
        assert_eq!(word(0x28ffe8), 0x2fa0_004a);
        assert_eq!(word(0x284b00), 0x93bf_0108);
        // The source normal is from the collision receiver's valid byte
        // and frame, not the renderer or the fallback walking sensor.
        assert_eq!(word(0x289ce4), 0x4805_42cd);
        assert_eq!(word(0x2ddfb8), 0x8803_0086);
        assert_eq!(word(0x2ddfd0), 0x7c40_18ce);
        assert_eq!(word(0x289cf8), 0x8149_0020);
        assert_eq!(word(0x284048), 0x1382_1484);
        assert_eq!(word(0x2842dc), 0x103c_084a);
        assert_eq!(word(0x284424), 0xd1bf_0088);
        assert_eq!(word(0x28ea20), 0x6c60_b041);
        assert_eq!(word(0x28ea24), 0x2f80_bb0e);
        assert_eq!(word(0x28ea38), 0x901f_0044);
        assert_eq!(word(0x287520), 0x3c00_4fbe);
        assert_eq!(word(0x28f45c), 0xd16b_0000);
        assert_eq!(word(0x28f464), 0xd3ff_0044);
        Ok(())
    }

    #[test]
    fn uc1_original_ground_speed_separates_stick_curves_live_policy_and_turn() {
        let mut input = GroundSpeedInput { power: 1., requested_mode: sid("run"),
            live_mode: sid("run"), walk_scale: 1., run_scale: 1., blends: [0.; 3],
            turn_delta: 0., restrict_fast_mix: false };
        // Replay against the original 0x282528 instruction slice; the
        // directed default values are not substitutes for its state fields.
        assert_eq!(input.evaluate(), Some(4.));
        input.power = 0.5;
        assert!((input.evaluate().unwrap() - 1.957_894_8).abs() < 1e-6);
        input.power = 0.949;
        assert!((input.evaluate().unwrap() - 2.997_684_2).abs() < 1e-6);
        input.power = 0.95;
        assert_eq!(input.evaluate(), Some(0.));
        input.power = 0.951;
        assert!((input.evaluate().unwrap() - 3.02).abs() < 1e-6);
        input.power = 1.;
        input.turn_delta = -12.;
        assert_eq!(input.evaluate(), Some(1.25));
        input.turn_delta = 0.;
        input.live_mode = sid("walk");
        input.walk_scale = 0.5;
        assert!((input.evaluate().unwrap() - 0.9).abs() < 1e-6);
        input.blends[1] = f32::NAN;
        assert_eq!(input.evaluate(), None);
    }

    #[test]
    fn uc1_player_graph_rejects_invalid_header_and_relocations() {
        assert!(NeutralIdle::read(&[]).is_err());
        let mut header = [0u8; 64];
        header[..4].copy_from_slice(b"GRAF");
        header[7] = 4;
        header[11] = 48;
        header[51] = 3;
        assert!(NeutralIdle::read(&header).is_err());
        header[55] = 16;
        header[59] = 16;
        assert!(NeutralIdle::read(&header).is_err());
    }

    #[test]
    fn uc1_neutral_overlay_staggers_once_with_the_original_30hz_span() {
        let mut sequence = 0;
        // Six 15 Hz keys span five authored intervals or ten ticks.
        for frame in [1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1] {
            assert_eq!(next_neutral_overlay_sample(&mut sequence, 6, 15.),
                Some(frame as f32 / 30.));
        }
        assert_eq!(sequence, 11);
        assert_eq!(next_neutral_overlay_sample(&mut sequence, 1, 15.), None);
        assert_eq!(next_neutral_overlay_sample(&mut sequence, 6, f32::INFINITY), None);
        assert_eq!(sequence, 11);
    }

    #[test]
    #[ignore = "requires the original external UC1 proto graph and clear executable"]
    fn uc1_retail_player_graph_resolves_the_native_idle_pair() -> Result<()> {
        let disc = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let original = std::fs::read(disc.ancestors().nth(4).context("installed UC1")?.join(PATH))?;
        let idle = NeutralIdle::read(&original)?;
        assert_eq!((idle.base.as_str(), idle.delta.as_str()), ("idle-base-big2", "idle"));
        assert_eq!(idle.overlay_weight, 1.);
        assert!(idle.stagger_overlay);
        for (at, v) in [
            (4, 5u32), (0x5e7d0, 0x5ef33), (0x5e550, sid("LocoAnimNode")),
            (0x4eec, sid("run")), (0x5e4d4, 0x80000000),
            (0x5e548, 0x000b52e7), (0x5e560, 0xffff52e7),
            (0x5e7d8, 1.0f32.to_bits()), (0x5e4d0, 0x00ff000a),
            (0x5e4e8, 0x0003ffff), (0x5e798, 0x00040003), (0x5e7a4, 0x00000100),
            (0x5e7bc, 0), (0x5e7c0, 0.5f32.to_bits()), (0x5e7b0, 0),
            (0x5e72c, 0x01010101),
        ] {
            let mut wrong = original.clone();
            wrong[at..at + 4].copy_from_slice(&v.to_be_bytes());
            assert!(NeutralIdle::read(&wrong).is_err(), "accepted changed data at {at:#x}");
        }
        Ok(())
    }
}

#[test]
#[ignore = "uses the installed original UC1 player GRAF"]
fn uc1_retail_mirror_birth_verifies_its_own_native_base_registration() -> Result<()> {
    let main = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut bytes = std::fs::read(main.ancestors().nth(4).context("mounted disc")?.join(PATH))?;
    let elf = std::fs::read(main.ancestors().nth(2).context("original USRDIR")?.join("EBOOT.elf"))?;
    let word=|a:usize|u32::from_be_bytes(elf[a-0x10000..a-0xfffc].try_into().unwrap());
    assert_eq!(word(0x7b9220),0x002a_e120,"*mirror* factory descriptor");
    assert_eq!(word(0x2ae190),0x3920_0000,"factory initializes the stored word to zero");
    assert_eq!(word(0x2ae198),0x913f_0018,"factory stores original +24");
    assert_eq!(word(0x2ae1a0),0x913f_0010,"same initializer records +16 independently");
    assert_eq!(word(0x28c96c),0x4802_ae05,"RequestTurn queries current mirror");
    let (node, constants) = {
        let file = PlayerGraph::read(&bytes)?;
        let base = file.export("*player-base*")?;
        assert_eq!(GroundMirrorBirth::read(&file)?.initial_word(), 0);
        (file.ptr(base + 8)? + 4 * 24, file.ptr(base + 16)?)
    };
    let old = bytes[node..node + 4].to_vec();
    bytes[node..node + 4].copy_from_slice(&sid("LocoAnimNode").to_be_bytes());
    assert!(GroundMirrorBirth::read(&PlayerGraph::read(&bytes)?).is_err());
    bytes[node..node + 4].copy_from_slice(&old);
    let word = PlayerGraph::read(&bytes)?.word(constants)?;
    bytes[constants..constants + 4].copy_from_slice(&(0x0004_0000 | (word & 0xffff)).to_be_bytes());
    assert!(GroundMirrorBirth::read(&PlayerGraph::read(&bytes)?).is_err());
    Ok(())
}

#[test]
#[ignore = "uses the installed original UC1 player GRAF"]
fn uc1_retail_aim_controller_nodes_belong_to_the_player_base_graph() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut bytes = std::fs::read(root.ancestors().nth(4).context("installed game root")?.join(PATH))?;
    let (controller_start, pistol_aim_word) = {
        let file = PlayerGraph::read(&bytes)?;
        let base = file.export("*player-base*")?;
        let nodes = file.ptr(base + 8)?;
        let constants = file.ptr(base + 16)?;
        let data = file.ptr(base + 20)?;
        assert_eq!(nodes, 0x2a304);
        assert_eq!(file.word(constants + 3 * 8)?, 0x0008_0003);
        assert_eq!(file.word(constants + 3 * 8 + 4)?, 0x0100_0065);
        (nodes + 8 * 24, data + 3 * 4)
    };
    let bank = AimControllers::read(&bytes)?;
    for (i, label) in AimControllers::LABELS.into_iter().enumerate() {
        let typed = bank.control(sid(label)).context("typed controller")?;
        assert_eq!(typed.name, label);
        assert_eq!(typed.aim_word, if i == 0 { 0.25f32.to_bits() } else { 0.5f32.to_bits() });
        assert!(typed.admits_initial_aim());
    }
    assert!(bank.control(sid("*idle-pistol-draw-twoarms*")).is_none(),
        "a distinct draw pose is not an aim-controller node");
    let field = |bits: u32, bytes: &mut [u8]| {
        bytes[pistol_aim_word..pistol_aim_word + 4].copy_from_slice(&bits.to_be_bytes());
    };
    let pistol = |bytes: &[u8]| -> Result<AimControl> {
        AimControllers::read(bytes)?.control(sid("*pistol-ctrl*")).context("pistol controller")
    };
    field(0, &mut bytes);
    assert!(!pistol(&bytes)?.admits_initial_aim(), "native compare reads this word, not the node's presence");
    field((-0.0f32).to_bits(), &mut bytes);
    assert!(pistol(&bytes)?.admits_initial_aim(), "the native word test distinguishes the zero bit patterns");
    bytes[controller_start..controller_start + 4].copy_from_slice(&0u32.to_be_bytes());
    assert!(AimControllers::read(&bytes).is_err(), "known name alone must not admit a wrong node class");
    Ok(())
}

#[test]
#[ignore = "uses the installed original UC1 player GRAF"]
fn uc1_retail_stationary_draw_is_bound_to_the_original_pistol_ports() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut bytes = std::fs::read(root.ancestors().nth(4).context("installed game root")?.join(PATH))?;
    let draw = StationaryPistolDraw::read(&bytes)?;
    assert_eq!(draw, StationaryPistolDraw {
        grab_add: "idle^p-grab-add", grab_partial: "idle^p-grab-twoarms",
        draw_add: "p-grab^idle-gunout-add-m", draw_partial: "p-grab^idle-gunout-twoarms",
    });
    // Redirect the native +0x5c output to a valid but wrong GRAF export.
    // The node itself and the new export both still exist.
    let at = 0x3b968;
    bytes[at..at+4].copy_from_slice(&sid("*idle-pistol-draw-add-m*").to_be_bytes());
    assert!(StationaryPistolDraw::read(&bytes).is_err());
    Ok(())
}
