// SPDX-License-Identifier: MPL-2.0
//! BCAS20097 realtime cutscene script receipts, separate from TaskManagerPlayMovie.
//! This module does not admit a clip, load a cast, or apply a renderer layer.
use crate::{
    dc::{Dc, TYPE_SCRIPT_LAMBDA, sid},
    ss::World,
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashSet,
    num::NonZeroU64,
    sync::atomic::{AtomicU64, Ordering},
};

const TYPE_SCENE_INFO: u32 = sid("scene-info");
const END_EPSILON: f32 = f32::from_bits(0x38d1_b717);
static NEXT_SCENE_INSTANCE: AtomicU64 = AtomicU64::new(1);

/// An admitted realtime scene manager, not a movie task or a scene-info SID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SceneInstance(NonZeroU64);

impl SceneInstance {
    fn new() -> Result<Self> {
        // Tokens also reject handoff across a replacement Runtime, not
        // only a repeated scene-info SID inside the same Runtime.
        let mut last = NEXT_SCENE_INSTANCE.load(Ordering::Relaxed);
        loop {
            let next = last
                .checked_add(1)
                .context("scene instance serial exhausted")?;
            match NEXT_SCENE_INSTANCE.compare_exchange_weak(
                last,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Ok(Self(NonZeroU64::new(last).expect("initialized to 1"))),
                Err(actual) => last = actual,
            }
        }
    }
}

/// Exact name in one of the two original actor lookup domains.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActorName {
    Scene { instance: SceneInstance, name: u32 },
    Game(u32),
}

/// The owner-provided equivalent of the original weak pointer + generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WeakActor {
    pub slot: NonZeroU64,
    pub generation: NonZeroU64,
}

/// The lookup label is for routing/diagnostics; it does not rebind the slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Actor {
    pub name: ActorName,
    pub weak: WeakActor,
}

/// The actor component event, not a completed draw-layer update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ActorEvent {
    Hide = 0xf57b_a7ff,
    Show = 0x271a_f020,
}

#[derive(Clone, Copy)]
struct Interval {
    address: u32,
    begin: f32,
    end: f32,
    lambda: u32,
}

impl Interval {
    fn owns(self, previous: f32, current: f32) -> bool {
        if self.begin == 0. && self.end == 0. {
            previous == 0. && current == 0.
        } else if self.begin == -1. && self.end == -1. {
            previous == -1. && current == -1.
        } else {
            self.begin <= current && current < self.end - END_EPSILON
        }
    }
}

struct SceneInfo {
    address: u32,
    intervals: Vec<Interval>,
}

impl SceneInfo {
    fn load(dc: &Dc, name: u32) -> Result<Option<Self>> {
        let Some(module) = dc.module(sid("scenes")) else {
            return Ok(None);
        };
        let Some((_, address)) = module
            .entries
            .iter()
            .copied()
            .find(|&(entry, _)| entry == name)
        else {
            return Ok(None);
        };
        let inside = |at: u32, len: u32| {
            at >= module.base
                && at
                    .checked_add(len)
                    .is_some_and(|end| end <= module.base + module.len)
        };
        ensure!(
            address >= module.base + 4 && inside(address, 16),
            "scene-info header outside scenes module"
        );
        ensure!(
            dc.mem.type_of(address)? == TYPE_SCENE_INFO && dc.mem.u32(address + 4)? == name,
            "wrong scene-info entry"
        );
        let count = dc.mem.u32(address + 8)?;
        let table = dc.mem.u32(address + 12)?;
        let size = count.checked_mul(12).context("scene-info table overflow")?;
        ensure!(
            count == 0 || inside(table, size),
            "scene-info intervals outside scenes module"
        );
        let mut intervals = Vec::with_capacity(count as usize);
        for i in 0..count {
            let address = table + 12 * i;
            let lambda = dc.mem.u32(address + 8)?;
            ensure!(
                lambda >= module.base + 4
                    && inside(lambda, 12)
                    && dc.mem.type_of(lambda)? == TYPE_SCRIPT_LAMBDA,
                "invalid scene-info lambda"
            );
            intervals.push(Interval {
                address,
                begin: dc.mem.f32(address)?,
                end: dc.mem.f32(address + 4)?,
                lambda,
            });
        }
        Ok(Some(Self { address, intervals }))
    }

    /// 8BDDD8 passes the relocated row, scene record, and current f32 word
    /// to each 158288 callback in table order. It does not query an interval
    /// traversed wholly between samples.
    fn callbacks(&self, previous: f32, current: f32) -> Vec<(u32, [u32; 3])> {
        self.intervals
            .iter()
            .filter(|row| row.owns(previous, current))
            .map(|row| (row.lambda, [row.address, self.address, current.to_bits()]))
            .collect()
    }
}

struct CastEntry {
    scene: Actor,
    bound_game: Option<Actor>,
}

struct Playback {
    instance: SceneInstance,
    info: SceneInfo,
    cast: Vec<CastEntry>,
    entered: bool,
    /// 8BFE2C–8BFE44 initializes previous-frame +88 to -1, even after
    /// evaluating the explicit (0,0) entry callback.
    clock: f32,
}

#[derive(Default)]
pub(crate) struct Director {
    scene: Option<Playback>,
}

impl Director {
    pub(crate) fn prepare(
        &mut self,
        dc: &Dc,
        name: u32,
        cast: &[(u32, WeakActor)],
    ) -> Result<Option<SceneInstance>> {
        if self.scene.is_some() {
            return Ok(None);
        }
        let Some(info) = SceneInfo::load(dc, name)? else {
            return Ok(None);
        };
        let mut names = HashSet::with_capacity(cast.len());
        ensure!(
            cast.iter().all(|(n, _)| names.insert(*n)),
            "ambiguous scene cast slot SID"
        );
        let instance = SceneInstance::new()?;
        let cast = cast
            .iter()
            .map(|&(name, weak)| CastEntry {
                scene: Actor {
                    name: ActorName::Scene { instance, name },
                    weak,
                },
                bound_game: None,
            })
            .collect();
        self.scene = Some(Playback {
            instance,
            info,
            cast,
            entered: false,
            clock: -1.,
        });
        Ok(Some(instance))
    }

    pub(crate) fn entry(&mut self, instance: SceneInstance) -> Option<Vec<(u32, [u32; 3])>> {
        let scene = self
            .scene
            .as_mut()
            .filter(|s| s.instance == instance && !s.entered)?;
        scene.entered = true;
        Some(scene.info.callbacks(0., 0.))
    }

    pub(crate) fn advance(
        &mut self,
        instance: SceneInstance,
        current: f32,
    ) -> Option<Vec<(u32, [u32; 3])>> {
        let scene = self
            .scene
            .as_mut()
            .filter(|s| s.instance == instance && s.entered)?;
        // 8C1058 publishes only an advancing controller sample. This API
        // accepts that native frame coordinate, not seconds since task start.
        if !current.is_finite() || current < 0. || current <= scene.clock {
            return None;
        }
        let previous = std::mem::replace(&mut scene.clock, current);
        Some(scene.info.callbacks(previous, current))
    }

    pub(crate) fn exit(&self, instance: SceneInstance) -> Option<Vec<(u32, [u32; 3])>> {
        let scene = self.scene.as_ref().filter(|s| s.instance == instance)?;
        Some(if scene.entered {
            scene.info.callbacks(-1., -1.)
        } else {
            Vec::new()
        })
    }

    pub(crate) fn retire(&mut self) {
        self.scene = None;
    }

    fn active(&self) -> Option<&Playback> {
        self.scene.as_ref().filter(|s| s.entered)
    }

    fn current(world: &dyn World, actor: Actor) -> bool {
        world.cutscene_actor_is_current(actor.weak)
    }

    fn game(world: &dyn World, name: u32) -> Option<Actor> {
        let actor = Actor {
            name: ActorName::Game(name),
            weak: world.cutscene_game_actor(name)?,
        };
        Self::current(world, actor).then_some(actor)
    }

    fn publish(world: &mut dyn World, actor: Actor, event: ActorEvent) {
        if Self::current(world, actor) && world.cutscene_actor_accepts_event(actor) {
            world.cutscene_actor_event(actor, event);
        }
    }

    pub(crate) fn hide(&self, world: &mut dyn World, name: u32) {
        if let Some(scene) = self.active() {
            let key = ActorName::Scene {
                instance: scene.instance,
                name,
            };
            if let Some(entry) = scene.cast.iter().find(|e| e.scene.name == key) {
                Self::publish(world, entry.scene, ActorEvent::Hide);
            }
            // The optional scene manager's 8B99D0 independently resolves
            // gameplay even when its own cast lookup/weak check failed.
            if let Some(game) = Self::game(world, name) {
                Self::publish(world, game, ActorEvent::Hide);
            }
        }
        // The outer 8BBA58 does it again, with a fresh weak lookup.
        if let Some(game) = Self::game(world, name) {
            Self::publish(world, game, ActorEvent::Hide);
        }
    }

    pub(crate) fn show(&self, world: &mut dyn World, name: u32) {
        if let Some(game) = Self::game(world, name) {
            Self::publish(world, game, ActorEvent::Show);
        }
    }

    pub(crate) fn bind(&mut self, world: &dyn World, game_name: u32, scene_name: u32) {
        let Some(scene) = self.scene.as_mut().filter(|s| s.entered) else {
            return;
        };
        let key = ActorName::Scene {
            instance: scene.instance,
            name: scene_name,
        };
        let game = Self::game(world, game_name);
        if let Some(entry) = scene
            .cast
            .iter_mut()
            .find(|e| e.scene.name == key && Self::current(world, e.scene))
        {
            // 8B9B58 copies the gameplay weak pair, including a null
            // result, into the live scene actor +356/+360.
            entry.bound_game = game;
        }
    }

    #[cfg(all(test, feature = "runtime"))]
    pub(crate) fn bound_for_test(&self, instance: SceneInstance, name: u32) -> Option<Actor> {
        let key = ActorName::Scene { instance, name };
        self.active()?
            .cast
            .iter()
            .find(|slot| slot.scene.name == key)?
            .bound_game
    }

    pub(crate) fn notify_bound_cast(&self, world: &mut dyn World, event: ActorEvent) {
        let Some(scene) = self.active() else {
            return;
        };
        for entry in &scene.cast {
            if Self::current(world, entry.scene) {
                if let Some(game) = entry.bound_game {
                    Self::publish(world, game, event);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_info_clock_sentinels_do_not_report_intervals_skipped_between_samples() {
        let row = |begin, end| Interval {
            address: 0,
            begin,
            end,
            lambda: 0,
        };
        assert!(row(0., 0.).owns(0., 0.));
        assert!(!row(0., 0.).owns(-1., 0.));
        assert!(row(-1., -1.).owns(-1., -1.));
        assert!(!row(-1., -1.).owns(0., -1.));
        assert!(row(0., 1000.).owns(0., 0.));
        assert!(row(9., 10.).owns(8., 9.));
        assert!(!row(9., 10.).owns(8., 11.));
        let end = 10. - END_EPSILON;
        assert!(!row(9., 10.).owns(9., end));
        assert!(row(9., 10.).owns(9., f32::from_bits(end.to_bits() - 1)));
        assert!(!row(9., 10.).owns(9., f32::NAN));
    }

    #[cfg(feature = "runtime")]
    mod installed {
        use super::*;
        use crate::ss::{Property, Runtime};
        use crysirror_core::vfs::VfsProvider;
        use std::collections::HashMap;

        const WAR: &str = "cs-war-cornered-12";
        const TEASER: &str = "cs-teaser-cliffhanger";
        const WAR_ACTOR: u32 = 0xd94b_6c47;
        const TEASER_ACTOR: u32 = 0x1a4c_5f4a;

        fn dc() -> Result<Dc> {
            let pak = crate::adapter::tests::installed_archive("p602-scenes", "dc1.psarc")?;
            let bytes = crysirror_resource::read_all(pak.open("scenes.bin")?.as_ref(), 1 << 20)?;
            let mut dc = Dc::default();
            dc.load(sid("scenes"), &bytes)?;
            Ok(dc)
        }

        #[derive(serde::Deserialize)]
        struct RetailRows {
            name: String,
            previous: f32,
            current: Option<f32>,
            calls: Vec<[u32; 2]>,
        }

        #[test]
        #[ignore = "requires installed BCAS20097 scenes.bin; no game, clip or renderer"]
        fn installed_scene_info_runs_actual_original_intervals_with_exact_callback_abi()
        -> Result<()> {
            let dc = dc()?;
            let base = dc.module(sid("scenes")).unwrap().base;
            let retail: Vec<RetailRows> =
                serde_json::from_str(include_str!("../tests/data/bcas20097-scene-info-rows.json"))?;
            assert_eq!(retail.len(), 30);
            for row in retail {
                let info = SceneInfo::load(&dc, sid(&row.name))?
                    .context("original scene-info not loaded")?;
                assert_eq!(
                    info.address - base,
                    if row.name == WAR { 0xa48 } else { 0xbec }
                );
                let t = row.current.unwrap_or(f32::NAN);
                let callbacks = info.callbacks(row.previous, t);
                let actual = callbacks
                    .iter()
                    .map(|(lambda, args)| {
                        assert_eq!(args[1..], [info.address, t.to_bits()]);
                        [args[0] - base, lambda - base]
                    })
                    .collect::<Vec<_>>();
                assert_eq!(actual, row.calls, "{} ({}, {t})", row.name, row.previous);
            }
            Ok(())
        }

        #[derive(Default)]
        struct Receivers {
            next_slot: u64,
            game_names: HashMap<u32, WeakActor>,
            slots: HashMap<NonZeroU64, NonZeroU64>,
            retired: HashSet<Actor>,
            notices: Vec<(Actor, ActorEvent)>,
            generic_visibility: Vec<(u32, bool)>,
        }
        impl Receivers {
            fn new_slot(&mut self, generation: u64) -> WeakActor {
                self.next_slot += 1;
                let slot = NonZeroU64::new(self.next_slot).unwrap();
                let generation = NonZeroU64::new(generation).unwrap();
                self.slots.insert(slot, generation);
                WeakActor { slot, generation }
            }
            fn publish_game(&mut self, name: u32, generation: u64) -> Actor {
                let weak = self.new_slot(generation);
                self.game_names.insert(name, weak);
                Actor {
                    name: ActorName::Game(name),
                    weak,
                }
            }
            fn rekey(&mut self, old: Actor, generation: u64) {
                let generation = NonZeroU64::new(generation).unwrap();
                self.slots.insert(old.weak.slot, generation);
            }
            fn remove_name(&mut self, name: ActorName) {
                let ActorName::Game(key) = name else {
                    panic!("expected game name")
                };
                self.game_names.remove(&key);
            }
            fn expect(&mut self, notices: &[(Actor, ActorEvent)]) {
                assert_eq!(self.notices, notices);
                assert!(
                    self.generic_visibility.is_empty(),
                    "scene row used legacy generic visibility path"
                );
                self.notices.clear();
            }
        }
        impl World for Receivers {
            fn now(&self) -> f64 {
                0.
            }
            fn print(&mut self, _: &str) {}
            fn level_spawned(&self, _: u32) -> bool {
                false
            }
            fn object_spawned(&self, _: u32) -> bool {
                false
            }
            fn spawn(&mut self, _: u32) -> bool {
                false
            }
            fn kill(&mut self, _: u32) -> bool {
                false
            }
            fn locator(&self, _: u32) -> Option<([f32; 3], [f32; 4])> {
                None
            }
            fn property(&self, _: u32, _: u32) -> Option<Property> {
                None
            }
            fn fade(&mut self, _: [f32; 3], _: f32, _: f32) {}
            fn camera(&mut self, _: u32, _: f32) {}
            fn player_controls(&mut self, _: bool) {}
            fn sticks(&self, _: u32) -> [f32; 4] {
                [0.; 4]
            }
            fn cutscene_game_actor(&self, name: u32) -> Option<WeakActor> {
                self.game_names.get(&name).copied()
            }
            fn cutscene_actor_is_current(&self, weak: WeakActor) -> bool {
                self.slots.get(&weak.slot).copied() == Some(weak.generation)
            }
            fn cutscene_actor_accepts_event(&self, actor: Actor) -> bool {
                !self.retired.contains(&actor)
            }
            fn cutscene_actor_event(&mut self, actor: Actor, event: ActorEvent) {
                self.notices.push((actor, event));
            }
            fn set_visible(&mut self, name: u32, visible: bool) -> bool {
                self.generic_visibility.push((name, visible));
                true
            }
        }

        fn load(
            rt: &mut Runtime,
            world: &mut Receivers,
            scene: &str,
            name: u32,
            cast: bool,
        ) -> Result<(SceneInstance, Actor, Actor)> {
            let weak = world.new_slot(301);
            let slots = [(name, weak)];
            let k = rt
                .prepare_scene_info(sid(scene), if cast { &slots } else { &[] })?
                .context("prepare cutscene")?;
            let s = Actor {
                name: ActorName::Scene { instance: k, name },
                weak,
            };
            let g = world.publish_game(name, 501);
            Ok((k, s, g))
        }

        #[test]
        #[ignore = "requires installed BCAS20097 scenes.bin; authored VM lambdas only"]
        fn installed_scene_info_vm_dispatch_and_teardown_keep_scene_and_game_generations_separate()
        -> Result<()> {
            use ActorEvent::{Hide, Show};
            for (name, actor) in [(WAR, WAR_ACTOR), (TEASER, TEASER_ACTOR)] {
                let mut rt = Runtime::new(dc()?);
                let mut world = Receivers::default();
                let (key, s, g) = load(&mut rt, &mut world, name, actor, true)?;
                let mut other_rt = Runtime::new(dc()?);
                let mut other_world = Receivers::default();
                let (other_key, _, _) = load(&mut other_rt, &mut other_world, name, actor, true)?;
                assert_ne!(other_key, key);
                assert_eq!(other_rt.enter_scene_info(&mut other_world, key)?, None);
                assert_eq!(other_rt.exit_scene_info(&mut other_world, key)?, None);
                assert!(rt.prepare_scene_info(sid(name), &[])?.is_none());
                assert_eq!(rt.advance_scene_info(&mut world, key, 1.)?, None);
                assert_eq!(
                    rt.enter_scene_info(&mut world, key)?,
                    Some(if name == WAR { 11 } else { 2 })
                );
                world.expect(&[(s, Hide), (g, Hide), (g, Hide)]);
                assert_eq!(rt.enter_scene_info(&mut world, key)?, None);
                // On the first sampling tick current=0, previous=-1:
                // the ordinary WAR window still runs, the TEASER entry doesn't.
                assert_eq!(
                    rt.advance_scene_info(&mut world, key, 0.)?,
                    Some(if name == WAR { 11 } else { 1 })
                );
                if name == WAR {
                    world.expect(&[(s, Hide), (g, Hide), (g, Hide)]);
                } else {
                    world.expect(&[]);
                }
                assert_eq!(rt.advance_scene_info(&mut world, key, 0.)?, None);
                assert_eq!(rt.advance_scene_info(&mut world, key, f32::NAN)?, None);

                // The explicit show native looks only in the game namespace.
                rt.call_for_test(&mut world, "cutscene-show-actor", &[actor])?;
                world.expect(&[(g, Show)]);
                let other = if name == WAR { TEASER_ACTOR } else { WAR_ACTOR };
                let bound = world.publish_game(other, 501);
                // Deliberately different game and scene names; binding
                // stores ownership, not an immediate visibility effect.
                rt.call_for_test(&mut world, "cutscene-bind-actor", &[other, actor])?;
                world.expect(&[]);
                let still_alive = rt.inner_cutscene_binding_for_test(key, actor);
                assert_eq!(still_alive, Some(bound));
                assert_eq!(rt.exit_scene_info(&mut world, key)?, Some(0));
                // Teardown restores only the original binding, not every
                // same-name owner hidden by authored scene lambdas.
                world.expect(&[(bound, Show)]);
                assert_eq!(rt.exit_scene_info(&mut world, key)?, None);
                assert_eq!(rt.advance_scene_info(&mut world, key, 1.)?, None);

                let (reopened, new_s, g) = load(&mut rt, &mut world, name, actor, true)?;
                assert_ne!(reopened, key);
                assert_eq!(rt.enter_scene_info(&mut world, key)?, None);
                assert_eq!(
                    rt.enter_scene_info(&mut world, reopened)?,
                    Some(if name == WAR { 11 } else { 2 })
                );
                world.expect(&[(new_s, Hide), (g, Hide), (g, Hide)]);
                rt.call_for_test(&mut world, "cutscene-bind-actor", &[other, actor])?;
                world.rekey(bound, 509);
                world.publish_game(other, 509);
                // A valid current registry entry is not the old weak link.
                assert_eq!(rt.exit_scene_info(&mut world, reopened)?, Some(0));
                world.expect(&[]);
                rt.call_for_test(&mut world, "cutscene-hide-actor", &[actor])?;
                world.expect(&[(g, Hide)]);
            }
            Ok(())
        }

        #[derive(serde::Deserialize)]
        struct RetailActors {
            scene: String,
            test: String,
            case_sid: String,
            calls: Vec<[String; 2]>,
        }

        #[test]
        #[ignore = "requires installed BCAS20097 scenes.bin; isolated event receiver observations"]
        fn installed_scene_info_actor_calls_match_native_weak_slot_controls() -> Result<()> {
            use ActorEvent::{Hide, Show};
            let samples: Vec<RetailActors> = serde_json::from_str(include_str!(
                "../tests/data/bcas20097-scene-info-actors.json"
            ))?;
            assert_eq!(samples.len(), 36);
            let mut rt = Runtime::new(dc()?);
            for sample in samples {
                let name = u32::from_str_radix(&sample.case_sid, 16)?;
                let other = if sample.scene == WAR {
                    TEASER_ACTOR
                } else {
                    WAR_ACTOR
                };
                let mut w = Receivers::default();
                let (k, s, g) = load(
                    &mut rt,
                    &mut w,
                    &sample.scene,
                    name,
                    sample.test != "no_scene_actor",
                )?;
                let distinct_game = w.publish_game(other, 501);
                if sample.test == "no_manager" {
                    rt.exit_scene_info(&mut w, k)?;
                } else {
                    rt.enter_scene_info(&mut w, k)?;
                }
                assert!(w.generic_visibility.is_empty());
                w.notices.clear();
                let expected_game = if matches!(
                    sample.test.as_str(),
                    "entry_bound_game"
                        | "exit_bound_game"
                        | "exit_still_live_old_binding_after_name_reuse"
                ) {
                    distinct_game
                } else {
                    g
                };
                match sample.test.as_str() {
                    "same_name"
                    | "no_scene_actor"
                    | "stale_scene_weak"
                    | "retired_scene_actor"
                    | "stale_game_weak"
                    | "retired_game_actor"
                    | "no_manager"
                    | "no_game_actor" => {
                        match sample.test.as_str() {
                            "stale_scene_weak" => {
                                w.rekey(s, 302);
                            }
                            "stale_game_weak" => w.rekey(g, 503),
                            "no_game_actor" => w.remove_name(g.name),
                            "retired_scene_actor" => {
                                w.retired.insert(s);
                            }
                            "retired_game_actor" => {
                                w.retired.insert(g);
                            }
                            _ => {}
                        }
                        rt.call_for_test(&mut w, "cutscene-hide-actor", &[name])?;
                    }
                    "explicit_show_same_name" | "explicit_show_has_only_scene_actor" => {
                        if sample.test == "explicit_show_has_only_scene_actor" {
                            w.remove_name(g.name);
                        }
                        rt.call_for_test(&mut w, "cutscene-show-actor", &[name])?;
                    }
                    "bind_distinct_sids"
                    | "entry_bound_game"
                    | "exit_bound_game"
                    | "exit_still_live_old_binding_after_name_reuse"
                    | "exit_stale_bound_game_with_replacement" => {
                        rt.call_for_test(&mut w, "cutscene-bind-actor", &[other, name])?;
                        assert_eq!(
                            rt.inner_cutscene_binding_for_test(k, name),
                            Some(distinct_game)
                        );
                        match sample.test.as_str() {
                            "entry_bound_game" => rt.notify_cutscene_bound_for_test(&mut w, Hide),
                            "exit_bound_game" => {
                                rt.exit_scene_info(&mut w, k)?;
                            }
                            "exit_still_live_old_binding_after_name_reuse" => {
                                let next = w.publish_game(other, 509);
                                assert_ne!(next.weak.slot, distinct_game.weak.slot);
                                rt.exit_scene_info(&mut w, k)?;
                            }
                            "exit_stale_bound_game_with_replacement" => {
                                w.rekey(distinct_game, 509);
                                w.publish_game(other, 509);
                                rt.exit_scene_info(&mut w, k)?;
                            }
                            _ => {}
                        }
                    }
                    "bind_stale_scene" => {
                        w.rekey(s, 302);
                        rt.call_for_test(&mut w, "cutscene-bind-actor", &[other, name])?;
                        assert_eq!(rt.inner_cutscene_binding_for_test(k, name), None);
                    }
                    "bind_absent_game_clears_binding" | "no_bound_game_to_restore" => {
                        rt.call_for_test(&mut w, "cutscene-bind-actor", &[name, name])?;
                        assert_eq!(rt.inner_cutscene_binding_for_test(k, name), Some(g));
                        w.remove_name(g.name);
                        rt.call_for_test(&mut w, "cutscene-bind-actor", &[name, name])?;
                        assert_eq!(rt.inner_cutscene_binding_for_test(k, name), None);
                        if sample.test == "no_bound_game_to_restore" {
                            w.game_names.insert(name, g.weak);
                            rt.exit_scene_info(&mut w, k)?;
                        }
                    }
                    unk => anyhow::bail!("unknown retail receiver control {unk}"),
                }
                let expected = sample
                    .calls
                    .iter()
                    .map(|[owner, event]| {
                        let actor = match owner.as_str() {
                            "scene" => s,
                            "game" => expected_game,
                            other => panic!("{other}"),
                        };
                        let event = match event.as_str() {
                            "F57BA7FF" => Hide,
                            "271AF020" => Show,
                            other => panic!("{other}"),
                        };
                        (actor, event)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(w.notices, expected, "{} {}", sample.scene, sample.test);
                assert!(w.generic_visibility.is_empty());
                rt.exit_scene_info(&mut w, k)?;
            }
            Ok(())
        }
    }
}
