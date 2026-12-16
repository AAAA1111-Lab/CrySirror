// SPDX-License-Identifier: MPL-2.0
//! Narrow synchronous camera effect of a standalone SSC director message.
//! 7C8D58 -> 7DD5F8 runs the receiver's Begin before 13B210 can retire
//! the issuer. 356770/3564E0 keeps a lower-priority successor in reserve;
//! the outgoing duration goes to its selected controller, not to free look.
//! Only the camera effect is synchronous here. General SSC events and the
//! actual receiver Begin still run normally, with a one-use applied receipt.

use super::*;

const STANDALONE_SCRIPT: u32 = 0xc013_a7cd;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[doc(hidden)]
pub struct CameraRequester {
    pub name: u32,
    pub revision: u64,
    process: usize,
    vm: u64,
    task: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[doc(hidden)]
pub struct AnimatedCameraRequest {
    pub owner: CameraRequester,
    pub priority: i32,
    pub request: u64,
}

#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct CameraSuccessor {
    pub director: CameraRequester,
    pub name: u32,
    pub revision: u64,
    pub priority: i32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Applied {
    next: CameraSuccessor,
    event: u32,
    old_state: u32,
    new_state: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Handoff {
    from: AnimatedCameraRequest,
    applied: Applied,
    fade: f32,
}

/// Conservative exclusion of a third unretired SSC request. The names
/// are never selected, scored, or used to drive a fallback camera.
#[derive(Default)]
pub(super) struct Requests {
    known: HashSet<u32>,
    overflow: bool,
}

impl Requests {
    pub(super) fn note(&mut self, name: u32) {
        if self.known.len() == 64 && !self.known.contains(&name) {
            // Do not retain unrestricted history or assume an omitted
            // request vanished. Only explicit disable-all reopens.
            self.overflow = true;
        } else if !self.overflow {
            self.known.insert(name);
        }
    }
    pub(super) fn retire(&mut self, name: u32) { self.known.remove(&name); }
    fn only(&self,name:u32)->bool {
        !self.overflow && self.known.len() == 1 && self.known.contains(&name)
    }
}

impl Inner {
    pub(super) fn camera_requester(&self, world: &dyn World, process: usize) -> Option<CameraRequester> {
        let p = self.procs.get(process)?;
        if p.dead || p.spawner != Some(p.name) || world.object_type(p.name)? != STANDALONE_SCRIPT {
            return None;
        }
        let mut named = self.procs.iter().enumerate().filter(|(_, t)| !t.dead && t.name == p.name);
        if named.next()?.0 != process || named.next().is_some() { return None; }
        Some(CameraRequester {name:p.name,revision:world.camera_spawner_revision(p.name)?,
            process,vm:self.camera_vm,task:self.task_generation})
    }
}

fn one_track(dc: &Dc, addr: u32) -> Option<(u32,u32)> {
    if dc.mem.u32(addr).ok()? != 1 { return None; }
    let track = dc.mem.u32(addr + 4).ok()?;
    Some((dc.mem.u32(track + 8).ok()?,dc.mem.u32(track + 4).ok()?))
}

fn unconditional_listener(dc: &Dc, state: u32, event: u32, expected: u32) -> Option<()> {
    let (count, blocks) = (dc.mem.u32(state + 4).ok()?,dc.mem.u32(state + 8).ok()?);
    if count >= 4096 { return None; }
    for i in 0..count {
        let row = blocks + 16 * i;
        if dc.mem.u32(row).ok()? == KIND_EVENT && dc.mem.u32(row + 4).ok()? == event {
            return (dc.mem.u32(row + 8).ok()? == 0 && dc.mem.u32(row + 12).ok()? == expected).then_some(());
        }
    }
    None
}

fn simple_go(dc: &Dc, p: &Process, event: u32) -> Option<(u32,u32)> {
    let old = p.state?;
    if p.pending_go.is_some() || !p.groups.is_empty() || block(dc,old,KIND_END,0).ok()?.is_some() { return None; }
    let (state, addr) = match event_handlers(dc,p,old,event).ok()? {
        [Some(g),None] => (old,g),
        [None,Some(g)] => (p.common_state?,g),
        _ => return None,
    };
    unconditional_listener(dc,state,event,addr)?;
    let (pair,1) = one_track(dc,addr)? else { return None; };
    let (native,args) = crate::script::literal_native(dc,dc.mem.u32(pair+4).ok()?)?;
    if native != sid("go") || args.as_slice() != [event] { return None; }
    let next = state_by_name(dc,p.script,event).ok()??;
    (next != old).then_some((old,next))
}

impl Applied {
    pub(super) fn receiver_live(self, inner: &Inner, world: &dyn World, proc: usize) -> bool {
        inner.camera_requester(world,proc) == Some(self.next.director)
    }

    pub(super) fn begin_state(self, state: u32) -> bool { state == self.new_state }
    pub(super) fn matches_go(self, event: u32) -> bool { event == self.event }

    pub(super) fn matches_enable(self, name: u32, words: &[u32]) -> bool {
        match words {
            [_,mode,_,priority,..] =>
                name == self.next.name && *mode == crate::camera_rail::SEMI_FIXED
                    && *priority as i32 == self.next.priority,
            _ => false,
        }
    }
}

impl Handoff {
    pub(super) fn plan(rt: &Runtime, world: &dyn World, i: usize, send: u32, next: u32) -> Option<Self> {
        let from = world.active_scripted_animated_camera()?;
        let dc = &rt.dc;
        let inner = &rt.inner;
        if inner.camera_requester(world,i)? != from.owner || from.priority < 0
            || !inner.camera_requests.only(from.owner.name) { return None; }
        let (op,a) = crate::script::literal_native(dc,next)?;
        let [owner,raw_time] = *a.as_slice() else { return None; };
        let fade = f32::from_bits(raw_time);
        if op != sid("camera-fade-out") || owner != sid("self") || !fade.is_finite() || fade * 300. < 1. {
            return None;
        }
        let (op,a) = crate::script::literal_native(dc,send)?;
        let [event,to] = *a.as_slice() else { return None; };
        if op != sid("send-event") || to == sid("self") || event == sid("go") { return None; }
        let j = inner.process(to)?;
        let director = inner.camera_requester(world,j)?;
        let p = &inner.procs[j];
        // This is the actual just-enqueued delivery, not a same-name event
        // discovered some frames afterward. Refuse to reorder other deliveries.
        if j == i || p.events.len() != 1
            || !matches!(p.events.front(),Some((e,EventArgs::Words(words),Some(from_name)))
                if *e == event && *from_name == from.owner.name && words.is_empty()) { return None; }
        let (old_state,new_state) = simple_go(dc,p,event)?;
        let (pair,len) = one_track(dc,block(dc,new_state,KIND_BEGIN,0).ok()??)?;
        if !(1..=8).contains(&len) { return None; }
        let mut successor = None;
        for k in 0..len {
            let (op,args) = crate::script::literal_native(dc,dc.mem.u32(pair+8*k+4).ok()?)?;
            match args.as_slice() {
                [name,mode,entry,priority,rate] if op == sid("camera-enable") => {
                    let (entry, priority) = (f32::from_bits(*entry), *priority as i32);
                    if successor.is_some() || *name != event || *mode != crate::camera_rail::SEMI_FIXED
                        || *name == from.owner.name || inner.process(*name).is_some()
                        || !(0..from.priority).contains(&priority) || !entry.is_finite() || entry < 0.
                        || *rate != 1f32.to_bits() { return None; }
                    successor = Some(CameraSuccessor {director, name:*name, priority, revision: world.camera_spawner_revision(*name)?});
                }
                [policy,target] if op == sid("send-event") => {
                    // A policy notification with no nested effect on the
                    // camera: prove its actual current closure, don't pull
                    // it (or the rest of the receiver) forward with the lens.
                    let n = inner.process(*target)?;
                    if n == i || n == j || !inner.procs[n].events.is_empty() { return None; }
                    if inner.procs[n].spawner != Some(*target) || inner.procs.iter()
                        .filter(|p| !p.dead && p.name == *target).count() != 1 { return None; }
                    let (_, end) = simple_go(dc,&inner.procs[n],*policy)?;
                    if block(dc,end,KIND_BEGIN,0).ok()?.is_some() { return None; }
                }
                [_,_,owner] if op == sid("set-symbol") && *owner == sid("self") => {}
                _ => return None,
            }
        }
        Some(Self {from,applied:Applied{next:successor?,event,old_state,new_state},fade})
    }

    pub(super) fn apply(self, ctx: &mut Ctx<'_>, owner:u32,fade:f32) -> bool {
        let r = self.applied;
        if owner != self.from.owner.name || fade.to_bits() != self.fade.to_bits()
            || ctx.proc.and_then(|p|ctx.inner.camera_requester(ctx.world,p)) != Some(self.from.owner)
            || !r.receiver_live(ctx.inner,ctx.world,r.next.director.process)
            || !ctx.inner.camera_requests.only(owner) { return false; }
        let p = &mut ctx.inner.procs[r.next.director.process];
        if p.pending_go.is_some() || p.state != Some(r.old_state) || p.events.len() != 1 { return false; }
        let Some((event,args,from)) = p.events.front_mut() else {return false;};
        if *event != r.event || *from != Some(owner)
            || !matches!(args, EventArgs::Words(w) if w.is_empty())
            || !ctx.world.replace_scripted_animated_camera(self.from,r.next,fade) {return false;}
        *args = EventArgs::AppliedCamera(r);
        ctx.inner.camera_requests.note(r.next.name);
        true
    }
}
