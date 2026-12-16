// SPDX-License-Identifier: MPL-2.0
//! 21CDB8: ambient armed idle → requested combat idle. This is the
//! presentation graph only, not permission to act or a delay on damage.
use crate::{
    anim::Clip,
    anim_sets::AnimSets,
    anim_state::{StateTable, Transition},
    anim_tree::{Graph, Inputs},
    dc::sid,
    npc::Agent,
    player::{Animator, ClipInfo, Layer},
};
use std::collections::HashMap;

const COMBINED: &str = "__nd_armed_idle_lowered";
const FROM: u32 = 0x1804_c26f;
const AMBIENT: u32 = 0xd2c1_d39e;
const BASE: u32 = 0xc719_8589;
const OVER: u32 = 0x8ff5_345f;

/// A partial with weight 1 replaces the whole keyed joint before the
/// state-to-state blend. Flattening it alongside both bases applies its
/// weight twice; with the two gaze channels it would also exceed the
/// scene's layer limit. Assemble an exact same-clock view in both the
/// sensor and display libraries. Keep the source clips for every other tree.
pub(super) fn prepare(clips: &mut Vec<Clip>, sets: &AnimSets, chain: &[u32]) {
    if sets.resolve(chain, 0x6c4f_9df4) != BASE
        || sets.resolve(chain, 0x100a_2b27) != OVER
        || clips.iter().any(|c| sid(&c.name) == sid(COMBINED))
    {
        return;
    }
    let find = |key| clips.iter().find(|c| sid(&c.name) == key);
    let (Some(a), Some(b), Some(old)) = (find(BASE), find(OVER), find(AMBIENT)) else {
        return;
    };
    if a.hierarchy != 0x6077_142a
        || a.hierarchy != b.hierarchy
        || a.hierarchy != old.hierarchy
        || a.frames != b.frames
        || a.fps != b.fps
        || a.looping != b.looping
        || a.phase_frames != b.phase_frames
        || a.phase_per_frame != b.phase_per_frame
        || a.joints.len() != b.joints.len()
        || a.additive
        || b.additive
        || !a.unsupported.is_empty()
        || !b.unsupported.is_empty()
    {
        return;
    }
    let mut combined = a.clone();
    combined.name = COMBINED.into();
    for (joint, overlay) in combined.joints.iter_mut().zip(&b.joints) {
        if overlay.rotation.is_some() || overlay.translation.is_some() || overlay.scale.is_some() {
            *joint = overlay.clone();
        }
    }
    clips.push(combined);
}

pub(super) struct Fade {
    pub(super) edge: Transition,
    outgoing: Box<Animator>,
    elapsed: f32,
}

impl Fade {
    pub(super) fn begin(
        birth: u32,
        animator: &mut Animator,
        agent: &Agent,
        table: &StateTable,
        target: u32,
        clips: &HashMap<u32, ClipInfo>,
    ) -> Option<Self> {
        let edge = table.armed_idle_combat.as_ref()?;
        if birth != FROM
            || animator.machine.state != FROM
            || target != edge.target
            || agent.demeanor != 2
            || !agent.weapon_visible
            || agent.weapon_lowered
            || agent.anim_gunout == Some(false)
            || !clips.contains_key(&sid(COMBINED))
        {
            return None;
        }
        // 2E7FC8 processes the explicit request before the weight update.
        // 0x80 has no hold bit: both trees keep their own phase callbacks.
        let mut machine = animator.machine.clone();
        machine.force(target, edge.fade);
        let outgoing = Box::new(std::mem::replace(animator, Animator::new(machine)));
        Some(Self {
            edge: edge.clone(),
            outgoing,
            elapsed: 0.,
        })
    }

    pub(super) fn step(
        &mut self,
        graph: &mut Graph,
        table: &StateTable,
        clips: &HashMap<u32, ClipInfo>,
        map: &dyn Fn(u32) -> u32,
        inputs: &Inputs,
        dt: f32,
    ) -> Option<(Vec<Layer>, f32)> {
        self.elapsed += dt;
        let weight = self.edge.blend_weight(self.elapsed);
        if weight >= 1. {
            return None;
        }
        // An unavailable outgoing pose must not discard the incoming
        // state or its sight sample; keep the pre-existing direct path.
        let (old, _) = self
            .outgoing
            .present(graph, table, clips, map, inputs.clone(), FROM, dt)
            .ok()?;
        Some((old, weight))
    }
}

/// Share only *identical* additive controls. If another owner is already
/// lifting the upper body, this lowered, single-mask path no longer applies.
pub(super) fn compose(old: &[Layer], layers: &mut [Layer], weight: f32) {
    let ([ambient, left, up], [base, over, x, y]) = (old, layers) else {
        return;
    };
    if sid(&ambient.clip) != AMBIENT
        || sid(&base.clip) != BASE
        || sid(&over.clip) != OVER
        || !over.partial
        || over.additive
        || base.partial
        || base.additive
        || base.time != over.time
        || base.looping != over.looping
        || ambient.weight != 1.
        || base.weight != 1.
        || over.weight != 1.
        || !left.additive
        || !up.additive
        || left != x
        || up != y
    {
        return;
    }
    *over = Layer {
        clip: COMBINED.into(),
        weight,
        ..base.clone()
    };
    *base = Layer {
        weight: 1. - weight,
        ..ambient.clone()
    };
}

#[cfg(test)]
pub(super) fn verify(
    graph: &mut Graph,
    table: &StateTable,
    sets: &AnimSets,
    chain: &[u32],
    skeleton: &crate::skeleton::Skeleton,
    clips: &mut Vec<Clip>,
) -> anyhow::Result<()> {
    use crate::{anim_state::Machine, scene};
    use anyhow::Context;
    let edge = table
        .armed_idle_combat
        .as_ref()
        .context("missing included combat transition")?;
    assert_eq!(
        (edge.request, edge.target, edge.fade, edge.entry),
        (0x4651_23bf, 0x9edc_41ef, 0.2, 0.)
    );
    assert!(!edge.holds_previous_phase());
    let n = clips.len();
    prepare(clips, sets, chain);
    prepare(clips, sets, chain);
    assert_eq!(clips.len(), n + 1);
    let rig = scene::Rig { skeleton, clips };
    let full = crysirror_asset::pbr::load_pbr(&scene::animation_library(&rig).to_glb()?, |_| {
        anyhow::bail!("external model")
    })?;
    let sensors = scene::SensorRig::from_rig(&rig)?.context("sensor rig")?;
    let at = |name: &str| skeleton.names.iter().position(|n| n == name).unwrap();
    let info = super::npc_clip_infos(clips, sets, chain);
    let map = |key| sets.resolve(chain, key);
    let mut anim = Animator::new(Machine {
        state: FROM,
        time: 0.,
        previous: None,
        fade: 0.,
    });
    let inputs = super::npc_inputs();
    let (birth, _) = anim.present(graph, table, &info, &map, inputs.clone(), FROM, 0.016)?;
    assert_eq!(sid(&birth[0].clip), AMBIENT);
    let mut agent = Agent::new([0.; 3], [0., 0., 0., 1.]);
    assert!(Fade::begin(FROM, &mut anim, &agent, table, edge.target, &info).is_none());
    agent.demeanor = 2;
    assert!(Fade::begin(FROM, &mut anim, &agent, table, FROM, &info).is_none());
    assert!(Fade::begin(FROM, &mut anim, &agent, table, edge.target, &HashMap::new()).is_none());
    let mut fade =
        Fade::begin(FROM, &mut anim, &agent, table, edge.target, &info).context("armed alert")?;
    // Isolated 2E291C with the actual 2E6C58 curve and +213D8 duration.
    for (i, expected) in [
        0.018176006,
        0.068608016,
        0.14515205,
        0.24166407,
        0.3520001,
        0.47001612,
        0.5895681,
        0.7045122,
        0.80870414,
        0.89600015,
        0.96025604,
        0.995328,
        1.,
    ]
    .into_iter()
    .enumerate()
    {
        let old = fade.step(graph, table, &info, &map, &inputs, 0.016);
        let (mut layers, _) = anim.present(
            graph,
            table,
            &info,
            &map,
            inputs.clone(),
            edge.target,
            0.016,
        )?;
        let raw = scene::player_globals(&full, &layers);
        assert_eq!(layers.len(), 4);
        if i == 12 {
            assert!(old.is_none());
            break;
        }
        let (from, weight) = old.context("outgoing idle must still contribute")?;
        assert!((weight - expected).abs() < 1e-6);
        let mut owner = layers.clone();
        owner[1].weight = 0.5;
        let backup = owner.clone();
        compose(&from, &mut owner, weight);
        assert_eq!(owner, backup);
        compose(&from, &mut layers, weight);
        assert_eq!(layers[1].clip, COMBINED);
        assert_eq!(layers.len(), 4);
        assert_eq!(layers[0].weight, 1. - weight);
        assert_eq!(layers[1].weight, weight);
        assert!((layers[0].time - (i + 2) as f32 * 0.016).abs() < 1e-6);
        assert!((layers[1].time - (i + 1) as f32 * 0.016).abs() < 1e-6);
        let pose = scene::player_globals(&full, &layers);
        let sensor = sensors.sample_contacts(&layers);
        assert!(sensor.head.abs_diff_eq(pose[at("headb")], 1e-5));
        assert!(
            sensor
                .shoulder
                .unwrap()
                .abs_diff_eq(pose[at("r_shoulder")].w_axis.truncate(), 1e-5)
        );
        assert!(!pose[at("r_palm")].abs_diff_eq(raw[at("r_palm")], 1e-5));
        layers[1].weight = 1.;
        let packed = scene::player_globals(&full, &layers[1..]);
        assert_eq!(packed.len(), raw.len());
        assert!(packed.iter().zip(raw).all(|(x, y)| x.abs_diff_eq(y, 1e-5)));
    }
    Ok(())
}
