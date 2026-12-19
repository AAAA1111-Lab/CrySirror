// SPDX-License-Identifier: MPL-2.0
//! Retail Temple bats have their own StateObject graph and spawner splines.
//! They are not particles, player NPCs, or decorative stand-ins.
use anyhow::{ensure, Context, Result};
use crate::{dc::sid, mesh::Loaded, ss::Property as SpawnProperty, uc1_state_object as so};

pub(crate) const GRAPH: &str = "*so-bat*";
pub(crate) const RESOURCE: &str = "bat";
const PHASE_RAND: (&str, u32, &str) = ("anim-phase", 2, "rand");
const FLY_AWAY: &str = "fly-away";

#[derive(Clone, Copy, Debug)]
pub(crate) struct Placement {
    pub owner: u32,
    pub spline_name: u32,
    pub speed: f32,
}

pub(crate) fn placement(row: &crate::scene::SpawnerRecord) -> Option<Placement> {
    let num = row.name.strip_prefix("bat-")?.parse::<u8>().ok()?;
    if !(1..=20).contains(&num) || row.name != format!("bat-{num}") || row.art_group.as_deref() != Some(RESOURCE) {
        return None;
    }
    let text = |key| {
        let mut values = row.properties.iter().filter(|(id, _)| *id == sid(key));
        let (_, SpawnProperty::Str(text)) = values.next()? else {return None};
        values.next().is_none().then_some(text.as_str())
    };
    if text("script")? != GRAPH || text("monitor-task")? != "temple-0-temple-found" { return None; }
    let name = text("spline-name")?;
    if name != format!("bat-{num}-spline") { return None; }
    let mut props = row.properties.iter().filter(|(id, _)| *id == sid("spline-speed"));
    // PS3 source stores these overrides as textual values, not f32 PAK properties.
    let speed = match props.next() {
        None => 15.,
        Some((_, SpawnProperty::Str(text))) => text.parse::<f32>().ok()?,
        _ => return None,
    };
    if props.next().is_some() || !speed.is_finite() || speed <= 0. { return None; }
    Some(Placement { owner: sid(&row.name), spline_name: sid(name), speed })
}

fn exact(properties: &[so::Property], values: &[(&str, u32, &str)]) -> bool {
    properties.len() == values.len() && properties.iter().zip(values)
        .all(|(p, (name, kind, value))| p.id == sid(name) && p.value_flags == *kind
            && p.text.as_deref() == Some(*value) && p.value_id == sid(value))
}

pub(crate) fn graph(def: &so::Definition) -> bool {
    let [idle,wait,fly,done,returns] = def.states.as_slice() else { return false };
    let t = |s: &so::State, rows: &[&[(&str,u32,&str)]]| {
        s.transitions.len() == rows.len() && s.transitions.iter().zip(rows)
            .all(|(r, expected)| r.selector == 0 && exact(&r.properties, expected))
    };
    def.id == sid(GRAPH)
        && exact(&def.properties, &[("spawn",0,"idle"),("nav-blocker",0,"disable")])
        && exact(&idle.properties, &[("name",0,"idle"),("anim",0,"idle"),PHASE_RAND,("targetable",0,"true")])
        && t(idle, &[
            &[("state",0,"wait"),("event",0,FLY_AWAY)],
            &[("state",0,"wait"),("event",0,"attack")],
            &[("state",0,"done"),("task-complete?",1,"monitor-task"),("event",0,"always")],
            &[("state",0,"return-trip"),("task-active?",0,"temple-1-return-return-trip"),("event",0,"always")],
        ])
        && exact(&wait.properties,&[("name",0,"wait"),("anim",0,"idle-flap")])
        && t(wait,&[&[("state",0,"fly"),("event",0,"timer"),("time",0,"0.4")]])
        && exact(&fly.properties,&[
            ("name",0,"fly"),("anim",0,"fly"),PHASE_RAND,("collision",0,""),
            ("anim-fade-time",0,"0.1"),("follow-spline",1,"spline-name"),("spline-position",0,"0"),
            ("follow-spline-hermite",0,"off"),("follow-spline-speed",0,"15.0"),("follow-spline-acceleration",0,"20.0"),
        ])
        && t(fly,&[&[("state",0,"done"),("event",0,"follow-spline-point"),("spline-point",0,"1")]])
        && exact(&done.properties,&[("name",0,"done"),("anim",0,"idle"),("collision",0,""),("hidden",0,"true")])
        && t(done,&[])
        && exact(&returns.properties,&[("name",0,"return-trip"),("anim",0,"idle"),("hidden",0,"true"),("collision",0,"")])
        && t(returns,&[])
}

pub(crate) fn motions(pak: &Loaded, rig: &crate::skeleton::Skeleton) -> Result<[crate::anim::Clip; 3]> {
    let mut clips = Vec::with_capacity(3);
    for expected in ["idle","idle-flap","fly"] {
        let mut found = crate::anim::items(pak).filter(|(name,_)| *name == expected);
        let (name,at) = found.next().context("UC1 Temple authentic bat clip")?;
        ensure!(found.next().is_none() && crate::anim::controller_clip_binds(pak,at,rig)?,
            "UC1 Temple bat clip must bind the stock rig");
        let clip = crate::anim::decode(pak,at,name,rig.animated)?;
        ensure!(clip.unsupported.is_empty() && !clip.additive && clip.fps > 0. && clip.phase_frames > 0,
            "UC1 Temple unsupported bat motion");
        clips.push(clip);
    }
    clips.try_into().map_err(|_| anyhow::anyhow!("UC1 Temple expected three bat motions"))
}
