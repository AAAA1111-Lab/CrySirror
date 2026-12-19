// SPDX-License-Identifier: MPL-2.0
//! UC3 two-participant actions. Forced lists are hashes in melee.bin,
//! not clip names or indices in player-combos.bin.
use super::{ScriptPair, Stage, World, movie_load, sid};
use crate::{
    dc::Dc,
    ss::{Animate, Runtime},
};
use anyhow::{Context, Result, ensure};

#[derive(Clone, Copy)]
pub(super) struct Action {
    id: u32,
    clips: [u32; 2],
    predicate: u32,
    callback: u32,
    interrupt_lock: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Playing {
    action: Action,
    owner: ScriptPair,
}

fn candidates(dc: &Dc, list: u32) -> Result<Vec<u32>> {
    let Some(module) = dc.module(sid("melee")) else {
        return Ok(Vec::new());
    };
    let m = &dc.mem;
    for &(_, map) in &module.entries {
        if m.type_of(map)? != 0x05dc_df85 {
            continue;
        }
        let count = m.u32(map)?;
        ensure!(count <= 65536, "melee list map size");
        let keys = m.u32(map + 4)?;
        let values = m.u32(map + 8)?;
        for i in 0..count {
            if m.u32(keys + 4 * i)? != list {
                continue;
            }
            let row = m.u32(values + 4 * i)?;
            let n = m.u32(row)?;
            ensure!(n <= 4096, "melee action list size");
            let ids = m.u32(row + 4)?;
            return (0..n).map(|j| m.u32(ids + 4 * j)).collect();
        }
    }
    Ok(Vec::new())
}

/// 5F49D8 skips only the descriptor which carries bit zero at +14
/// when its selection context marks air punch unavailable. Grounded
/// Square and unflagged ordinary or directed actions retain their owner.
fn ordinary_action_allowed(dc:&Dc,id:u32,delay:bool)->Result<bool> {
    if !delay || !dc.uc3 || dc.uc1 { return Ok(true); }
    let Some(&at)=dc.symbols.get(&id) else { return Ok(true); };
    Ok(dc.mem.type_of(at)? != 0x187b_b094 || dc.mem.u32(at+0x14)? & 1 == 0)
}

fn paired(dc: &Dc, id: u32) -> Result<Option<Action>> {
    let Some(&at) = dc.symbols.get(&id) else {
        return Ok(None);
    };
    let m = &dc.mem;
    if m.type_of(at)? != 0x187b_b094 || m.u32(at)? != id {
        return Ok(None);
    }
    let mut clips = [0; 2];
    for (k, clip) in clips.iter_mut().enumerate() {
        let track = m.u32(at + 0x18 + 4 * k as u32)?;
        if track == 0 || m.type_of(track)? != 0xfcae_612c || m.u32(track)? != 2 {
            return Ok(None);
        }
        *clip = m.u32(track + 4)?;
    }
    let predicate = m.u32(at + 0x24)?;
    let table = m.u32(at + 0x2c)?;
    if predicate == 0
        || m.type_of(predicate)? != sid("script-lambda")
        || table == 0
        || m.u32(table)? != 1
    {
        return Ok(None);
    }
    let event = m.u32(table + 4)?;
    if m.u32(event)? != 0 || m.u32(event + 4)? != 0 || m.u32(event + 16)? != 0x2400_0000 {
        return Ok(None);
    }
    let callback = m.u32(event + 8)?;
    if callback == 0 || m.type_of(callback)? != sid("script-lambda") {
        return Ok(None);
    }
    Ok(Some(Action {
        id,
        clips,
        predicate,
        callback,
        // The accepted table above has exactly one kind-36 callback,
        // so it cannot have an event-94 override. 62BAE4 reads bit 8.
        interrupt_lock: m.u32(at + 0x14)? & 0x100 != 0,
    }))
}

const LONDON_ENTER:u32=0x992f_9353;
const LONDON_ENTER_TRACKS:[u32;2]=[0x514c_ba10,0x75cd_3d1a];
const LONDON_HOLD_LOGICAL:[u32;2]=[0x9213_085b,0xa63f_3ff9];
const LONDON_HOLD_TRACKS:[u32;2]=[0xd297_c174,0xdc8f_ce53];
const LONDON_STRUGGLE_LOGICAL:[u32;2]=[0xcf7d_d9fb,0x6357_0647];
const LONDON_STRUGGLE_TRACKS:[u32;2]=[0xc970_079d,0xedf1_8097];
const LONDON_HOLD_CONFIG:u32=0x6f37_afe8;

/// 634380 -> 62B500 evaluates a timed event against the owned
/// AnimAction samples, in units of 30 Hz (61B1B4 / 619678).
/// Kind 15 dispatches 62FAA0 -> the defender's 616FC0 receiver.
pub(super) fn london_hold_event(dc:&Dc, anim_sets:&crate::anim_sets::AnimSets)->Result<Option<f32>> {
    let (Some(&at),Some(&cfg))=(dc.symbols.get(&LONDON_ENTER),dc.symbols.get(&LONDON_HOLD_CONFIG))
        else { return Ok(None) };
    let m=&dc.mem;
    let table=m.u32(at+0x2c)?;
    if table==0 || m.u32(table)?!=1 { return Ok(None); }
    let event=m.u32(table+4)?;
    let timing=m.u32(event+0x0c)?;
    let anim_set=sid("*grapple-bear-hug*");
    if timing==0 || m.u32(event+0x10)?!=0x0f00_0000 || m.u32(event+0x14)?!=LONDON_HOLD_CONFIG
        || m.type_of(cfg)?!=0x5b9b_5ada || m.u32(cfg)?!=anim_set || m.u32(timing+4)?!=0x0200_0000
        || LONDON_HOLD_LOGICAL.map(|id|anim_sets.resolve(&[anim_set],id))!=LONDON_HOLD_TRACKS
        || LONDON_STRUGGLE_LOGICAL.map(|id|anim_sets.resolve(&[anim_set],id))!=LONDON_STRUGGLE_TRACKS
    { return Ok(None); }
    let frame=crate::anim::half((m.u32(timing)?>>16) as u16);
    Ok((frame.is_finite() && frame>0.).then_some(frame))
}

/// 608c1c -> 5f6b3c looks up the action, independent of the prior
/// player attack list. The London stage enters with NPC first, hero
/// second. These tracks are distinct from the escape asset/roles.
pub(super) fn london_enter_clips(dc:&Dc)->Result<Option<[u32;2]>> {
    let Some(&at)=dc.symbols.get(&LONDON_ENTER) else {return Ok(None);};
    let m=&dc.mem;
    if m.type_of(at)?!=0x187b_b094 || m.u32(at)?!=LONDON_ENTER || m.u32(at+0x24)?!=0 {return Ok(None);}
    for (i,expected) in LONDON_ENTER_TRACKS.into_iter().enumerate() {
        let p=m.u32(at+0x18+i as u32*4)?;
        if p==0 || m.type_of(p)?!=0xfcae_612c || m.u32(p)?!=2 || m.u32(p+4)?!=expected {return Ok(None);}
    }
    Ok(Some(LONDON_ENTER_TRACKS))
}

pub(super) const LONDON_ESCAPE: u32 = 0xa678_03e8;
const LONDON_ESCAPE_CLIPS: [u32; 2] = [0xe6e6_bd61, 0xb307_0938];

/// The authored reverse action with two null optionals is distinct from both the
/// five-argument grapple birth and a predicate-selected punch. Preserve its
/// transported secondary role flag and independently authored event records.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LondonEscapeEvent {
    kind: u8,
    start: Option<f32>,
    stop: Option<f32>,
    payload: u32,
    lambda: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LondonEscapeData {
    predicate: u32,
    events: [LondonEscapeEvent; 5],
}

fn london_escape_data(dc: &Dc) -> Result<Option<LondonEscapeData>> {
    let Some(&at) = dc.symbols.get(&LONDON_ESCAPE) else { return Ok(None) };
    let m = &dc.mem;
    let predicate = m.u32(at + 0x24)?;
    if m.type_of(at)? != 0x187b_b094 || m.u32(at)? != LONDON_ESCAPE
        || (m.u32(at + 8)? >> 8) & 0xff != 9
        || predicate == 0 || m.type_of(predicate)? != sid("script-lambda")
        || m.u32(m.u32(predicate + 4)?)? != sid("against-low-cover?") {
        return Ok(None);
    }
    for (role, clip) in LONDON_ESCAPE_CLIPS.into_iter().enumerate() {
        let track = m.u32(at + 0x18 + role as u32 * 4)?;
        let tag = if role == 0 { 2 } else { 0x0300_0002 };
        if track == 0 || m.type_of(track)? != 0xfcae_612c || m.u32(track)? != tag
            || m.u32(track + 4)? != clip {
            return Ok(None);
        }
    }
    let table = m.u32(at + 0x2c)?;
    if table == 0 || m.u32(table)? != 5 { return Ok(None); }
    let list = m.u32(table + 4)?;
    if list == 0 { return Ok(None); }
    let mut events = [LondonEscapeEvent { kind: 0, start: None, stop: None, payload: 0, lambda: 0 }; 5];
    for (i, (kind, flags)) in [(0x43, 2), (2, 3), (0x12, 2), (0x24, 0), (0x28, 3)].into_iter().enumerate() {
        let event = list + i as u32 * 40;
        let timing = m.u32(event + 12)?;
        let lambda = m.u32(event + 8)?;
        if m.u32(event + 16)? != (kind as u32) << 24 || timing == 0
            || m.u32(timing + 4)? != flags << 24
            || (kind == 0x24 && (lambda == 0 || m.type_of(lambda)? != sid("script-lambda"))) {
            return Ok(None);
        }
        let samples = m.u32(timing)?;
        let to_frame = |bits| {
            let value = crate::anim::half(bits);
            (value.is_finite() && value >= 0.).then_some(value)
        };
        let start = (flags & 2 != 0).then(|| to_frame((samples >> 16) as u16)).flatten();
        let stop = (flags & 1 != 0).then(|| to_frame(samples as u16)).flatten();
        if (flags & 2 != 0 && start.is_none()) || (flags & 1 != 0 && stop.is_none()) {
            return Ok(None);
        }
        events[i] = LondonEscapeEvent { kind, start, stop, payload: m.u32(event + 20)?, lambda };
    }
    Ok(Some(LondonEscapeData { predicate, events }))
}

pub(super) fn london_enter_bank(clip:u32)->Option<&'static str> {
    [LONDON_ENTER_TRACKS,LONDON_HOLD_TRACKS,LONDON_STRUGGLE_TRACKS,LONDON_ESCAPE_CLIPS].iter()
        .any(|pair|pair.contains(&clip)).then_some("anim-soldier-melee.pak")
}

#[derive(Clone,Copy)]
pub(super) struct DirectEnter {
    roles:[u32;2],
    generations:[u64;2],
    locator:([f32;3],[f32;4]),
}

impl DirectEnter {
    pub(super) fn target(self)->u32 {self.roles[0]}
    pub(super) fn current(self,stage:&Stage)->bool {
        self.roles.map(|owner|stage.binding_generation(owner))==self.generations
            && stage.npc(self.target())==Some(false)
            && stage.entities.get(&self.target()).is_some_and(|ids|!ids.is_empty())
            && stage.player_locator.is_some()
    }
}

pub(super) fn request_london_enter(stage:&mut Stage,roles:[u32;2],action:u32,
    locator:([f32;3],[f32;4]))->bool
{
    if action!=LONDON_ENTER || roles!=[sid("npc-upstairs-thug-3"),sid("player")]
        || !glam::Vec3::from_array(locator.0).is_finite()
        || !glam::Quat::from_array(locator.1).is_normalized()
        || stage.uc3_direct_enter.is_some()
    {return false;}
    let req=DirectEnter {roles,generations:roles.map(|who|stage.binding_generation(who)),locator};
    if !req.current(stage) {return false;}
    stage.uc3_direct_enter=Some(req);
    true
}

#[derive(Clone,Copy,PartialEq,Eq)]
enum Phase { Enter, Hold, Struggle, Escape }

#[derive(Clone,Copy)]
pub(super) struct LondonGrapple {
    pub(super) request: DirectEnter,
    serial:[u64;2],
    phase:Phase,
    event_frame:Option<f32>,
}

impl LondonGrapple {
    fn tracks_match(self,stage:&Stage)->bool {
        self.request.current(stage) && stage.script_pair.is_some_and(|pair|
            pair.target==self.request.target() && pair.serial==self.serial && pair.main)
            && self.request.roles.into_iter().rev().zip(self.serial).all(|(role,token)|
                stage.animations.get(&role).is_some_and(|track|track.serial==token && !track.failed))
    }

    pub(super) fn request_escape(self, stage: &mut Stage, roles: [u32; 2], action: u32) -> bool {
        // The fourth Circle is the installed script's release command, not
        // a fourth directly dispatched struggle. Accept only an exact live
        // pair. A stale request may not take over a later spawner generation.
        if action != LONDON_ESCAPE || roles != [self.request.roles[1], self.request.roles[0]]
            || !matches!(self.phase, Phase::Hold | Phase::Struggle)
            || !self.tracks_match(stage) || stage.uc3_direct_escape.is_some()
        { return false; }
        stage.uc3_direct_escape = Some(self);
        true
    }

    pub(super) fn escape_frame(self, dc: &Dc, stage: &Stage) -> Result<Option<LondonEscapeFrame>> {
        if !self.tracks_match(stage) || !matches!(self.phase, Phase::Hold | Phase::Struggle) {
            return Ok(None);
        }
        let Some(_) = london_escape_data(dc)? else { return Ok(None); };
        // 608D00/28 invert the explicit fifth false argument, and
        // 5F6608/14 copy it to selector+1186: this direct request does
        // not run the generic lambda at 5F6354/64. Mode 9 nevertheless
        // needs one of the two actual 5FD950 contacts (5F3E60/78).
        let [target, player] = self.request.roles;
        let (Some(hero), Some(thug)) = (stage.locator(player), stage.locator(target)) else {
            return Ok(None);
        };
        LondonEscapeFrame::against_held_partner(stage, hero, thug)
    }

    pub(super) fn escape(self, stage: &mut Stage, frame: LondonEscapeFrame) -> Result<()> {
        if !self.tracks_match(stage) { return Ok(()); }
        let [thug, hero] = self.request.roles;
        let opts = Animate { locator: Some(frame.locator), force_once: true, ..Default::default() };
        ensure!(stage.animate(hero, LONDON_ESCAPE_CLIPS[0], &opts)
            && stage.animate(thug, LONDON_ESCAPE_CLIPS[1], &opts),
            "London release lost its validated actor");
        stage.own_player_pair(thug, true);
        stage.uc3_london_grapple = Some(Self {
            request: self.request, serial: stage.script_pair.unwrap().serial,
            phase: Phase::Escape, event_frame: None,
        });
        stage.log(format!("London authored grapple escape a67803e8: paired mode-9 world contact row {} PAT {:08x}",
            frame.row, frame.pat));
        Ok(())
    }

    /// SP +1BE starts clear (62C6E4); the retail non-SP adjustment is
    /// separate. 634380 sees both kind-36 timing bounds unset, so this
    /// specific callback applies at each live reverse-pair update, not
    /// at the impact or only at the final key.
    pub(super) fn refresh_escape_air_punch_delay(self, rt:&mut Runtime, stage:&mut Stage) -> Result<()> {
        let roles=[self.request.roles[1],self.request.roles[0]];
        if self.phase!=Phase::Escape
            || self.request.roles.map(|who|stage.binding_generation(who))!=self.request.generations
            || stage.npc(roles[1]).is_none()
            || stage.current_player_component().is_none()
            || !stage.script_pair.is_some_and(|p|p.target==roles[1] && p.serial==self.serial && p.main)
            || !roles.into_iter().zip(self.serial).zip(LONDON_ESCAPE_CLIPS).all(|((role,token),clip)|
                stage.animations.get(&role).is_some_and(|a| a.serial==token && a.clip==clip
                    && !a.failed && a.source.is_some()
                    && a.duration.is_some_and(|d|d>0.) && !a.looping)) {
            return Ok(());
        }
        let Some(data)=london_escape_data(&rt.dc)? else { return Ok(()); };
        let row=data.events[3];
        if row.kind!=36 || row.start.is_some() || row.stop.is_some() || row.payload!=0 || row.lambda==0
            || rt.dc.mem.u32(rt.dc.mem.u32(row.lambda+4)?)?!=sid("player-delay-air-punch") {
            return Ok(());
        }
        rt.run_lambda(stage,row.lambda,&[LONDON_ESCAPE,roles[0],roles[1],0,0])?;
        Ok(())
    }

    /// Advance only the mounted reverse pair's one-shot Attack event.
    /// 62E3AC/62E4B8 resolves its second role and sends 10000 points
    /// through the original Attack route (35B9C). The EuroThug receiver
    /// 10EF80 -> F303C -> ED42C resolves the unsegmented hit unchanged
    /// (DD800/DD870) and EB674 -> D5084 -> 82BAB8 updates live health.
    pub(super) fn advance_escape_attack(self, dc: &Dc, stage: &mut Stage) -> Result<()> {
        if self.phase != Phase::Escape || self.event_frame.is_some()
            || !self.loaded(stage, [LONDON_ESCAPE_CLIPS[1], LONDON_ESCAPE_CLIPS[0]], false)
        { return Ok(()); }
        let Some(data) = london_escape_data(dc)? else { return Ok(()); };
        let event = data.events[1];
        let (Some(start), Some(stop)) = (event.start,event.stop) else { return Ok(()); };
        if event.kind != 2 || event.payload != 0 || event.lambda != 0 || start != stop {
            return Ok(());
        }
        let [target, source] = self.request.roles;
        let frame = self.request.roles.into_iter().map(|role| {
            let track = &stage.animations[&role];
            native_action_frame(track.elapsed(stage.now).min(track.duration.unwrap()))
        }).fold(f32::INFINITY,f32::min);
        if frame <= start { return Ok(()); }
        let Some(actor) = stage.agents.get_mut(target) else { return Ok(()); };
        stage.uc3_london_grapple = Some(Self { event_frame: Some(start), ..self });
        if !actor.can_be_hit || actor.defunct || actor.hit_points <= 0. { return Ok(()); }
        let points = 10_000.;
        let before = actor.hit_points;
        actor.damage_points(points);
        let after = actor.hit_points;
        stage.attacks.push((target,source,points));
        // The admitted paired clips already own the outcome. Do not start
        // a generic reaction animation or retire either binding at impact.
        if after == 0. && stage.npc_die(target) {
            stage.rear_terminal.insert(target,self.serial[1]);
        }
        stage.log(format!("London reverse Attack at native frame {frame:.1}: target {target:08x} points {before}->{after}"));
        Ok(())
    }

    pub(super) fn ready(self,stage:&Stage)->bool {
        let Some(event_frame)=self.event_frame else {return false};
        if self.phase!=Phase::Enter || !self.tracks_match(stage) { return false; }
        // Both actual participants must be loaded. The original selects
        // the less advanced active AnimAction when both are present.
        self.request.roles.into_iter().zip(LONDON_ENTER_TRACKS).all(|(role,clip)|
            stage.animations.get(&role).is_some_and(|track|
                track.clip==clip && track.source.is_some() && track.duration.is_some_and(|d|
                    native_action_frame(track.elapsed(stage.now).min(d))>=event_frame)))
    }

    fn loaded(self,stage:&Stage,clips:[u32;2],looping:bool)->bool {
        self.tracks_match(stage) && self.request.roles.into_iter().zip(clips).all(|(role,clip)|
            stage.animations.get(&role).is_some_and(|track|
                track.clip==clip && track.source.is_some() && track.duration.is_some() && track.looping==looping))
    }

    pub(super) fn hold_finished(self,stage:&Stage)->bool {
        self.phase==Phase::Struggle && self.loaded(stage,LONDON_STRUGGLE_TRACKS,false)
            && self.request.roles.into_iter().all(|role|
                stage.animations.get(&role).is_some_and(|a|a.duration.is_some_and(|d|a.crossed_end(a.elapsed(stage.now),d))))
    }

    pub(super) fn can_struggle(self,stage:&Stage)->bool {
        self.phase==Phase::Hold && self.loaded(stage,LONDON_HOLD_TRACKS,true)
    }

    pub(super) fn logical(self,stage:&Stage,role:u32)->Option<u32> {
        let index=self.request.roles.iter().position(|who|*who==role)?;
        match self.phase {
            Phase::Hold if self.loaded(stage,LONDON_HOLD_TRACKS,true)=>Some(LONDON_HOLD_LOGICAL[index]),
            Phase::Struggle if self.loaded(stage,LONDON_STRUGGLE_TRACKS,false)
                && self.request.roles.into_iter().all(|who|stage.animation_phase(who).is_some())=>
                Some(LONDON_STRUGGLE_LOGICAL[index]),
            _=>None
        }
    }

    pub(super) fn enter_hold(self,stage:&mut Stage)->Result<()> {
        if self.phase==Phase::Hold || !self.tracks_match(stage) { return Ok(()); }
        let initial=self.phase==Phase::Enter;
        // 6171A0 queues the logical base idle with zero blend initially;
        // anim-player +87DA0 and anim-npc +D350 return from struggle at
        // clip end with their authored 0.1-second fade.
        self.publish(stage,Phase::Hold,LONDON_HOLD_TRACKS,if initial {0.} else {0.1},true)?;
        stage.log(if initial {"London original frame-10 grapple event: stock held idle on both actors".into()}
            else {"London stock struggle auto returns both poses to idle".into()});
        Ok(())
    }

    pub(super) fn struggle(self,stage:&mut Stage)->Result<()> {
        if !self.can_struggle(stage) { return Ok(()); }
        // 617E78 submits the native struggle request only on the
        // active pad command. Both idle rows select the 0.2-second edge.
        self.publish(stage,Phase::Struggle,LONDON_STRUGGLE_TRACKS,0.2,false)?;
        stage.log("London stock Circle struggle: admitted both 8e1e9c47 roles".into());
        Ok(())
    }

    fn publish(self,stage:&mut Stage,phase:Phase,clips:[u32;2],blend:f32,looping:bool)->Result<()> {
        let [thug,hero]=self.request.roles;
        let opts=Animate {locator:Some(self.request.locator),blend_in:Some(blend),
            blend_out:Some(0.),force_loop:looping,force_once:!looping,..Default::default()};
        ensure!(stage.animate(thug,clips[0],&opts) && stage.animate(hero,clips[1],&opts),
            "London grapple transition lost its validated actor");
        stage.own_player_pair(thug,true);
        stage.uc3_london_grapple=Some(Self {request:self.request,serial:stage.script_pair.unwrap().serial,phase,event_frame:None});
        Ok(())
    }
}

pub(super) fn london_escape_tracks() -> [u32; 2] { LONDON_ESCAPE_CLIPS }

#[derive(Clone, Copy, Debug)]
pub(super) struct LondonEscapeFrame {
    locator: ([f32; 3], [f32; 4]),
    row: u8,
    pat: u32,
}

impl LondonEscapeFrame {
    fn against_held_partner(
        stage: &Stage,
        hero: ([f32; 3], [f32; 4]),
        thug: ([f32; 3], [f32; 4]),
    ) -> Result<Option<Self>> {
        use glam::{Quat, Vec3};
        let player = Vec3::from_array(hero.0);
        let other = Vec3::from_array(thug.0);
        let hero_rot = Quat::from_array(hero.1);
        let thug_rot = Quat::from_array(thug.1);
        if !player.is_finite() || !other.is_finite()
            || !hero_rot.is_normalized() || !thug_rot.is_normalized()
            || (other.y - player.y).abs() > 0.5
        { return Ok(None); }
        let up = thug_rot * Vec3::Y;
        let forward = thug_rot * Vec3::Z;
        let span = -forward;
        let gap = other - player;
        // Only this direct rear-grapple's aligned partner is supported:
        // no generic melee candidate scan, no oblique cover fallback, no
        // use of the locator from the initial authored grab.
        if up.dot(Vec3::Y) < 0.9999 || forward.dot(hero_rot * Vec3::Z) < 0.9999
            || gap.normalize_or_zero().dot(span) < 0.98
        { return Ok(None); }

        // 5FF37C supplies the counterpart transform; 5FCD50 sends the
        // unextended forward vector to 5FB790. Slots 6/7 share the
        // radius and segment, separated by .65 along the live up vector.
        const RADIUS: f32 = 0.2;
        let high_start = other + up * 1.4;
        let low_start = high_start - up * 0.65;
        let high = stage.ground.sphere_cast(high_start, span, RADIUS)?;
        let low = stage.ground.sphere_cast(low_start, span, RADIUS)?;
        let (row, start, hit) = match (high, low) {
            (None, None) => return Ok(None),
            (Some(hit), None) => (6, high_start, hit),
            (None, Some(hit)) => (7, low_start, hit),
            (Some(upper), Some(lower)) if upper.t > lower.t
                && span.length() * (upper.t - lower.t) > 0.25 => (7, low_start, lower),
            (Some(upper), Some(_)) => (6, high_start, upper),
        };
        let normal = Vec3::from_array(hit.normal);
        // Limit to the actual solid upright cover in this retail scene.
        // PAT=0 may be decorative render geometry in Ground. The
        // original material bit at 5FDC3C and slope gate still apply.
        if hit.pat == 0 || hit.pat & (1 << 12) != 0
            || !normal.is_finite() || normal.dot(up) >= 0.7
            || -normal.dot(span) < 0.999
        { return Ok(None); }

        // 8C9D80 yields the cast center; the 8C73CC vector at 5FDC88
        // moves it to the surface point. Mode 9 keeps a real floor under
        // the shared AP and faces back along the measured approach.
        let contact = start + span * hit.t - normal * RADIUS;
        let Some(floor) = stage.ground.height(contact.x, contact.z, other.y + 0.5) else {
            return Ok(None);
        };
        if (floor - other.y).abs() > 0.5 { return Ok(None); }
        let origin = Vec3::new(contact.x, floor, contact.z);
        let face = Vec3::new(other.x - contact.x, 0., other.z - contact.z).normalize_or_zero();
        if face.length_squared() == 0. { return Ok(None); }
        let yaw = face.x.atan2(face.z);
        Ok(Some(Self {
            locator: (origin.to_array(), Quat::from_rotation_y(yaw).to_array()),
            row,
            pat: hit.pat,
        }))
    }
}

fn native_action_frame(seconds:f32)->f32 {
    // 5EE16C converts to tenths of a unit by truncating positive values.
    (seconds*30.*10.).trunc()*0.1
}

pub(super) fn london_hold_tracks()->[u32;2] { LONDON_HOLD_TRACKS }
pub(super) fn london_struggle_tracks()->[u32;2] { LONDON_STRUGGLE_TRACKS }

pub(super) fn bind_london_enter(stage:&mut Stage, req:DirectEnter, clips:[u32;2],event_frame:Option<f32>)->Result<()> {
    if !req.current(stage) || clips!=LONDON_ENTER_TRACKS {return Ok(());}
    let opts=Animate {locator:Some(req.locator),..Default::default()};
    let [thug,hero]=req.roles;
    ensure!(stage.animate(thug,clips[0],&opts) && stage.animate(hero,clips[1],&opts),
        "London forced grapple pair lost its validated receiver");
    stage.playing_action=None;
    stage.close_sync=None;
    stage.own_player_pair(thug,true);
    stage.uc3_london_grapple=Some(LondonGrapple {request:req,serial:stage.script_pair.unwrap().serial,phase:Phase::Enter,event_frame});
    stage.log("London authored grapple enter 992f9353: bound both actual actors".into());
    Ok(())
}

// A grounded attack must not replace the foreground controller while
// the original script is awaiting its completion. The script can still
// read the raw pad during the sequence.
pub(super) fn blocks_press(stage: &Stage) -> bool {
    stage
        .animations
        .get(&sid("player"))
        .is_some_and(|track| !track.additive_reaction() && track.controller_busy(stage.now))
}

pub(super) fn press(
    rt: &mut Runtime,
    stage: &mut Stage,
    index: &movie_load::ClipIndex,
    target: u32,
    position: [f32; 3],
    yaw: f32,
) -> Result<bool> {
    let list = rt.setting_at(crate::ss::UC3_PLAYER_ATTACK_LIST, stage.now).unwrap_or(0);
    if list == 0 {
        return Ok(false);
    }
    if stage.playing_action.is_some() {
        return Ok(true);
    }
    let player = sid("player");
    if !stage.entities.contains_key(&target) || stage.npc(target) != Some(false) {
        return Ok(false);
    }
    for id in candidates(&rt.dc, list)? {
        if !ordinary_action_allowed(&rt.dc, id, stage.uc3_air_punch_delay_active())? {
            continue;
        }
        let Some(action) = paired(&rt.dc, id)? else {
            continue;
        };
        if !index
            .values()
            .any(|bank| action.clips.iter().all(|id| bank.contains(id)))
        {
            continue;
        }
        // Preserve the list order and evaluate the original range/facing
        // function against both live locators before changing either actor.
        let accepted = rt.run_lambda(
            stage,
            action.predicate,
            &[id, player, target, 0, 0, 0, 0, 0, 0],
        )?;
        stage.log(format!(
            "melee list {list:08x} action {id:08x} predicate {accepted}"
        ));
        if accepted == 0 {
            continue;
        }
        let opts = Animate {
            locator: Some((position, glam::Quat::from_rotation_y(yaw).to_array())),
            ..Default::default()
        };
        ensure!(
            stage.animate(player, action.clips[0], &opts)
                && stage.animate(target, action.clips[1], &opts),
            "UC3 paired action failed to bind"
        );
        let owner = ScriptPair {
            target,
            serial: [stage.animation_token(player), stage.animation_token(target)],
            main: true,
        };
        stage.close_sync = None;
        stage.script_pair = Some(owner);
        stage.playing_action = Some(Playing { action, owner });
        return Ok(true);
    }
    Ok(false)
}

/// As long as this exact typed pair owns both live samples, the native
/// bit is meaningful for either participant. A different controller's
/// data must not inherit it, even on the same named NPC.
pub(super) fn interrupt_lock(stage: &Stage, who: u32) -> Option<bool> {
    let player = sid("player");
    if let Some(p) = stage.playing_action.filter(|p| who == player || who == p.owner.target)
        && stage.script_pair.is_some_and(|x| x.target == p.owner.target && x.serial == p.owner.serial)
        && stage.npc(p.owner.target) == Some(false)
        && [player, p.owner.target].into_iter().zip(p.owner.serial).zip(p.action.clips)
            .all(|((id, serial), clip)| stage.animations.get(&id).is_some_and(|a|
                a.serial == serial && a.clip == clip && !a.failed && a.duration.is_some()
                    && stage.animation_phase(id).is_some())) {
        return Some(p.action.interrupt_lock);
    }
    if stage.character_in_melee(who) || (who == player && stage.player_grappled) {
        return None;
    }
    Some(false)
}

pub(super) fn advance(rt: &mut Runtime, stage: &mut Stage) -> Result<()> {
    let Some(playing) = stage.playing_action.take() else {
        return Ok(());
    };
    let Playing { action, owner } = playing;
    let player = sid("player");
    if stage.npc(owner.target) != Some(false) {
        return Ok(());
    }
    let mut pending = false;
    for (i, actor) in [player, owner.target].into_iter().enumerate() {
        let Some(track) = stage.animations.get(&actor) else {
            return Ok(());
        };
        if track.serial != owner.serial[i] || track.failed || track.clip != action.clips[i] {
            return Ok(());
        }
        pending |= track.duration.is_none();
    }
    if pending {
        stage.playing_action = Some(playing);
        return Ok(());
    }
    let primary = &stage.animations[&player];
    if primary.elapsed(stage.now) < primary.duration.context("primary action duration")? {
        stage.playing_action = Some(playing);
        return Ok(());
    }
    // Deliver the original lambda once, while its source pair still owns
    // both tracks. A cancelled or replaced participant cannot complete it.
    rt.run_lambda(
        stage,
        action.callback,
        &[action.id, player, owner.target, 0, 0],
    )?;
    stage.log(format!(
        "melee action {:08x} callback {:08x}",
        action.id, action.callback
    ));
    Ok(())
}

#[cfg(all(test, feature = "runtime"))]
#[test]
#[ignore = "drives the mounted BCAS25009 paired callback and its original selector rows"]
fn installed_uc3_paired_air_punch_delay_filters_only_native_bit_zero() -> Result<()> {
    let base=std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
    let modules=super::tests::installed_archive_at(&base,"uc3-air-punch-original-notify","bin.psarc")?;
    let mut stage=Stage::default();
    let mut game=crate::game::Game::boot(&modules,&mut stage)?;
    let at=game.rt.dc.symbols[&0xa084_d0d1];
    assert_eq!(game.rt.dc.mem.type_of(at)?,0x0f18_2ec3);
    assert_eq!(game.rt.dc.mem.f32(at)?.to_bits(),0x3f2a_7efa);
    let london=london_escape_data(&game.rt.dc)?.context("London callback")?.events[3].lambda;
    let flagged=0xae96_74bc;
    let normal=0xe1dc_9758;
    assert!(candidates(&game.rt.dc,0x71f2_7207)?.contains(&flagged));
    assert!(ordinary_action_allowed(&game.rt.dc,flagged,false)?);
    assert!(!ordinary_action_allowed(&game.rt.dc,flagged,true)?);
    assert!(ordinary_action_allowed(&game.rt.dc,normal,true)?);
    assert!(ordinary_action_allowed(&game.rt.dc,0x4c3e_d9be,true)?);
    let hero=sid("player");
    let target=sid("npc-first-pass-stealth-4");
    let original_spawner=sid("fixture-primary-player");
    let register = |stage:&mut Stage,id:u32| {
        stage.primary_spawner=Some(original_spawner);
        stage.entities.insert(original_spawner,vec![id]);
        stage.player_locator=Some(([0.;3],[0.,0.,0.,1.]));
        stage.publish_level_spawn_player(&super::Player::continued(Some(id),[0.;3],0.,None));
    };
    stage.now=10.;
    // A name alone cannot change a missing controller's clock.
    game.rt.run_lambda(&mut stage,london,&[0,hero,target,0,0])?;
    assert!(!stage.uc3_air_punch_delay_active());
    register(&mut stage, 79);
    assert!(stage.current_player_component().is_some());
    game.rt.run_lambda(&mut stage,london,&[0,target,hero,0,0])?;
    assert!(!stage.uc3_air_punch_delay_active());
    game.rt.run_lambda(&mut stage,london,&[0,hero,target,0,0])?;
    assert!(stage.uc3_air_punch_delay_active());
    stage.now=10.+198./300.;
    assert!(stage.uc3_air_punch_delay_active());
    stage.now=10.+199./300.;
    assert!(!stage.uc3_air_punch_delay_active());
    let old=stage.current_player_component().unwrap();
    let m=&game.rt.dc.mem;
    let raw=game.rt.dc.symbols[&0x62d9_505c];
    let events=m.u32(raw+0x2c)?;
    assert_eq!(m.u32(events)?,2);
    let kind36=m.u32(events+4)?+0x28;
    assert_eq!(m.u32(kind36+0x10)?,36<<24);
    let continuation=m.u32(kind36+8)?;
    assert_eq!(m.u32(m.u32(continuation+4)?)?,sid("player-delay-air-punch"));
    game.rt.run_lambda(&mut stage,continuation,&[0,original_spawner,target,0,0])?;
    assert!(stage.uc3_air_punch_delay_active());
    stage.reset_primary_actor();
    register(&mut stage,80);
    assert_ne!(stage.current_player_component().unwrap().entity,old.entity);
    assert!(!stage.uc3_air_punch_delay_active());
    Ok(())
}

#[cfg(all(test, feature = "runtime"))]
#[test]
#[ignore = "requires UC3 bin.psarc and actor33.psarc"]
fn uc3_disc_attack_predicate_and_interrupted_callback() -> Result<()> {
    let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
    let source = super::tests::installed_archive_at(&base, "uc3-action", "bin.psarc")?;
    let actors = super::tests::installed_archive_at(&base, "uc3-pair", "actor33.psarc")?;
    let mut dc = Dc::default();
    dc.uc3 = true;
    for module in ["script-user-funcs", "melee-script-funcs", "melee"] {
        dc.load(
            sid(module),
            &crate::game::ModuleSource::read(&source, module)?,
        )?;
    }
    assert_eq!(
        candidates(&dc, 0x3e0077e8)?,
        [0x42650c13, 0x0a1c94ce, 0x2c8f1f6d]
    );
    let mut rt = Runtime::new(dc);
    let mut stage = Stage::default();
    let id = sid("npc-upstairs-thug-1");
    let player = sid("player");
    stage.npc_spawners.insert(id);
    stage.visible.insert(id);
    stage.entities.insert(id, vec![]);
    stage.player_locator = Some(([0.; 3], glam::Quat::IDENTITY.to_array()));
    rt.call_for_test(&mut stage, "melee-force-player-attack-list", &[0xcac67fb8])?;
    let index = movie_load::clip_index(&actors, ["anim-london-pub-upstairs.pak".to_owned()].into());
    for (distance, angle, expected) in [
        (3., std::f32::consts::PI, false),
        (1., 0., false),
        (1., std::f32::consts::PI, true),
    ] {
        stage.poses.insert(
            id,
            glam::Mat4::from_rotation_translation(
                glam::Quat::from_rotation_y(angle),
                glam::Vec3::Z * distance,
            ),
        );
        assert_eq!(
            press(&mut rt, &mut stage, &index, id, [0.; 3], 0.)?,
            expected,
            "distance {distance}, angle {angle}"
        );
    }
    assert_eq!(
        stage.animations[&player].clip,
        sid("pub-upstairs-tutorial-t1-finisher-enter-hero")
    );
    assert_eq!(
        stage.animations[&id].clip,
        sid("pub-upstairs-tutorial-t1-finisher-enter-thug-1")
    );
    assert!(blocks_press(&stage));
    assert_eq!(
        rt.call_for_test(&mut stage, "get-object-anim", &[player, 0xffff])?,
        sid("pub-upstairs-tutorial-t1-finisher-enter-hero")
    );
    let predicate = "character-in-uninterruptible-melee-move?";
    assert_eq!(rt.call_for_test(&mut stage, predicate, &[player])?, 0,
        "pending animation is not a published melee owner");
    for actor in [player, id] { stage.animations.get_mut(&actor).unwrap().duration = Some(0.2); }
    assert_eq!(rt.call_for_test(&mut stage, predicate, &[player])?, 1);
    assert_eq!(rt.call_for_test(&mut stage, predicate, &[id])?, 1);
    assert_eq!(rt.call_for_test(&mut stage, predicate, &[sid("npc-upstairs-thug-4")])?, 0);
    stage.animations.get_mut(&id).unwrap().failed = true;
    advance(&mut rt, &mut stage)?;
    assert_eq!(rt.call_for_test(&mut stage, predicate, &[player])?, 0,
        "the previous definition cannot outlive its two serials");
    assert!(stage.playing_action.is_none());
    assert!(!stage.character_in_melee(player));
    Ok(())
}

#[cfg(all(test, feature = "runtime"))]
#[test]
#[ignore = "uses the two original London grapple-enter animation tracks and BCAS25009 melee records"]
fn uc3_london_direct_grapple_uses_exact_pair_birth() -> Result<()> {
    use super::tests::installed_archive_at;
    use crysirror_core::vfs::VfsProvider;
    let base=std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
    let dc_archive=installed_archive_at(&base,"uc3-bear-melee","bin.psarc")?;
    let actors=installed_archive_at(&base,"uc3-bear-actors","actor33.psarc")?;
    let levels=installed_archive_at(&base,"uc3-bear-levels","pak23.psarc")?;
    let mut dc=Dc::default();dc.uc3=true;
    for module in ["script-user-funcs","melee-script-funcs","melee"] {
        dc.load(sid(module),&crate::game::ModuleSource::read(&dc_archive,module)?)?;
    }
    let clips=london_enter_clips(&dc)?.context("original explicit melee pair")?;
    let escape = london_escape_data(&dc)?.context("original London reverse action")?;
    assert_eq!(dc.mem.u32(dc.mem.u32(escape.predicate + 4)?)?, sid("against-low-cover?"));
    let escape = escape.events;
    assert_eq!(escape.map(|e| (e.kind, e.start, e.stop)), [
        (0x43, Some(40.), None), (2, Some(24.), Some(24.)), (0x12, Some(12.), None),
        (0x24, None, None), (0x28, Some(12.), Some(12.)),
    ]);
    assert_eq!(escape[4].payload, 0x3b36_3dad);
    assert_eq!(dc.mem.u32(dc.mem.u32(escape[3].lambda + 4)?)?, sid("player-delay-air-punch"));
    let art=crate::mesh::Loaded::read(levels.open("ldn-pub-office-ingame12.pak")?.as_ref(),super::PACKAGE_LIMIT)?;
    let mut spawns=Vec::new();
    for it in art.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP") {
        spawns.extend(crate::scene::spawner_records(&art,it.payload_offset as usize)?);
    }
    let npc=spawns.iter().find(|record|record.name=="npc-upstairs-thug-3").context("real stock opponent spawner")?;
    assert_eq!(npc.process_type,sid("EuroThug"));
    let locator=spawns.iter().find(|record|sid(&record.name)==0xa8da_0960).context("stock pair alignment locator")?;
    let frame=(locator.position,locator.rotation);
    let bank=crate::mesh::Loaded::read(actors.open("anim-soldier-melee.pak")?.as_ref(),super::PACKAGE_LIMIT)?;
    for (clip,art) in [(clips[0],"npc-normal-base.pak"),(clips[1],"proto.pak")] {
        let actual=crate::mesh::Loaded::read(actors.open(art)?.as_ref(),super::PACKAGE_LIMIT)?;
        let (name,offset)=crate::anim::items(&bank).find(|(n,_)|sid(n)==clip).context("original pair clip")?;
        let expected=crate::anim::hierarchy(&bank,offset)?;
        let rig=actual.directory.items.iter().filter(|i|i.kind=="JOINT_HIERARCHY")
            .filter_map(|i|crate::skeleton::read(&actual,i.payload_offset as usize).ok())
            .find(|rig|rig.hash==expected).context("original actor skeleton")?;
        assert!(crate::anim::controller_clip_binds(&bank,offset,&rig)?, "{name} exact bank and hierarchy");
        let decoded=crate::anim::decode(&bank,offset,name,rig.animated)?;
        assert!(decoded.unsupported.is_empty() && !decoded.additive,"{name}: {:?}",decoded.unsupported);
        if clip==clips[1] {
            assert_eq!(decoded.scalars.len(),23);
            let channel=decoded.scalars[12].as_ref().context("original group-2 scalar output slot 48")?;
            assert_eq!(channel.iter().map(|p|p.to_bits()).collect::<Vec<_>>()[..2],
                [0.05879085883498192_f32.to_bits(),0.07450942695140839_f32.to_bits()]);
        }
        assert_eq!(crate::anim::looping(&bank,offset)?,false);
    }

    let mut rt=Runtime::new(dc);
    let mut stage=Stage::default();
    let roles=[sid(&npc.name),sid("player")];
    stage.player_locator=Some(frame);
    stage.npc_spawners.insert(roles[0]);stage.visible.insert(roles[0]);stage.entities.insert(roles[0],vec![41]);
    let pointer=rt.dc.mem.alloc(32)?;
    for (i,value) in frame.0.into_iter().chain([1.]).chain(frame.1).enumerate() {
        rt.dc.mem.write_u32(pointer+i as u32*4,value.to_bits())?;
    }
    assert_eq!(rt.call_for_test(&mut stage,"start-melee-action",&[roles[0],roles[1],LONDON_ENTER,pointer,0])?,0);
    let req=stage.uc3_direct_enter.take().context("pending owned enter, not a simulated elbow count")?;
    assert!(stage.animations.is_empty());
    assert!(!request_london_enter(&mut stage,[roles[1],roles[0]],LONDON_ENTER,frame));
    stage.visible.remove(&roles[0]);bind_london_enter(&mut stage,req,clips,None)?;
    assert!(stage.animations.is_empty(),"retired actor cannot start either half");
    stage.visible.insert(roles[0]);bind_london_enter(&mut stage,req,clips,None)?;
    assert_eq!(roles.map(|actor|stage.animations[&actor].clip),clips);
    assert_eq!(rt.call_for_test(&mut stage,"get-object-anim",&[roles[1]])?,clips[1]);
    assert_ne!(clips[1],0x6357_0647,"entry is not the script's logical elbow");
    assert_eq!(roles.map(|actor|stage.animations[&actor].options.locator),[Some(frame);2]);
    assert_eq!(stage.script_pair.unwrap().target,roles[0]);
    Ok(())
}

#[cfg(all(test, feature = "runtime"))]
#[test]
#[ignore = "plays only the published BCAS25009 headless London input trace, from New Game to direct pair entry"]
fn uc3_london_authored_script_starts_direct_pair_from_retail_input() -> Result<()> {
    use crysirror_core::{
        service::{HostServices, InputFrame, buttons::*},
        vm::{VmAdapter, VmYield, WorldVideoNotice},
    };
    use std::sync::{Arc, Mutex};
    use serde_json::json;
    use super::{Config,NaughtyDogVm};
    const CLIENT: crysirror_core::state::ClientId = crysirror_core::state::ClientId(1);
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC3_MAIN").context("ND_UC3_MAIN")?);
    let root=disc.ancestors().nth(4).context("installed PS3 game directory")?;
    let scratch=std::env::temp_dir().join(format!("crysirror-uc3-grapple-live-{}",std::process::id()));
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {fn drop(&mut self) {let _=std::fs::remove_dir_all(&self.0);}}
    std::fs::create_dir(&scratch)?;
    let temp=Scratch(scratch);
    // The real runtime owns the adapter and delivers the real movie notices.
    // The wrapper records state after successful VM steps without changing it.
    #[derive(Default)]
    struct Probe {
        queued_at: Option<f64>,
        cutter_authored_hostile_at: Option<f64>,
        sullivan_ally_seen: bool,
        live_tutorial_selector: Option<f64>,
        retired_tutorial_selector: Option<f64>,
        tracks: Option<([f32;2],[Vec<u32>;2])>,
        hold: Option<([Vec<u32>;2],f64)>,
        elbow: Option<([Vec<u32>;2],f64)>,
        escape_queued_at: Option<f64>,
        escape: Option<([Vec<u32>;2], f64)>,
        escape_status: ([bool; 2], Option<bool>, Option<(f32, bool, bool)>, f64),
        original_air_punch_delay: Option<(u64,u64)>,
        latest: Vec<u8>,
    }
    struct Observed(NaughtyDogVm,Arc<Mutex<Probe>>);
    impl VmAdapter for Observed {
        fn engine_id(&self)->&'static str { self.0.engine_id() }
        fn snapshot_schema(&self)->u32 { self.0.snapshot_schema() }
        fn snapshot(&self)->crysirror_core::Result<Vec<u8>> { self.0.snapshot() }
        fn restore(&mut self,b:&[u8])->crysirror_core::Result<()> { self.0.restore(b) }
        fn observes_world_video(&self,n:&str)->bool { self.0.observes_world_video(n) }
        fn streams_world_mpeg(&self,n:&str)->bool { self.0.streams_world_mpeg(n) }
        fn world_video_notice(&mut self,n:&str,x:WorldVideoNotice)->crysirror_core::Result<()> {
            self.0.world_video_notice(n,x)
        }
        fn video_frame_published(&mut self,h:&mut dyn HostServices,n:&str,i:u64)->crysirror_core::Result<()> {
            self.0.video_frame_published(h,n,i)
        }
        fn step(&mut self,h:&mut dyn HostServices,i:InputFrame,b:u32)->crysirror_core::Result<VmYield> {
            let next=self.0.step(h,i,b)?;
            if let Some(s)=self.0.state.as_ref() {
                let mut p=self.1.lock().unwrap();
                if s.stage.uc3_direct_enter.is_some() { p.queued_at.get_or_insert(s.stage.now); }
                use crate::npc::RetailUc3Faction as F;
                if s.stage.agents.get(sid("npc-cutter-1"))
                    .is_some_and(|a| a.uc3_faction == Some(F::SOLDIER) && a.can_oppose_player()) {
                    p.cutter_authored_hostile_at.get_or_insert(s.stage.now);
                }
                p.sullivan_ally_seen |= s.stage.agents.get(sid("npc-sullivan-21"))
                    .is_some_and(|a| a.uc3_faction == Some(F::SULLIVAN) && !a.can_oppose_player());
                if let Some(g) = s.game.as_ref() {
                    let list = g.rt.setting_at(crate::ss::UC3_PLAYER_ATTACK_LIST, s.stage.now);
                    if list == Some(0xcac6_7fb8) {
                        p.live_tutorial_selector.get_or_insert(s.stage.now);
                    } else if p.live_tutorial_selector.is_some() && s.stage.now > 58.0 && list.is_none() {
                        p.retired_tutorial_selector.get_or_insert(s.stage.now);
                    }
                }
                let target=sid("npc-upstairs-thug-3");
                p.tracks=s.stage.script_pair.filter(|pair|pair.target==target&&pair.main).and_then(|pair|{
                    let actors=[target,sid("player")];
                    let mut durations=[0.;2];
                    for (i,actor) in actors.into_iter().enumerate() {
                        let track = s.stage.animations.get(&actor)?;
                        if track.clip!=LONDON_ENTER_TRACKS[i] || track.failed || track.serial!=pair.serial[1-i] {
                            return None;
                        }
                        durations[i]=track.duration.filter(|d|*d>0.)?;
                    }
                    let entities=actors.map(|actor|NaughtyDogVm::animation_entities(s,actor));
                    if entities.iter().any(Vec::is_empty) { return None; }
                    Some((durations,entities))
                });
                let actors=[target,sid("player")];
                p.hold=(actors.map(|actor|s.stage.foreground_animation(actor))==LONDON_HOLD_LOGICAL.map(Some))
                    .then(||(actors.map(|actor|NaughtyDogVm::animation_entities(s,actor)),s.stage.now));
                p.elbow=(actors.map(|actor|s.stage.foreground_animation(actor))==LONDON_STRUGGLE_LOGICAL.map(Some))
                    .then(||(actors.map(|actor|NaughtyDogVm::animation_entities(s,actor)),s.stage.now));
                if s.stage.uc3_direct_escape.is_some() {
                    p.escape_queued_at.get_or_insert(s.stage.now);
                }
                p.escape = s.stage.uc3_london_grapple.filter(|owner| owner.phase == Phase::Escape
                    && owner.loaded(&s.stage, [LONDON_ESCAPE_CLIPS[1], LONDON_ESCAPE_CLIPS[0]], false))
                    .map(|_| (actors.into_iter().rev().map(|actor| NaughtyDogVm::animation_entities(s, actor))
                        .collect::<Vec<_>>().try_into().expect("two actors"), s.stage.now));
                let roles = [sid("player"),target];
                p.escape_status = (std::array::from_fn(|i|s.stage.animations.get(&roles[i]).is_some_and(|a|a.clip==LONDON_ESCAPE_CLIPS[i])), s.stage.npc(target),
                    s.stage.agents.get(target).map(|a|(a.hit_points,a.can_be_hit,a.can_die)),s.stage.now);
                p.original_air_punch_delay=s.stage.uc3_air_punch_delay_active()
                    .then(||s.stage.uc3_air_punch_delay.map(|(_,last,duration)|(last,duration))).flatten();
                if (h.now_ms()/16)%100==0 { p.latest=self.0.diagnostics(); }
            }
            Ok(next)
        }
    }
    struct CaptureFactory(Arc<Mutex<Probe>>);
    impl crysirror_runtime::runtime::VmFactory for CaptureFactory {
        fn create(&self, id: crysirror_core::state::ClientId,
            spec: &crysirror_runtime::model::ClientSpec)->Result<Box<dyn VmAdapter>> {
            let config: Config=serde_json::from_value(spec.config.clone())?;
            Ok(Box::new(Observed(NaughtyDogVm::new(id,config)?,self.0.clone())))
        }
    }
    let manifest=serde_json::from_value(json!({
        "schema":2,"name":"BCAS25009 live London grapple enter","content_revision":"1",
        "canvas":[1280,720],"assets":"PS3_GAME",
        "clients":[{"name":"London","adapter":"naughty-dog","game":"uc3","program":[],"config":{"title":"uc3"}}]
    }))?;
    let probe=Arc::new(Mutex::new(Probe::default()));
    let mut registry=crysirror_runtime::AdapterRegistry::default();
    registry.register("naughty-dog",Arc::new(CaptureFactory(probe.clone())))?;
    let mut runtime=crysirror_runtime::runtime::Runtime::with_asset_root(manifest,root,&temp.0,registry)?;
    runtime.set_audio_nonblocking(false);
    runtime.assets.set_nonblocking(false);
    let mut done=false;
    let mut pre_witness=None;
    let mut entry=None;
    let mut holding_frames=0;
    let mut elbow_frame=None;
    let mut first_hold=None;
    let mut returned_last=None;
    let mut elbow_count=0;
    let mut escape_frame = None;
    let mut attack_frame = None;
    let mut air_delay_last=None;
    let mut air_delay_expired=false;
    // Reuse the existing documented New Game/Normal keyboard trace,
    // preserving a clean save directory. No stage insert, pose write,
    // animation request, task override or test-injected event here.
    for frame in 0..4900 {
        let mut pressed=match frame {
            135|1300|1560|2390|2430|2475=>ENTER,
            1590|1620|1650=>SPACE,
            2405=>ESCAPE,
            2445|2460=>DOWN,
            _=>0,
        };
        let mut held=0;
        for (start,end) in [(3650,3747),(3880,4049),(4190,4599)] {
            if frame>=start && frame<end {
                if (frame-start)%24==0 {pressed|=KEY_Z;}
                if (frame-start)%24<4 {held|=KEY_Z;}
            }
        }
        for (start,key) in [(3780,KEY_W),(4100,KEY_D)] {
            if frame==start {pressed|=key;}
            if (start..start+75).contains(&frame) {held|=key;}
        }
        // Three native elbow cycles, then the authored script consumes
        // a separate Circle rise to dispatch the reverse action.
        if let Some(first)=returned_last.or(first_hold) {
            let at=first+12;
            if frame==at {pressed|=KEY_C;}
            if (at..at+10).contains(&frame) {held|=KEY_C;}
        }
        let input=InputFrame {buttons_pressed:pressed,buttons_down:held,..Default::default()};
        runtime.tick(16,input)?;
        let p=probe.lock().unwrap();
        if let Some(at)=p.queued_at { pre_witness.get_or_insert((frame,at)); }
        let published=runtime.host.engine.world.entities(CLIENT);
        let on_world=|clips:[u32;2],entities:&[Vec<u32>;2]|clips.into_iter().zip(entities).all(|(clip,owners)|
            !owners.is_empty() && owners.iter().all(|e|published.iter()
                .filter(|(id,_,_)|id==e).filter_map(|(_,_,body)|body.animation.as_ref())
                .any(|anim|anim.layers.iter().any(|layer|sid(&layer.clip)==clip && layer.weight>0.))));
        if entry.is_none() {
            if let Some((durations,entities))=&p.tracks && on_world(LONDON_ENTER_TRACKS,entities) {
                let (queued_frame,queued_at)=pre_witness.context("no real script enqueue before paired publication")?;
                assert!(queued_frame<frame);
                eprintln!("BCAS25009 authored grapple from New Game: script frame {queued_frame} time {queued_at:.3}; both retained pose owners frame {frame} duration={durations:?} entities={entities:?}");
                entry=Some(frame);
            }
        } else if let Some((actors,at))=&p.hold && on_world(LONDON_HOLD_TRACKS,actors) {
            holding_frames+=1;
            if first_hold.is_none() {
                first_hold=Some(frame);
                assert_eq!(frame-entry.unwrap(),21,"original event is at frame 10 on the 30 Hz action clock, not the 0.90 s tail");
                eprintln!("BCAS25009 real frame-10 event publishes paired idle at {at:.3}s frame {frame}");
            }
            if let Some(elbow)=elbow_frame {
                assert!(frame-elbow>=40 && frame-elbow<=55,"the held button must not preempt the actual 0.8-second one-shot");
                eprintln!("BCAS25009 actual elbow ends and both return to idle at {at:.3}s frame {frame}");
                elbow_frame=None;
                returned_last=Some(frame);
            }
        } else if let Some((actors,at))=&p.elbow && on_world(LONDON_STRUGGLE_TRACKS,actors) && elbow_frame.is_none() {
            let prior=returned_last.or(first_hold).context("elbow without original held state")?;
            assert!((prior+12..=prior+14).contains(&frame));
            elbow_frame=Some(frame);
            elbow_count+=1;
            eprintln!("BCAS25009 physical C rising publishes both stock elbow poses at {at:.3}s frame {frame}");
        }
        if let Some(start)=escape_frame {
            let elapsed=frame-start;
            if matches!(elapsed, 25|49|52|100|180|200) {
                eprintln!("London original release at tick +{elapsed}: {:?}",p.escape_status);
            }
            if let Some((at,duration))=p.original_air_punch_delay {
                assert_eq!(duration,199);
                if let Some(last)=air_delay_last { assert!(at>=last); }
                air_delay_last=Some(at);
            } else if let Some(last)=air_delay_last {
                assert!((p.escape_status.3*300.).round() as u64-last>=199);
                air_delay_expired=true;
            }
            if matches!(elapsed,25|52) {
                let (at,_)=p.original_air_punch_delay.context("mounted continuous kind-36 callback not applied")?;
                assert!((p.escape_status.3*300.).round() as u64-at<=5);
            }
            if elapsed<=49 {
                assert_eq!(p.escape_status.1,Some(false),"release motion alone cannot defeat the live actor");
            } else if attack_frame.is_none() && p.escape_status.1==Some(true) {
                assert!((50..=52).contains(&elapsed),"expected original frame 24, got host tick +{elapsed}");
                assert_eq!(p.escape_status.0,[true,true],"the native hit must not replace either paired clip");
                attack_frame=Some(frame);
                eprintln!("BCAS25009 original reverse Attack changes actual npc-alive? at {:.3}s frame {frame}",p.escape_status.3);
            }
            if elapsed>=200 {
                assert!(attack_frame.is_some(),"native paired Attack never defeated the original actor: {:?}",p.escape_status);
                assert_eq!(p.escape_status.0,[false,false],"the two authored pose tracks must naturally retire");
                assert!(air_delay_expired,"mounted timer did not naturally retire after the two tracks");
                done=true;
                break;
            }
        } else if let Some((owners, at)) = &p.escape && on_world(LONDON_ESCAPE_CLIPS, owners) {
            let queued = p.escape_queued_at.context("no authored release enqueue before paired publication")?;
            assert!(queued < *at);
            assert_eq!(elbow_count, 3);
            assert_eq!(frame, returned_last.unwrap() + 13);
            escape_frame = Some(frame);
            eprintln!("BCAS25009 real fourth Circle: script reverse action queued {queued:.3}s; both release poses {at:.3}s frame {frame}");
        }
    }
    {
        let p = probe.lock().unwrap();
        let now = p.live_tutorial_selector.context("authentic tutorial selector did not publish")?;
        let retired = p.retired_tutorial_selector.context("authentic tutorial selector did not expire")?;
        assert!(now < 55. && (58. ..59.).contains(&retired), "live {now}, retired {retired}");
        eprintln!("London actual tutorial override published at {now:.3}, expired at {retired:.3} before later office play");
    }
    {
        let p = probe.lock().unwrap();
        // The original role alias switches Cutter in the same VM tick
        // that the scene creates the actor; birth is tested before script
        // dispatch by uc3_disc_party_and_script_exports.
        let after = p.cutter_authored_hostile_at.context("mounted script Cutter faction three")?;
        assert!(p.sullivan_ally_seen);
        eprintln!("London actual Cutter script sets hostile at {after:.3}; Sullivan stays friendly");
    }
    anyhow::ensure!(done,"headless input did not reach the authored simultaneous grapple owners (queued={pre_witness:?}, entry={entry:?}, holding_frames={holding_frames}, elbow_frame={elbow_frame:?}, escape_frame={escape_frame:?}): {}",
        String::from_utf8_lossy(&probe.lock().unwrap().latest));
    Ok(())
}
