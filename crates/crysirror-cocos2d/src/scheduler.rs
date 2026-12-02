// SPDX-License-Identifier: MPL-2.0
//! `Scheduler` of cocos2d-x 3.17.2 (`base/CCScheduler.cpp`, MIT).
//!
//! A frame runs per-frame updates (priority < 0, == 0, > 0, each list in
//! priority then insertion order), then every target's timers (targets in
//! first-schedule order, timers in insertion order), then script entries
//! from the newest to the oldest. Callbacks belong to the script host, so
//! a frame is stepped: `begin_frame(dt)`, then `next_fire()` until `None`,
//! running each callback before asking for the next. Scheduling and
//! unscheduling from inside a callback therefore act exactly as upstream:
//! removed updates are only marked, a removed timer stops at once, and a
//! timer list emptied by its own callback is released after its target's
//! pass.

/// `CC_REPEAT_FOREVER` (`UINT_MAX - 1`).
pub const REPEAT_FOREVER: u32 = u32::MAX - 1;

/// A schedule's owner: a node or any script object.
pub type Target = u64;

#[derive(Clone, Debug, PartialEq)]
pub enum Fire {
    /// `scheduleUpdate`/`scheduleUpdateWithPriority`: call `update(dt)`.
    Update { target: Target, dt: f32 },
    /// A keyed timer (`schedule(callback, key, ...)` or a selector).
    Timer { target: Target, key: String, dt: f32 },
    /// `scheduleScriptFunc` handler.
    Script { entry: u32, handler: u64, dt: f32 },
}

#[derive(Clone, Debug)]
struct Timer {
    key: String,
    elapsed: f32,
    interval: f32,
    delay: f32,
    use_delay: bool,
    repeat: u32,
    run_forever: bool,
    executed: u32,
    aborted: bool,
}

impl Timer {
    fn new(key: String, interval: f32, repeat: u32, delay: f32) -> Self {
        let mut t = Timer { key, elapsed: -1., interval: 0., delay: 0., use_delay: false, repeat: 0, run_forever: false, executed: 0, aborted: false };
        t.setup(interval, repeat, delay);
        t
    }
    /// `setupTimerWithInterval`.
    fn setup(&mut self, interval: f32, repeat: u32, delay: f32) {
        self.elapsed = -1.;
        self.interval = interval;
        self.delay = delay;
        self.use_delay = delay > 0.;
        self.repeat = repeat;
        self.run_forever = repeat == REPEAT_FOREVER;
        self.executed = 0;
    }
    fn exhausted(&self) -> bool {
        !self.run_forever && self.executed > self.repeat
    }
}

/// Where `Timer::update` stopped: it may trigger several times per frame,
/// and each trigger runs the callback before the update continues.
#[derive(Clone, Copy, Debug)]
enum TimerStep {
    Start,
    /// The delay triggered; the exhaustion check and the loop follow.
    AfterDelay,
    /// The loop triggered at `interval`.
    AfterTrigger(f32),
}

enum Step {
    Fire(f32, TimerStep),
    /// `cancel()`: the timer unschedules itself.
    Cancel,
    Done,
}

#[derive(Clone, Debug)]
struct UpdateEntry {
    target: Target,
    priority: i32,
    paused: bool,
    deleted: bool,
}

#[derive(Clone, Debug)]
struct TargetTimers {
    target: Target,
    paused: bool,
    timers: Vec<Timer>,
}

#[derive(Clone, Debug)]
struct ScriptEntry {
    id: u32,
    handler: u64,
    timer: Timer,
    paused: bool,
    deleted: bool,
}

#[derive(Clone, Copy, Debug)]
enum Cursor {
    Idle,
    Updates(usize, usize),
    Timers { target: usize, timer: usize, step: TimerStep },
    /// Script entries are visited from the newest (index - 1) down.
    Scripts(usize, TimerStep),
}

pub struct Scheduler {
    pub time_scale: f32,
    /// Negative, zero and positive priority lists.
    updates: [Vec<UpdateEntry>; 3],
    targets: Vec<TargetTimers>,
    scripts: Vec<ScriptEntry>,
    next_script: u32,
    cursor: Cursor,
    dt: f32,
    /// The target whose timers run now and whether it emptied itself.
    salvaged: bool,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self { time_scale: 1., updates: Default::default(), targets: Vec::new(), scripts: Vec::new(), next_script: 0,
            cursor: Cursor::Idle, dt: 0., salvaged: false }
    }
}

fn list(priority: i32) -> usize {
    match priority {
        p if p < 0 => 0,
        0 => 1,
        _ => 2,
    }
}

impl Scheduler {
    fn locked(&self) -> bool {
        !matches!(self.cursor, Cursor::Idle)
    }

    /// `schedulePerFrame`: a changed priority reschedules; the same one is ignored.
    pub fn schedule_update(&mut self, target: Target, priority: i32, paused: bool) {
        if let Some(e) = self.updates.iter().flatten().find(|e| e.target == target && !e.deleted) {
            if e.priority == priority {
                return;
            }
            self.unschedule_update(target);
        }
        let entry = UpdateEntry { target, priority, paused, deleted: false };
        let l = &mut self.updates[list(priority)];
        // priorityIn inserts before the first entry of greater priority.
        let at = l.iter().position(|e| priority < e.priority).unwrap_or(l.len());
        if priority == 0 || at == l.len() {
            l.push(entry);
        } else {
            // Inserting before the running entry would replay it.
            if let Cursor::Updates(li, i) = &mut self.cursor
                && *li == list(priority) && at <= *i
            {
                *i += 1;
            }
            l.insert(at, entry);
        }
    }

    pub fn unschedule_update(&mut self, target: Target) {
        let locked = self.locked();
        for (li, l) in self.updates.iter_mut().enumerate() {
            if let Some(i) = l.iter().position(|e| e.target == target && !e.deleted) {
                if locked {
                    l[i].deleted = true;
                } else {
                    l.remove(i);
                    let _ = li;
                }
                return;
            }
        }
    }

    /// `schedule(callback, target, interval, repeat, delay, paused, key)`.
    pub fn schedule(&mut self, target: Target, key: &str, interval: f32, repeat: u32, delay: f32, paused: bool) {
        let entry = match self.targets.iter().position(|t| t.target == target) {
            Some(i) => &mut self.targets[i],
            None => {
                self.targets.push(TargetTimers { target, paused, timers: Vec::new() });
                self.targets.last_mut().expect("pushed")
            }
        };
        if let Some(t) = entry.timers.iter_mut().find(|t| !t.exhausted() && t.key == key) {
            t.setup(interval, repeat, delay);
            return;
        }
        entry.timers.push(Timer::new(key.to_owned(), interval, repeat, delay));
    }

    pub fn is_scheduled(&self, target: Target, key: &str) -> bool {
        self.targets.iter().any(|t| t.target == target && t.timers.iter().any(|x| x.key == key))
    }

    /// `unschedule(key, target)`.
    pub fn unschedule(&mut self, target: Target, key: &str) {
        let Some(ti) = self.targets.iter().position(|t| t.target == target) else { return };
        let Some(i) = self.targets[ti].timers.iter().position(|t| t.key == key) else { return };
        self.targets[ti].timers.remove(i);
        if let Cursor::Timers { target: ct, timer, step } = &mut self.cursor
            && *ct == ti
        {
            // Upstream decrements timerIndex and the loop increments it: an
            // earlier removal shifts the running index, removing the running
            // timer aborts it and the pass continues with its successor.
            if i < *timer {
                *timer -= 1;
            } else if i == *timer {
                *step = TimerStep::Start;
            }
        }
        if self.targets[ti].timers.is_empty() {
            match self.cursor {
                Cursor::Timers { target: ct, .. } if ct == ti => self.salvaged = true,
                _ => self.remove_target(ti),
            }
        }
    }

    fn remove_target(&mut self, ti: usize) {
        self.targets.remove(ti);
        if let Cursor::Timers { target, .. } = &mut self.cursor
            && ti < *target
        {
            *target -= 1;
        }
    }

    /// `unscheduleAllForTarget` (timers and the update entry).
    pub fn unschedule_all_for(&mut self, target: Target) {
        let keys: Vec<String> = self.targets.iter().filter(|t| t.target == target)
            .flat_map(|t| t.timers.iter().map(|x| x.key.clone())).collect();
        for key in keys {
            self.unschedule(target, &key);
        }
        self.unschedule_update(target);
    }

    pub fn pause_target(&mut self, target: Target, paused: bool) {
        for t in self.targets.iter_mut().filter(|t| t.target == target) {
            t.paused = paused;
        }
        for e in self.updates.iter_mut().flatten().filter(|e| e.target == target) {
            e.paused = paused;
        }
    }

    pub fn is_target_paused(&self, target: Target) -> bool {
        self.targets.iter().find(|t| t.target == target).map(|t| t.paused)
            .or_else(|| self.updates.iter().flatten().find(|e| e.target == target).map(|e| e.paused))
            .unwrap_or(false)
    }

    /// `scheduleScriptFunc`: repeat forever, no delay. Returns the entry id.
    pub fn schedule_script(&mut self, handler: u64, interval: f32, paused: bool) -> u32 {
        self.next_script += 1;
        let id = self.next_script;
        self.scripts.push(ScriptEntry { id, handler, timer: Timer::new(String::new(), interval, REPEAT_FOREVER, 0.), paused, deleted: false });
        id
    }

    pub fn unschedule_script(&mut self, id: u32) {
        if let Some(e) = self.scripts.iter_mut().rev().find(|e| e.id == id) {
            e.deleted = true;
        }
    }

    pub fn begin_frame(&mut self, dt: f32) {
        self.dt = if self.time_scale != 1. { dt * self.time_scale } else { dt };
        self.cursor = Cursor::Updates(0, 0);
    }

    /// The next callback of the frame begun by `begin_frame`.
    pub fn next_fire(&mut self) -> Option<Fire> {
        let dt = self.dt;
        loop {
            match self.cursor {
                Cursor::Idle => return None,
                Cursor::Updates(li, i) => {
                    if li == 3 {
                        self.cursor = Cursor::Timers { target: 0, timer: 0, step: TimerStep::Start };
                        continue;
                    }
                    let Some(e) = self.updates[li].get(i) else {
                        self.cursor = Cursor::Updates(li + 1, 0);
                        continue;
                    };
                    self.cursor = Cursor::Updates(li, i + 1);
                    if !e.paused && !e.deleted {
                        return Some(Fire::Update { target: e.target, dt });
                    }
                }
                Cursor::Timers { target, timer, step } => {
                    let Some(entry) = self.targets.get(target) else {
                        self.cursor = Cursor::Scripts(self.scripts.len(), TimerStep::Start);
                        continue;
                    };
                    if entry.paused || timer >= entry.timers.len() {
                        // The target's pass is over (issue #481 salvage).
                        let emptied = self.salvaged && entry.timers.is_empty();
                        self.salvaged = false;
                        let next = if emptied { self.targets.remove(target); target } else { target + 1 };
                        self.cursor = Cursor::Timers { target: next, timer: 0, step: TimerStep::Start };
                        continue;
                    }
                    let target_id = entry.target;
                    let t = &mut self.targets[target].timers[timer];
                    match step_timer(t, dt, step) {
                        Step::Fire(fired, next) => {
                            let key = t.key.clone();
                            self.cursor = Cursor::Timers { target, timer, step: next };
                            return Some(Fire::Timer { target: target_id, key, dt: fired });
                        }
                        Step::Cancel => {
                            let key = t.key.clone();
                            // unschedule leaves the cursor on the successor.
                            self.unschedule(target_id, &key);
                        }
                        Step::Done => self.cursor = Cursor::Timers { target, timer: timer + 1, step: TimerStep::Start },
                    }
                }
                Cursor::Scripts(i, step) => {
                    if i == 0 {
                        self.scripts.retain(|e| !e.deleted);
                        self.cursor = Cursor::Idle;
                        return None;
                    }
                    let e = &mut self.scripts[i - 1];
                    if e.deleted || e.paused {
                        self.cursor = Cursor::Scripts(i - 1, TimerStep::Start);
                        continue;
                    }
                    match step_timer(&mut e.timer, dt, step) {
                        Step::Fire(fired, next) => {
                            self.cursor = Cursor::Scripts(i, next);
                            return Some(Fire::Script { entry: e.id, handler: e.handler, dt: fired });
                        }
                        Step::Cancel | Step::Done => self.cursor = Cursor::Scripts(i - 1, TimerStep::Start),
                    }
                }
            }
        }
    }
}

/// Continue `Timer::update` from `step`.
fn step_timer(t: &mut Timer, dt: f32, step: TimerStep) -> Step {
    let interval = match step {
        TimerStep::Start => {
            if t.elapsed == -1. {
                t.elapsed = 0.;
                t.executed = 0;
                return Step::Done;
            }
            t.elapsed += dt;
            if t.use_delay {
                if t.elapsed < t.delay {
                    return Step::Done;
                }
                t.executed += 1;
                t.elapsed -= t.delay;
                t.use_delay = false;
                return Step::Fire(t.delay, TimerStep::AfterDelay);
            }
            if t.interval > 0. { t.interval } else { t.elapsed }
        }
        TimerStep::AfterDelay => {
            if t.exhausted() {
                return Step::Cancel;
            }
            if t.interval > 0. { t.interval } else { t.elapsed }
        }
        TimerStep::AfterTrigger(interval) => {
            if t.exhausted() {
                return Step::Cancel;
            }
            if t.elapsed <= 0. {
                return Step::Done;
            }
            interval
        }
    };
    if t.elapsed >= interval && !t.aborted {
        t.executed += 1;
        t.elapsed -= interval;
        Step::Fire(interval, TimerStep::AfterTrigger(interval))
    } else {
        Step::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(s: &mut Scheduler, dt: f32) -> Vec<Fire> {
        s.begin_frame(dt);
        std::iter::from_fn(|| s.next_fire()).collect()
    }

    #[test]
    fn updates_run_by_priority_then_timers_then_scripts_newest_first() {
        let mut s = Scheduler::default();
        s.schedule_update(1, 0, false);
        s.schedule_update(2, -5, false);
        s.schedule_update(3, 4, false);
        s.schedule_update(4, -10, false);
        let a = s.schedule_script(100, 0., false);
        let b = s.schedule_script(200, 0., false);
        let first = frame(&mut s, 0.1);
        let order: Vec<Target> = first.iter().filter_map(|f| match f { Fire::Update { target, .. } => Some(*target), _ => None }).collect();
        assert_eq!(order, [4, 2, 1, 3]);
        // Script timers start on their second frame.
        assert!(!first.iter().any(|f| matches!(f, Fire::Script { .. })));
        let scripts: Vec<u32> = frame(&mut s, 0.1).iter().filter_map(|f| match f { Fire::Script { entry, .. } => Some(*entry), _ => None }).collect();
        assert_eq!(scripts, [b, a]);
    }

    #[test]
    fn timers_honour_interval_repeat_delay_and_catch_up() {
        let mut s = Scheduler::default();
        s.schedule(7, "tick", 0.25, 2, 0.5, false);
        assert!(frame(&mut s, 0.1).is_empty()); // first update only starts the clock
        assert!(frame(&mut s, 0.3).is_empty()); // inside the delay
        // 0.6 elapsed: the delay fires with dt = delay, then the interval.
        let f = frame(&mut s, 0.3);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0], Fire::Timer { target: 7, key: "tick".into(), dt: 0.5 });
        // Catch up: 0.1 left + 0.5 = two intervals; repeat 2 = three calls total.
        let f = frame(&mut s, 0.5);
        assert_eq!(f.len(), 2);
        assert!(!s.is_scheduled(7, "tick"));
    }

    #[test]
    fn unscheduling_inside_a_frame_stops_later_callbacks() {
        let mut s = Scheduler::default();
        s.schedule_update(1, 0, false);
        s.schedule_update(2, 0, false);
        s.begin_frame(0.016);
        assert_eq!(s.next_fire(), Some(Fire::Update { target: 1, dt: 0.016 }));
        s.unschedule_update(2);
        assert_eq!(s.next_fire(), None);
        s.unschedule_update(1);
        s.schedule(9, "a", 0., REPEAT_FOREVER, 0., false);
        s.schedule(9, "b", 0., REPEAT_FOREVER, 0., false);
        frame(&mut s, 0.1);
        s.begin_frame(0.1);
        assert!(matches!(s.next_fire(), Some(Fire::Timer { ref key, .. }) if key == "a"));
        s.unschedule(9, "a"); // the running timer removes itself
        assert!(matches!(s.next_fire(), Some(Fire::Timer { ref key, .. }) if key == "b"));
        s.schedule(9, "a", 0., REPEAT_FOREVER, 0., false);
        s.unschedule(9, "b");
        assert_eq!(s.next_fire(), None);
        s.pause_target(9, true);
        assert!(frame(&mut s, 0.1).is_empty());
    }
}
