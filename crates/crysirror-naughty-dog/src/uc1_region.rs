// SPDX-License-Identifier: MPL-2.0
//! Retail UC1 REGION_TREE: package chain, not the UC2 grid.
//! 0x152620 takes the first word and follows node +0x28; it replaces each
//! inline DC00 at +0x14/+0x18/+0x1c with its relocated ScriptLambda root.
use std::collections::HashSet;
use anyhow::{ensure, Context, Result};
use glam::Vec3;
use crate::{dc::sid, mesh::Loaded, region::LoadRegion, ss::Property, trigger::{Region, Shape}};

pub(crate) struct RetailRegion {
    pub region: Region,
    pub callbacks: [Option<usize>; 3],
    pub levels: Option<LoadRegion>,
}

fn opt(p: &Loaded, at: usize) -> Result<Option<usize>> {
    if p.u32(at)? == 0 { return Ok(None); }
    Ok(Some(p.ptr(at)?))
}

fn string(p: &Loaded, at: usize) -> Result<&str> {
    let readable = p.data.get(at..).context("UC1 region string outside package")?;
    let end = readable.iter().take(512).position(|&b| b == 0).context("UC1 region string not terminated")?;
    Ok(std::str::from_utf8(&readable[..end])?)
}

fn vector(p: &Loaded, at: usize) -> Result<Vec3> {
    let v = Vec3::new(p.f32(at)?, p.f32(at + 4)?, p.f32(at + 8)?);
    ensure!(v.is_finite(), "nonfinite UC1 region vector");
    Ok(v)
}

fn shapes(p: &Loaded, at: usize) -> Result<Vec<Shape>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut node = opt(p, at)?;
    while let Some(a) = node {
        ensure!(seen.len() < 256 && seen.insert(a), "cyclic or oversized UC1 region piece chain");
        match p.u16(a + 0xc)? {
            0 => {
                // 0x152fb4..0x153050: |point-centre| <= radius + margin.
                let radius = p.f32(a + 0x1c)?;
                ensure!(radius.is_finite() && radius >= 0., "invalid UC1 sphere");
                out.push(Shape::Sphere(vector(p, a + 0x10)?, radius));
            }
            1 => {
                // 0x153188 multiplies the face index by 96. The third
                // row supplies n·point+d (0x1531b4..0x1532b8) and a
                // piece is rejected only when moving past the threshold.
                let count = usize::from(p.u16(a + 0xe)?);
                ensure!((1..=64).contains(&count), "invalid UC1 region face count");
                let faces = (0..count).map(|i| {
                    let at = a + 0x30 + i * 0x60;
                    let d = p.f32(at + 12)?;
                    ensure!(d.is_finite(), "nonfinite UC1 region plane");
                    Ok((vector(p, at)?, d))
                }).collect::<Result<_>>()?;
                out.push(Shape::Uc1Planes(faces));
            }
            // 0x152f90: other kinds are not used by the native point test.
            _ => (),
        }
        node = opt(p, a)?;
    }
    Ok(out)
}

pub(crate) fn regions(p: &Loaded, payload: usize) -> Result<Vec<RetailRegion>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut next = opt(p, payload)?;
    while let Some(at) = next {
        ensure!(seen.len() < 65536 && seen.insert(at), "cyclic or oversized UC1 region chain");
        let name = string(p, p.ptr(at)?)?.to_owned();
        let id = p.u32(at + 4)?;
        let flags = p.u32(at + 8)?;
        let shapes = shapes(p, at + 0x10)?;
        // Asset order is enter, exit, inside; the runtime indexing order
        // is enter, inside, exit (0x15b218, 0x15b204, 0x15b1d4).
        let callbacks = [opt(p, at + 0x14)?, opt(p, at + 0x1c)?, opt(p, at + 0x18)?];
        let count = p.u32(at + 0x20)? as usize;
        ensure!(count <= 256, "oversized UC1 region property table");
        let mut entries = Vec::new();
        let mut categories = Vec::new();
        let mut render_settings = None;
        let mut props = Vec::new();
        if count != 0 {
            let base = p.ptr(at + 0x24)?;
            for i in 0..count {
                let row = base + i * 12;
                let key = p.u32(row)?;
                let kind = p.u32(row + 4)?;
                let value = p.u32(row + 8)?;
                let name = if kind == 3 { Some(string(p, p.ptr(row + 8)?)?) } else { None };
                match (kind, name) {
                    (1, _) => props.push((key, Property::Sid(value))),
                    (2, _) => props.push((key, Property::Float(f32::from_bits(value)))),
                    (3, Some(s)) => props.push((key, Property::Sid(sid(s)))),
                    _ => (),
                }
                if key == sid("apply-to") {
                    if let Some(category) = name.map(sid).or_else(|| (kind == 1).then_some(value)) {
                        categories.push(category);
                    }
                } else if key == sid("render-settings") && kind == 1 {
                    render_settings = Some(value);
                } else if crate::region::level_key(key) && let Some(s) = name {
                    entries.push((key, s.to_owned()));
                }
            }
        }
        // Native level manager 0xdb7cc tests the shape; 0xdb7e0..0xdbaac
        // gates evaluation of the inside lambda's scheme on apply-to=camera.
        // No-display and display use separate result arrays.
        let levels = (!entries.is_empty()).then(|| LoadRegion {
            name: name.clone(),
            scheme: categories.contains(&sid("camera")).then_some(callbacks[1]).flatten(),
            entries,
        });
        out.push(RetailRegion {
            region: Region { name, id, flags: flags as u16, parent: None, categories, shapes,
                properties: props, render_settings, part_module: None,
                enter: None, inside: None, exit: None, state_script: None },
            callbacks, levels,
        });
        next = opt(p, at + 0x28)?;
    }
    Ok(out)
}

/// The only admitted mutable render-settings selector so far is the exact
/// Dive Boat inside lambda. 0x15bc58 runs it synchronously before accepting
/// the literal area record. It asks the native WaterMgr for unit 14, not a
/// reflection camera guessed from the deck or meshes.
pub(crate) fn dive_boat_render_program(
    dc: &mut crate::dc::Dc, pak: &Loaded, row: &RetailRegion,
) -> Result<Option<u32>> {
    let r = &row.region;
    if r.id != sid("dive-boat-reflection-1") || r.name != "dive-boat-reflection-1"
        || r.flags != 0 || !r.categories.is_empty() || r.shapes.is_empty()
        || r.render_settings != Some(sid("*dive-boat-og-level-01*"))
    {
        return Ok(None);
    }
    let Some(inside) = row.callbacks[1] else { return Ok(None); };
    let program = lambda(dc, pak, inside)?;
    let (statics, words) = crate::script::lambda_code(dc, program)?;
    Ok((words == [0x0c000000, 0x09000000, 0x15000000, 0x0c010e00, 0x0c020100,
            0x16400100, 0x16410200, 0x1c000002, 0]
        && dc.mem.u32(statics)? == sid("use-water-unit-for-reflection"))
        .then_some(program))
}

/// 0x15ba00 broad-phases at zero margin, runs the `camera` point
/// test, then accepts `render-settings` rows. Empty category admits
/// camera (0x152df4). Previously selected matching rows win over a new
/// match (0x15bbec). Don't invent an order if two new targets overlap.
pub(crate) fn render_candidate<'a>(
    rows: impl IntoIterator<Item = (&'a Region, Vec3)>,
    current: Option<u32>,
) -> Option<u32> {
    let mut choice = None;
    let mut ambiguous = false;
    for (region, at) in rows {
        if !region.categories.is_empty() && !region.categories.contains(&sid("camera")) {
            continue;
        }
        let Some(name) = region.render_settings else { continue };
        if !region.contains_local(at) { continue; }
        if Some(name) == current { return current; }
        ambiguous |= choice.is_some_and(|old| old != name);
        choice = Some(name);
    }
    if ambiguous { None } else { choice }
}

/// The optional camera-duration tag at 0x15ba24/0x15baa4 is tested
/// independently with a 0.1 m margin. 0x5015b8 defaults it to 2.5 s.
pub(crate) fn render_blend_seconds<'a>(
    rows: impl IntoIterator<Item = (&'a Region, Vec3)>,
) -> f32 {
    let mut duration = None;
    for (region, at) in rows {
        if region.flags & 1 != 0
            || (!region.categories.is_empty() && !region.categories.contains(&sid("camera")))
        { continue; }
        // Check the rare property before testing a region's geometry.
        let value = region.properties.iter().find_map(|(key, value)| match value {
            Property::Float(seconds) if *key == 0x93ec_4f23 && seconds.is_finite() => Some(*seconds),
            _ => None,
        });
        if let Some(seconds) = value && region.shapes.iter().any(|shape| shape.contains_with_margin(at, 0.1)) {
            if duration.is_some_and(|old| old != seconds) { return 2.5; }
            duration = Some(seconds);
        }
    }
    duration.unwrap_or(2.5)
}

/// 2b5e48..2b5ec0 asks the loaded-region manager for the property
/// 0x5b2b3639 with the player category and zero margin. A matching
/// contained property blocks the whole input route before L1/L2.
pub(crate) const LOOK_EXCLUSION: u32 = 0x5b2b_3639;

pub(crate) fn excludes_player_look(region: &Region, local_player: Vec3) -> bool {
    // 15b4b8 and 15b58c reject disabled regions; 15b82c uses the
    // original containment test, then 15b88c..15b89c accepts the tag.
    // This admits unconditional rows only; the separate level-conditional
    // properties handled by 15b8a8 are not a substitute for this key.
    let unconditional = !region.properties.iter()
        .any(|(key, _)| matches!(*key, 0xe1a8_c886 | 0x3da6_4e6a));
    let applies = region.categories.contains(&sid("player"))
        || (region.categories.is_empty() && region.flags & 0x2 == 0);
    unconditional && applies && region.properties.iter().any(|(key, _)| *key == LOOK_EXCLUSION)
        && region.contains_local(local_player)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LookTarget { Process(u32), Locator(u32) }

/// 2b5a30..2b5c14 tests a process property before a locator property
/// with the same +0.1 margin. 15b8a8 resolves the chapter/subnode pair
/// and 51c130 requires its live Running record. This resolves only
/// unambiguous unconditional or exact two-SID conditional volumes;
/// it does not override the global or IGC process providers.
pub(crate) fn contextual_region_target<'a>(
    regions: impl Iterator<Item = (&'a Region, Vec3)> + Clone,
    task_running: impl Fn(u32, u32) -> bool,
) -> Option<LookTarget> {
    const CHAPTER: u32 = 0xe1a8_c886;
    const CHILD: u32 = 0x3da6_4e6a;
    for (key, process) in [(0x58e0_e6a8, true), (0x64f3_9a73, false)] {
        let candidates = regions.clone().filter_map(|(r, local)| {
            let applies = r.categories.contains(&sid("player"))
                || (r.categories.is_empty() && r.flags & 2 == 0);
            if !applies || r.flags & 1 != 0 || !r.shapes.iter().any(|shape| shape.contains_with_margin(local, 0.1)) {
                return None;
            }
            let get = |key| r.properties.iter().find(|(k, _)| *k == key).map(|(_, p)| p);
            let Some(Property::Sid(target)) = get(key) else { return None; };
            match (get(CHAPTER), get(CHILD)) {
                (None, None) => (),
                (Some(Property::Sid(chapter)), Some(Property::Sid(child))) if task_running(*chapter, *child) => (),
                _ => return None,
            }
            Some(*target)
        });
        let mut candidates = candidates;
        if let Some(first) = candidates.next() {
            // Without the retail level manager's cross-package ordering,
            // don't arbitrarily choose between overlapping different IDs.
            if candidates.any(|id| id != first) { return None; }
            return Some(if process { LookTarget::Process(first) } else { LookTarget::Locator(first) });
        }
    }
    None
}

/// Package fix-ups do not include the embedded DC00's internal offsets.
pub(crate) fn lambda(dc: &mut crate::dc::Dc, p: &Loaded, at: usize) -> Result<u32> {
    dc.uc1_region_lambda(p.data.get(at..).context("UC1 region lambda outside package")?)
}

/// Temple 0A uses two authored jump volumes. Each enter runs the retail
/// display *then* unhide calls; exit only hides, leaving the native timing
/// slot intact. Attest both complete scripts before admitting either edge.
pub(crate) fn temple_jump_callbacks(
    dc: &mut crate::dc::Dc, p: &Loaded, row: &RetailRegion,
) -> Result<[Option<u32>; 3]> {
    let region = &row.region;
    let message = match region.name.as_str() {
        "hint-x-jump-3" => sid("hint-x-jump-temple-1"),
        "hint-x-jump-4" => sid("hint-x-jump-temple"),
        _ => return Ok([None; 3]),
    };
    if region.id != sid(&region.name) || region.flags != 0 || !region.categories.is_empty()
        || !region.properties.is_empty() || region.shapes.is_empty()
    {
        return Ok([None; 3]);
    }
    let [Some(enter), None, Some(exit)] = row.callbacks else { return Ok([None; 3]); };
    let enter = lambda(dc, p, enter)?;
    let exit = lambda(dc, p, exit)?;
    const CALL: [u32; 7] = [0x0c000000, 0x09000000, 0x15000000, 0x0c010100,
        0x09010100, 0x16400100, 0x1c000001];
    let (enter_data, enter_words) = crate::script::lambda_code(dc, enter)?;
    let (exit_data, exit_words) = crate::script::lambda_code(dc, exit)?;
    if enter_words.len() != 15 || exit_words.len() != 8
        || enter_words[..7] != CALL || enter_words[7] != 0x0c000200
        || enter_words[8..14] != CALL[1..] || enter_words[14] != 0
        || exit_words[..7] != CALL || exit_words[7] != 0
        || dc.mem.u32(enter_data)? != sid("display-message-id")
        || dc.mem.u32(enter_data + 4)? != message
        || dc.mem.u32(enter_data + 8)? != sid("unhide-message-id")
        || dc.mem.u32(exit_data)? != sid("hide-message-id")
        || dc.mem.u32(exit_data + 4)? != message
    {
        return Ok([None; 3]);
    }
    Ok([Some(enter), None, Some(exit)])
}

/// Retail Temple 0B asks for its climb tutorial on retained contact,
/// not on initial enter. The original Message owns the active-task gate.
pub(crate) fn temple_climb_callback(
    dc: &mut crate::dc::Dc, p: &Loaded, row: &RetailRegion,
) -> Result<Option<u32>> {
    let r = &row.region;
    if !matches!(r.name.as_str(), "hint-climb-ledge-2" | "regionshape-461")
        || r.id != sid(&r.name) || r.flags != 0 || !r.categories.is_empty()
        || !r.properties.is_empty() || r.shapes.is_empty()
    {
        return Ok(None);
    }
    let [None, Some(inside), None] = row.callbacks else { return Ok(None); };
    let callback = lambda(dc, p, inside)?;
    let (statics, words) = crate::script::lambda_code(dc, callback)?;
    if words != [0x0c000000, 0x09000000, 0x15000000, 0x0c010100, 0x09010100,
            0x16400100, 0x1c000001, 0] || dc.mem.u32(statics)? != sid("display-message-id")
        || dc.mem.u32(statics + 4)? != crate::hud::UC1_TEMPLE_CLIMB_HINT
    {
        return Ok(None);
    }
    Ok(Some(callback))
}

/// Stock A-1 and Temple 0A contacts disable swimming on enter and
/// enable it on exit. Both use the exact zero-argument player natives;
/// unrelated legacy region lambdas do not acquire this receiver.
pub(crate) fn stock_swim_callbacks(
    dc: &mut crate::dc::Dc, p: &Loaded, row: &RetailRegion,
) -> Result<[Option<u32>; 3]> {
    let r = &row.region;
    let stock=match r.name.as_str() {
        "waterfall-no-swim-1"=>r.shapes.len()==2,
        // Temple-0a-Ingame +0xf330: one six-plane piece and the
        // original callback pair, unlike the two-piece A-1 contact.
        "no-swim-1"=>matches!(r.shapes.as_slice(),[Shape::Uc1Planes(planes)] if planes.len()==6)
            && r.properties==[(0x5b2b_3639,Property::Sid(1))]
            && row.callbacks==[Some(0x12280),None,Some(0x122e0)],
        _=>false,
    };
    if !stock || r.id!=sid(&r.name) || r.flags!=0 || !r.categories.is_empty() {
        return Ok([None;3]);
    }
    let [Some(enter), None, Some(exit)] = row.callbacks else { return Ok([None; 3]); };
    let enter = lambda(dc, p, enter)?;
    let exit = lambda(dc, p, exit)?;
    let expected = [0x0c00_0000, 0x0900_0000, 0x1500_0000, 0x1c00_0000, 0x0000_0000];
    for (code, native) in [(enter, "swim-disable"), (exit, "swim-enable")] {
        let (statics, words) = crate::script::lambda_code(dc, code)?;
        if words != expected || dc.mem.u32(statics)? != sid(native) {
            return Ok([None; 3]);
        }
    }
    Ok([Some(enter), None, Some(exit)])
}

/// The original Jungle A-0 -> A-1 foreground handoff, authored in
/// the streamed A-1 level. The region calls region.bin's own
/// task-complete-if-active! lambda with the two raw task IDs.
pub(crate) fn jungle_intro_handoff(
    dc: &mut crate::dc::Dc, p: &Loaded, row: &RetailRegion,
) -> Result<Option<u32>> {
    let r = &row.region;
    if r.name != "player-start-3" || r.id != sid("player-start-3") || r.flags != 0
        || !r.categories.is_empty() || r.shapes.is_empty() {
        return Ok(None);
    }
    let [Some(at), None, None] = row.callbacks else { return Ok(None) };
    let callback = lambda(dc, p, at)?;
    let (statics, words) = crate::script::lambda_code(dc, callback)?;
    if words != [0x0c000000, 0x09000000, 0x15000000, 0x0c010100,
        0x09010100, 0x0c020200, 0x09020200, 0x16400100,
        0x16410200, 0x1b000002, 0] {
        return Ok(None);
    }
    let args = [sid("task-complete-if-active!"), sid("jungle-a-0"), sid("introduction")];
    for (i, expected) in args.into_iter().enumerate() {
        if dc.mem.u32(statics + i as u32 * 4)? != expected { return Ok(None); }
    }
    Ok(Some(callback))
}

/// Temple Found finishes from a later *player* region in Temple 1.
/// The visually adjacent Temple 0B volume uses a different raw child ID.
pub(crate) fn amazon_temple_found_handoff(dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion)->Result<Option<u32>>{
    let r=&row.region;
    if r.name!="temple-found-complete-2" || r.id!=sid(&r.name) || r.flags!=0
        || !r.categories.is_empty() || !r.properties.is_empty()
        || !matches!(r.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6)
        || row.callbacks!=[Some(0xd280),None,None]
    {return Ok(None);}
    let callback=lambda(dc,p,0xd280)?;
    let (args,words)=crate::script::lambda_code(dc,callback)?;
    if words!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x0c020200,
        0x09020200,0x16400100,0x16410200,0x1b000002,0]
    {return Ok(None);}
    for (i,id) in ["task-complete-if-active!","temple-0","temple-found"].map(sid).into_iter().enumerate(){
        if dc.mem.u32(args+4*i as u32)?!=id{return Ok(None)}
    }
    Ok(Some(callback))
}

/// Attest the original World-0 Amazon approach, interior and next
/// passage camera regions. The actual guest predicate runs
/// at contact time; cache-list entries never imply display.
#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) enum AmazonLevelSelector { Approach, Inside, Passage, CalendarRoom, CalendarHall, CalendarMask }

impl AmazonLevelSelector {
    pub(crate) fn select(self,rt:&crate::ss::Runtime)->Result<u32>{
        // region.bin +0x31c -> task-defines.bin +0x58 reads the
        // raw UC1 subnode+0x20 status pointer and tests value 2. Our
        // Graph builds a relocated shadow record at +0x1c and maps
        // Complete to 3, so that raw guest load is not interoperable.
        // Read the equivalent live graph status through its typed key.
        let (task,done)=match self{
            Self::Approach=>("temple-0-amazon-entrance",2),
            Self::Inside=>("temple-0-break-entrance",0),
            Self::Passage=>("uboat-2-uboat-end",2),
            Self::CalendarHall if rt.inner.tasks.uc1_named_task_complete(&rt.dc,"temple-1-return-calendar-room")?=>return Ok(3),
            Self::CalendarRoom|Self::CalendarHall|Self::CalendarMask=>("uboat-0-return-ambush-movie",2),
        };
        Ok(if rt.inner.tasks.uc1_named_task_complete(&rt.dc,task)? {done}else{1})
    }
}

pub(crate) fn amazon_streaming_contact(
    dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion,
)->Result<Option<AmazonLevelSelector>>{
    use AmazonLevelSelector::{Approach,Inside,Passage,CalendarRoom,CalendarHall,CalendarMask};
    const TEMPLE_FORWARD:&[&str]=&["temple-1","temple-2","sky-temple"];
    const TEMPLE_RETURN:&[&str]=&["temple-1-return","temple-2-return","sky-temple"];
    const JUNGLE_MASK:&[&str]=&["jungle-a-0","sky-jungle"];
    let (extra_hidden,authored_offset):(&[&[&str]],Option<usize>)=match row.region.name.as_str(){
        "level-load-71"=>(&[],Some(0xbe50)),
        "level-load-13"=>(&[&[],&[],JUNGLE_MASK],Some(0x9160)),
        "no-display-5"=>(&[&["uboat-broken-bg","temple-2","temple-2-return"],
                           &["uboat-intact","temple-2","temple-2-return"]],Some(0x7a60)),
        _=>(&[],None),
    };
    let region=&row.region;
    let (node,test,then,pieces,choice,schemes):(_,_,_,_,_,&[&[&str]])=match region.name.as_str() {
        "level-load-15"=>("temple-0","amazon-entrance",2,1,Approach,&[&["temple-0a","sky-temple"],&["temple-0a","temple-0b","sky-temple"]]),
        "level-load-11"=>("temple-0","break-entrance",0,3,Inside,&[&["temple-0a","temple-0b","sky-temple"],&[]]),
        "level-load-12"=>("uboat-2","uboat-end",2,1,Passage,&[&["temple-0b","temple-1","sky-temple"],
            &["temple-0b","temple-1-return","sky-temple","jungle-a-0","sky-jungle"]]),
        "level-load-71"=>("uboat-0-return","ambush-movie",2,1,CalendarRoom,&[TEMPLE_FORWARD,TEMPLE_RETURN]),
        "level-load-13"=>("uboat-0-return","ambush-movie",2,1,CalendarHall,&[TEMPLE_FORWARD,TEMPLE_RETURN,
            &["temple-0b","temple-1-return","sky-temple","jungle-a-0","sky-jungle"]]),
        "no-display-5"=>("uboat-0-return","ambush-movie",2,3,CalendarMask,&[&[],&[]]),
        _=>return Ok(None),
    };
    if region.id!=sid(&region.name) || region.flags!=0 || region.categories.as_slice()!=[sid("camera")]
        || region.shapes.len()!=pieces
        || !region.shapes.iter().all(|shape|matches!(shape,Shape::Uc1Planes(faces) if faces.len()==6))
    {return Ok(None);}
    let (Some(levels),[None,Some(inside),None])=(&row.levels,row.callbacks) else{return Ok(None)};
    if levels.scheme!=Some(inside) || authored_offset.is_some_and(|at|at!=inside){return Ok(None);}
    for (i,names) in schemes.iter().enumerate(){
        let (shown,hidden)=crate::region::levels(levels,i as u32+1);
        let hidden_names=extra_hidden.get(i).copied().unwrap_or_default();
        if hidden.iter().map(String::as_str).ne(hidden_names.iter().copied())
            || shown.iter().map(String::as_str).ne(names.iter().copied()){
            return Ok(None);
        }
    }
    let callback=lambda(dc,p,inside)?;
    let (args,words)=crate::script::lambda_code(dc,callback)?;
    let common=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x0c020200,
        0x09020200,0x16400100,0x16410200,0x1b000002];
    if !words.starts_with(&common){return Ok(None);}
    let condition=if choice==CalendarHall{
        if words[common.len()..]!=[0x2f0d0000,0x0c000300,0x2d1e0000,0x0c000000,0x09000000,0x15000000,
            0x0c010300,0x09010100,0x0c020400,0x09020200,0x16400100,0x16410200,0x1b000002,0x2f1a0000,
            0x0c000200,0x2d1e0000,0x0c00ffff,0x2f1e0000,0x0c000100,0x2d1e0000,0] {return Ok(None);}
        vec!["task-complete?","temple-1-return","calendar-room",node,test]
    }else{
        if words[common.len()..]!=[0x2f0d0000,0x0c000000|(then<<8),
            0x2d110000,0x0c00ffff,0x2f110000,0x0c000100,0x2d110000,0] {return Ok(None);}
        vec!["task-complete?",node,test]
    };
    for (i,id) in condition.into_iter().map(sid).enumerate(){
        if dc.mem.u32(args+i as u32*4)?!=id{return Ok(None);}
    }
    Ok(stock_level_task_wrapper(dc)?.then_some(choice))
}

fn stock_level_task_wrapper(dc: &crate::dc::Dc) -> Result<bool> {
    let Some(region_module)=dc.module(sid("region")) else{return Ok(false)};
    let Some((_,wrapper))=region_module.entries.iter().find(|(id,_)|*id==sid("task-complete?")) else{return Ok(false)};
    let (args,wrapper)=crate::script::lambda_code(dc,*wrapper)?;
    Ok(wrapper==[0x16004000,0x16014100,0x0c020000,0x09020200,0x15020200,0x16030000,
        0x16040100,0x16400300,0x16410400,0x1c020202,0x18030200,0x2f130300,0x0c030100,
        0x09030300,0x15030300,0x18040200,0x16400400,0x1b030301,0x2d130000,0x00020300]
        && dc.mem.u32(args)?==sid("task-find") && dc.mem.u32(args+4)?==sid("task-subnode-complete?"))
}

/// Mounted world-1 camera entry regions for the first Jungle areas.
/// A cache declaration on its own neither selects a scheme nor owns display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JungleLoad { Intro, Approach, EncounterOneApproach }

impl JungleLoad {
    pub(crate) fn select(self, rt: &crate::ss::Runtime) -> Result<u32> {
        Ok(match self {
            Self::Intro if rt.inner.tasks.uc1_named_task_complete(&rt.dc,"jungle-a-0-pre-start")? => 2,
            Self::Intro | Self::Approach | Self::EncounterOneApproach => 1,
        })
    }
}

pub(crate) fn jungle_load_contact(
    dc: &mut crate::dc::Dc, package: &str, p: &Loaded, row: &RetailRegion,
) -> Result<Option<JungleLoad>> {
    if !dc.uc1 || package!="world-1-ingame" {return Ok(None);}
    let r=&row.region;
    if r.id!=sid(&r.name) || r.flags!=0 || r.categories.as_slice()!=[sid("camera")]
        || !r.shapes.iter().all(|shape|matches!(shape,Shape::Uc1Planes(faces) if faces.len()==6))
    {return Ok(None);}
    let Some(levels)=&row.levels else{return Ok(None)};
    let (choice,schemes):(JungleLoad,&[&[&str]])=match (r.name.as_str(),r.shapes.len(),row.callbacks) {
        ("level-load-17",1,[None,Some(0x22a70),None]) if levels.scheme==Some(0x22a70) => {
            (JungleLoad::Intro,&[&["jungle-a-0","sky-jungle"],&["jungle-a-0","jungle-a-1","sky-jungle"]])
        }
        ("level-load-1",2,[None,None,None]) if levels.scheme.is_none() => {
            (JungleLoad::Approach,&[&["jungle-a-1","sky-jungle","jungle-a-0"]])
        }
        ("level-load-3",2,[None,None,None]) if levels.scheme.is_none() => {
            (JungleLoad::EncounterOneApproach,&[&["jungle-a-0","jungle-a-1","jungle-a-2","sky-jungle"]])
        }
        _=>return Ok(None),
    };
    if levels.entries.len()!=schemes.iter().map(|s|s.len()).sum::<usize>() {return Ok(None);}
    for (i,names) in schemes.iter().enumerate() {
        let (shown,hidden)=crate::region::levels(levels,i as u32+1);
        if !hidden.is_empty() || shown.iter().map(String::as_str).ne(names.iter().copied()) {return Ok(None);}
    }
    if choice==JungleLoad::Intro {
        let callback=lambda(dc,p,0x22a70)?;
        let (args,code)=crate::script::lambda_code(dc,callback)?;
        if code!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x0c020200,
            0x09020200,0x16400100,0x16410200,0x1b000002,0x2f0d0000,0x0c000200,
            0x2d110000,0x0c00ffff,0x2f110000,0x0c000100,0x2d110000,0]
            || dc.mem.u32(args)?!=sid("task-complete?") || dc.mem.u32(args+4)?!=sid("jungle-a-0")
            || dc.mem.u32(args+8)?!=sid("pre-start") || !stock_level_task_wrapper(dc)?
        {return Ok(None);}
    }
    Ok(Some(choice))
}

/// The 03a and 03c approach walk volumes retain the player's input
/// ownership. Enter walks only in the respective active foreground
/// task; exit restores run. Both send the original unit speed factor.
pub(crate) fn amazon_movie_walk_contact(
    dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion,
)->Result<[Option<u32>;3]>{
    let region=&row.region;
    let none=[None;3];
    let [Some(enter),None,Some(exit)]=row.callbacks else{return Ok(none)};
    let (node,task)=match region.name.as_str(){
        "walk-before-movie-1"=>("temple-0","amazon-intro"),
        "regionshape-1298" if matches!((enter,exit),(0xd880,0xd930)|(0xd410,0xd4c0))
            && matches!(region.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6)
            =>("temple-1","temple-intro"),
        _=>return Ok(none),
    };
    if region.id!=sid(&region.name) || region.flags!=0
        || !region.categories.is_empty() || !region.properties.is_empty() || region.shapes.is_empty()
    {return Ok(none);}
    let enter=lambda(dc,p,enter)?;
    let exit=lambda(dc,p,exit)?;
    let (entry,words)=crate::script::lambda_code(dc,enter)?;
    if words!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x0c020200,
        0x09020200,0x16400100,0x16410200,0x1b000002,0x2f160000,0x0c000300,0x09000000,
        0x15000000,0x0c010400,0x09010100,0x0c020500,0x0a020200,0x16400100,0x16410200,
        0x1c000002,0x2d160000,0]
    {return Ok(none);}
    let (leave,words)=crate::script::lambda_code(dc,exit)?;
    if words!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x0c020200,
        0x0a020200,0x16400100,0x16410200,0x1c000002,0]
    {return Ok(none);}
    let unit=1f32.to_bits();
    let enter_args=[sid("task-active?"),sid(node),sid(task),sid("set-walk-mode"),sid("walk"),unit];
    let exit_args=[sid("set-walk-mode"),sid("run"),unit];
    for (offset,table) in [(entry,enter_args.as_slice()),(leave,exit_args.as_slice())]{
        for (i,&id) in table.iter().enumerate(){
            if dc.mem.u32(offset+i as u32*4)?!=id{return Ok(none);}
        }
    }
    Ok([Some(enter),None,Some(exit)])
}

/// These two authored movies each own a separate player enter volume,
/// not an automatic successor when the previous IGC or load finishes.
pub(crate) fn amazon_movie_contact(
    dc:&mut crate::dc::Dc, p:&Loaded, row:&RetailRegion,
)->Result<Option<u32>>{
    let region=&row.region;
    let (node,task,enter)=match region.name.as_str(){
        "03a-amazon-intro-1"=>("temple-0","amazon-intro",0x132b0),
        "cutscene-03c-temple-entrance-1"=>("temple-1","temple-intro",0x1cd80),
        _=>return Ok(None),
    };
    if region.id!=sid(&region.name) || region.flags!=0
        || !region.categories.is_empty() || !region.properties.is_empty()
        || !matches!(region.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6)
        || row.callbacks!=[Some(enter),None,None]
    {return Ok(None);}
    let callback=lambda(dc,p,enter)?;
    let (args,words)=crate::script::lambda_code(dc,callback)?;
    if words!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x0c020200,
        0x09020200,0x16400100,0x16410200,0x1b000002,0x2f160000,0x0c000300,0x09000000,
        0x15000000,0x0c010100,0x09010100,0x0c020200,0x09020200,0x16400100,
        0x16410200,0x1b000002,0x2d160000,0]
    {return Ok(None);}
    for (i,id) in ["task-active?",node,task,"task-complete!"].map(sid).into_iter().enumerate(){
        if dc.mem.u32(args+i as u32*4)?!=id{return Ok(None);}
    }
    Ok(Some(callback))
}

/// Temple 0B's separate statue-contact IGC. Do not run its callbacks
/// through the generic region cache: the original cue locks that exit
/// after its input signal, until its own animation receives completion.
pub(crate) fn amazon_statue_contact(dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion)->Result<bool>{
    let r=&row.region;
    if r.name!="temple-entrance-expose-3" || r.id!=sid(&r.name)
        || r.flags!=0 || !r.categories.is_empty() || !r.properties.is_empty()
        || !matches!(r.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6)
        || row.callbacks!=[Some(0x135c0),None,Some(0x13630)]
    {return Ok(false);}
    for (raw,name) in [(0x135c0,"igc-activate"),(0x13630,"igc-deactivate")] {
        let callback=lambda(dc,p,raw)?;
        let (args,words)=crate::script::lambda_code(dc,callback)?;
        if words!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,
            0x16400100,0x1c000001,0] || dc.mem.u32(args)?!=sid(name)
            || dc.mem.u32(args+4)?!=crate::uc1_amazon_intro::STATUE_CUE
        {return Ok(false);}
    }
    Ok(true)
}

/// The real Temple 0B jump-edge volume owns a fixed camera request.
/// Other nearby authored camera rows can be attached to shape-kind 2
/// crossing tests or use unsupported follow/pivot modes; do not alias them.
pub(crate) fn amazon_jump_edge_camera(dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion)->Result<[Option<u32>;3]>{
    let empty=[None;3];
    let r=&row.region;
    if r.name!="cam_temple0b_jumpedge-2" || r.id!=sid(&r.name) || r.flags!=0
        || !r.categories.is_empty() || !r.properties.is_empty()
        || !matches!(r.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6)
        || row.callbacks!=[Some(0x114a0),None,Some(0x11560)]
    {return Ok(empty);}
    let enter=lambda(dc,p,0x114a0)?;
    let exit=lambda(dc,p,0x11560)?;
    let (on,v)=crate::script::lambda_code(dc,enter)?;
    if v!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x0b010100,0x0c020200,
        0x0b020200,0x0c030300,0x0a030300,0x0c040a00,0x16400100,0x16410200,0x16420300,
        0x16430400,0x1c000004,0]
    {return Ok(empty);}
    let (off,v)=crate::script::lambda_code(dc,exit)?;
    if v!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x0b010100,0x16400100,0x1c000001,0]
        || dc.mem.u32(on)?!=sid("camera-enable") || dc.mem.u32(off)?!=sid("camera-disable")
        || dc.mem.cstr(dc.mem.u32(on+4)?)?!="cam_temple0b_jumpedge-1"
        || dc.mem.cstr(dc.mem.u32(off+4)?)?!="cam_temple0b_jumpedge-1"
        || dc.mem.cstr(dc.mem.u32(on+8)?)?!="fixed" || dc.mem.f32(on+12)?!=3.
    {return Ok(empty);}
    Ok([Some(enter),None,Some(exit)])
}

/// The stock fallback trigger requests the fast crumble path only.
pub(crate) fn amazon_crumble_entry(dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion)->Result<Option<u32>>{
    let r=&row.region;
    if r.name!="just-in-case-1" || r.id!=sid(&r.name) || r.flags!=0
        || !r.categories.is_empty() || !r.properties.is_empty()
        || !matches!(r.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6)
        || row.callbacks!=[Some(0xe040),None,None]
    {return Ok(None);}
    let entry=lambda(dc,p,0xe040)?;
    let (args,ops)=crate::script::lambda_code(dc,entry)?;
    if ops!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x0b010100,0x0c020200,
        0x0b020200,0x16400100,0x16410200,0x1c000002,0]
        || dc.mem.u32(args)?!=sid("send-event")
        || dc.mem.cstr(dc.mem.u32(args+4)?)?!="crumble"
        || dc.mem.cstr(dc.mem.u32(args+8)?)?!=crate::uc1_state_object::TEMPLE_CRUMBLE_SPAWNER
    {return Ok(None);}
    Ok(Some(entry))
}

/// Initial rubble inspection uses a player region separate from the
/// statue and all of the later patrol-replacement contacts.
pub(crate) fn amazon_rubble_walk_contact(dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion)->Result<bool>{
    let r=&row.region;
    if r.name!="igc-find-temple-1" || r.id!=sid(&r.name) || r.flags!=0
        || !r.categories.is_empty() || !r.properties.is_empty()
        || !matches!(r.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6)
        || row.callbacks!=[Some(0x7c10),None,None]
    {return Ok(false);}
    let callback=lambda(dc,p,0x7c10)?;
    let (statics,code)=crate::script::lambda_code(dc,callback)?;
    Ok(code==[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,
        0x16400100,0x1c000001,0] && dc.mem.u32(statics)?==sid("igc-activate")
        && dc.mem.u32(statics+4)?==sid(crate::uc1_amazon_intro::RUBBLE_WALK_CUE))
}

/// This separately-authored crossing replaces the rubble patrol through
/// the stock lookout's top-level deactivations, not through proximity.
pub(crate) fn amazon_rubble_lookout_contact(dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion)->Result<bool>{
    let r=&row.region;
    if r.name!="igc-rubble-lookout-1" || r.id!=sid(&r.name) || r.flags!=0
        || !r.categories.is_empty() || !r.properties.is_empty()
        || !matches!(r.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6)
        || row.callbacks!=[Some(0xfe20),None,None]
    {return Ok(false);}
    let callback=lambda(dc,p,0xfe20)?;
    let (statics,code)=crate::script::lambda_code(dc,callback)?;
    Ok(code==[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,
        0x16400100,0x1c000001,0] && dc.mem.u32(statics)?==sid("igc-activate")
        && dc.mem.u32(statics+4)?==sid(crate::uc1_amazon_intro::RUBBLE_LOOKOUT))
}

/// A separate player contact activates the crumble camera. The outgoing
/// signal belongs to that same current cue, not to the geometry contact.
pub(crate) fn amazon_crumble_camera_contact(dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion)->Result<Option<u32>>{
    let r=&row.region;
    if r.name!="regionshape-548" || r.id!=sid(&r.name) || r.flags!=0
        || !r.categories.is_empty() || !r.properties.is_empty()
        || !matches!(r.shapes.as_slice(),[Shape::Uc1Planes(a), Shape::Uc1Planes(b)] if a.len()==6 && b.len()==6)
        || row.callbacks!=[Some(0x12be0),None,Some(0x12c70)]
    {return Ok(None);}
    let enter=lambda(dc,p,0x12be0)?;
    let exit=lambda(dc,p,0x12c70)?;
    let (on,ops)=crate::script::lambda_code(dc,enter)?;
    if ops!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x16400100,
        0x1c000001,0x0c000200,0x09000000,0x15000000,0x0c010300,0x09010100,0x16400100,0x1c000001,0]
        || dc.mem.u32(on)?!=sid("igc-activate") || dc.mem.u32(on+4)?!=sid("crumble-block")
        || dc.mem.u32(on+8)?!=sid("kill-message-id") || dc.mem.u32(on+12)?!=0x7ba95e50
    {return Ok(None);}
    let (off,ops)=crate::script::lambda_code(dc,exit)?;
    if ops!=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x0b010100,0x0c020000,0x0c030200,
        0x09030300,0x16400100,0x16410200,0x16420300,0x1c000003,0]
        || dc.mem.u32(off)?!=sid("igc-signal") || dc.mem.u32(off+8)?!=sid("crumble-block")
        || dc.mem.cstr(dc.mem.u32(off+4)?)?!="exited-region"
    {return Ok(None);}
    // A Ctx does not own this IGC instance. The caller will route only
    // the corresponding camera activation and verified hint retirement.
    Ok(Some(dc.mem.u32(on+12)?))
}

/// Both authored gate contact callbacks, validated together. The cue
/// owner must be installed before these may be put in the contact loop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct GateContact {
    pub enter: u32,
    pub exit: u32,
}

pub(crate) fn jungle_gate_contact(
    dc: &mut crate::dc::Dc, p: &Loaded, row: &RetailRegion,
) -> Result<Option<GateContact>> {
    let r = &row.region;
    if r.name != "gate-kick-2" || r.id != sid("gate-kick-2") || r.flags != 0
        || !r.categories.is_empty() || !r.properties.is_empty() || r.shapes.is_empty() {
        return Ok(None);
    }
    let [Some(enter), None, Some(exit)] = row.callbacks else { return Ok(None) };
    let mut result = [0; 2];
    for (slot, (at, native)) in [(enter, "igc-activate"), (exit, "igc-deactivate")].into_iter().enumerate() {
        let address = lambda(dc, p, at)?;
        let (statics, words) = crate::script::lambda_code(dc, address)?;
        if words != [0x0c000000, 0x09000000, 0x15000000, 0x0c010100,
            0x09010100, 0x16400100, 0x1c000001, 0]
            || dc.mem.u32(statics)? != sid(native)
            || dc.mem.u32(statics + 4)? != sid("jungle-a-0-gate-kick-fail") {
            return Ok(None);
        }
        result[slot] = address;
    }
    Ok(Some(GateContact { enter: result[0], exit: result[1] }))
}

type AtomCall = (u32, u32, &'static str, &'static str);
/// The context-independent literal atom writes of the first Jungle A-1
/// encounter and its early hint contacts. Other rows may read actor
/// state, use RegionContext, or post unrelated AI events.
pub(crate) fn jungle_ai_callbacks(
    dc: &mut crate::dc::Dc, p: &Loaded, row: &RetailRegion,
) -> Result<[Option<u32>; 3]> {
    let r = &row.region;
    let bindings: [&[AtomCall]; 3] = match r.name.as_str() {
        "spawn_pirate47_48-1" => [&[], &[], &[(2, 3, "spawn_pirate47_48", "true")]],
        "hint-take-cover-1" => [&[(2, 3, "ja1-message-02", "true")], &[], &[]],
        "trg-ja1-message03-2" => [
            &[(2, 3, "ja1-message-03", "true"), (4, 5, "ja1-message-02a", "false")],
            &[],
            &[(2, 3, "ja1-message-03", "false"), (4, 3, "ja1-message-03a", "false")],
        ],
        "npc150-4" => [
            &[(2, 3, "player_in_npc150-2", "true"), (4, 3, "ja1-message-05", "true")],
            &[],
            &[(2, 3, "ja1-message-05", "false"), (4, 3, "ja1-message-05a", "false")],
        ],
        _ => return Ok([None; 3]),
    };
    if r.id != sid(&r.name) || r.flags != 0 || !r.categories.is_empty() || r.shapes.is_empty() {
        return Ok([None; 3]);
    }
    let mut callbacks = [None; 3];
    for (edge, calls) in bindings.into_iter().enumerate() {
        let Some(at) = row.callbacks[edge].filter(|_| !calls.is_empty()) else { continue };
        let lambda = lambda(dc, p, at)?;
        let (statics, words) = crate::script::lambda_code(dc, lambda)?;
        let mut expected = Vec::with_capacity(13 * calls.len() + 1);
        for &(key, value, _, _) in calls {
            expected.extend([0x0c000000, 0x09000000, 0x15000000, 0x0c010100,
                0x0b010100, 0x0c020000 | (key << 8), 0x0b020200,
                0x0c030000 | (value << 8), 0x0b030300,
                0x16400100, 0x16410200, 0x16420300, 0x1c000003]);
        }
        expected.push(0);
        if words != expected || dc.mem.u32(statics)? != sid("send-ai-event")
            || dc.mem.cstr(dc.mem.u32(statics + 4)?)? != "set_atom" {
            continue;
        }
        let mut operands_match = true;
        for &(key_slot, value_slot, key, value) in calls {
            operands_match &= dc.mem.cstr(dc.mem.u32(statics + 4 * key_slot)?)? == key
                && dc.mem.cstr(dc.mem.u32(statics + 4 * value_slot)?)? == value;
        }
        if operands_match { callbacks[edge] = Some(lambda); }
    }
    Ok(callbacks)
}

/// Retail forward Temple 1 main floor contact. It replaces explicit
/// earlier room/pillar requests in order; this is not a global Follow2
/// choice. The original checkpoint is inside one of its three pieces.
pub(crate) fn temple_main_floor_follow(dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion)->Result<Option<u32>>{
    let r=&row.region;
    if r.name!="cam_temple1_mainfloor-2" || r.id!=sid(&r.name) || r.flags!=0 || !r.categories.is_empty()
        || r.shapes.len()!=3 || !r.shapes.iter().all(|s|matches!(s,Shape::Uc1Planes(faces) if faces.len()==6))
        || !r.properties.is_empty() || row.callbacks!=[Some(0x1a070),None,None]
    {return Ok(None)}
    let at=lambda(dc,p,0x1a070)?;
    let (args,ops)=crate::script::lambda_code(dc,at)?;
    let mut authored=vec![0x0c000000,0x09000000,0x15000000,0x0c010100,0x0b010100,
        0x0c020200,0x0b020200,0x0c030300,0x0a030300,0x0c040a00,0x16400100,
        0x16410200,0x16420300,0x16430400,0x1c000004];
    for i in 5..=8 { authored.extend([0x0c000400,0x09000000,0x15000000,0x0c010000|(i <<8),
        0x0b010100,0x16400100,0x1c000001]); }
    authored.push(0);
    if ops!=authored || dc.mem.u32(args)?!=sid("camera-enable")
        || dc.mem.cstr(dc.mem.u32(args+4)?)?!="cam_temple1_mainfloor-1"
        || dc.mem.cstr(dc.mem.u32(args+8)?)?!="follow"
        || dc.mem.u32(args+12)?!=2f32.to_bits() || dc.mem.u32(args+16)?!=sid("camera-disable")
    {return Ok(None)}
    for (i,name) in ["cam_temple1_entrance-1","cam_temple1_entrance-3","cam_temple1_pillar-1","cam_temple1_roomentrance-5"].into_iter().enumerate(){
        if dc.mem.cstr(dc.mem.u32(args+20+4*i as u32)?)?!=name{return Ok(None)}
    }
    Ok(Some(at))
}

/// Only two stock Jungle camera contacts currently reach the original
/// request owner. A program row alone is not a live volume (the older
/// pre-cover type-2 piece is skipped by the retail point predicate).
pub(crate) fn jungle_camera_callbacks(
    dc: &mut crate::dc::Dc, p: &Loaded, row: &RetailRegion,
) -> Result<[Option<u32>; 3]> {
    let r = &row.region;
    if r.id != sid(&r.name) || r.flags != 0 || !r.categories.is_empty() || r.shapes.is_empty() {
        return Ok([None; 3]);
    }
    match (r.name.as_str(), row.callbacks) {
        ("cam_junglea1_waterfall-3", [Some(enter), None, Some(exit)]) => {
            let enter = lambda(dc, p, enter)?;
            let exit = lambda(dc, p, exit)?;
            let (enter_data, words) = crate::script::lambda_code(dc, enter)?;
            if words != [0x0c000000, 0x09000000, 0x15000000, 0x0c010100,
                0x0b010100, 0x0c020200, 0x0b020200, 0x0c030300, 0x0a030300,
                0x0c040a00, 0x16400100, 0x16410200, 0x16420300, 0x16430400,
                0x1c000004, 0] {
                return Ok([None; 3]);
            }
            let (exit_data, words) = crate::script::lambda_code(dc, exit)?;
            if words != [0x0c000000, 0x09000000, 0x15000000, 0x0c010100,
                0x0b010100, 0x0c020200, 0x0a020200, 0x16400100, 0x16410200,
                0x1c000002, 0] {
                return Ok([None; 3]);
            }
            let read_literal = |at| dc.mem.cstr(dc.mem.u32(at)?);
            let accepted = dc.mem.u32(enter_data)? == sid("camera-enable")
                && read_literal(enter_data + 4)? == "cam_junglea1_waterfall-4"
                && read_literal(enter_data + 8)? == "fixed"
                && dc.mem.u32(enter_data + 12)? == 3f32.to_bits()
                && dc.mem.u32(exit_data)? == sid("camera-disable")
                && read_literal(exit_data + 4)? == "cam_junglea1_waterfall-4"
                && dc.mem.u32(exit_data + 8)? == 1.1f32.to_bits();
            Ok(if accepted { [Some(enter), None, Some(exit)] } else { [None; 3] })
        }
        ("cam_junglea2_disable-1", [Some(enter), None, None]) => {
            let enter = lambda(dc, p, enter)?;
            let (statics, words) = crate::script::lambda_code(dc, enter)?;
            let accepted = words == [0x0c000000, 0x09000000, 0x15000000, 0x1c000000, 0]
                && dc.mem.u32(statics)? == sid("camera-disable-all");
            Ok([accepted.then_some(enter), None, None])
        }
        _ => Ok([None; 3]),
    }
}

pub(crate) fn amazon_flashlight_voice_contact(dc:&mut crate::dc::Dc,p:&Loaded,row:&RetailRegion)->Result<bool>{
    let r=&row.region;
    if r.name!="igc-sullivan-flashlight-2" || r.id!=sid(&r.name) || r.flags!=0
        || !r.categories.is_empty() || !r.properties.is_empty()
        || !matches!(r.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6)
        || row.callbacks!=[Some(0x159a0),None,None]
    {return Ok(false);}
    let callback=lambda(dc,p,0x159a0)?;
    let (args,words)=crate::script::lambda_code(dc,callback)?;
    Ok(words==[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x16400100,0x1c000001,0]
        && dc.mem.u32(args)?==sid("igc-activate")
        && dc.mem.u32(args+4)?==sid(crate::uc1_amazon_intro::FLASHLIGHT_LINE_CUE))
}

/// The independent retail player and Sullivan door owners have different
/// edge semantics. The alternate Temple package relocates both callbacks,
/// but retains the same scripts, names, and task/IGC arguments.
pub(crate) fn amazon_first_door_contact(
    dc: &mut crate::dc::Dc, pak: &Loaded, row: &RetailRegion,
) -> Result<bool> {
    use crate::uc1_amazon_intro::{FIRST_DOOR_CUE, SULLIVAN_DOOR_CUE};
    let region = &row.region;
    let [Some(enter), None, Some(exit)] = row.callbacks else { return Ok(false) };
    if region.name != "open-door-2" || region.id != sid("open-door-2") || region.flags != 0
        || !region.categories.is_empty() || !region.properties.is_empty() || row.levels.is_some()
        || !matches!(region.shapes.as_slice(), [Shape::Uc1Planes(faces)] if faces.len() == 6)
        || !matches!((enter, exit), (0x139e0, 0x13a80) | (0x14400, 0x144a0))
    {
        return Ok(false);
    }
    let enter = lambda(dc, pak, enter)?;
    let exit = lambda(dc, pak, exit)?;
    let (entry_data, entry_words) = crate::script::lambda_code(dc, enter)?;
    let (exit_data, exit_words) = crate::script::lambda_code(dc, exit)?;
    if entry_words != [
        0x0c000000, 0x09000000, 0x15000000, 0x0c010100, 0x09010100, 0x0c020200,
        0x09020200, 0x16400100, 0x16410200, 0x1b000002, 0x2f130000,
        0x0c000300, 0x09000000, 0x15000000, 0x0c010400, 0x09010100, 0x16400100,
        0x1c000001, 0x2d130000, 0,
    ] || exit_words != [
        0x0c000000, 0x09000000, 0x15000000, 0x0c010100, 0x09010100, 0x16400100,
        0x1c000001, 0x0c000200, 0x09000000, 0x15000000, 0x0c010300, 0x0b010100,
        0x0c020000, 0x0c030400, 0x09030300, 0x16400100, 0x16410200, 0x16420300,
        0x1c000003, 0,
    ] {
        return Ok(false);
    }
    for (index, arg) in [
        sid("task-active?"), sid("temple-1"), sid("forward-trip"),
        sid("igc-activate"), sid(FIRST_DOOR_CUE),
    ].into_iter().enumerate() {
        if dc.mem.u32(entry_data + 4 * index as u32)? != arg { return Ok(false); }
    }
    Ok(dc.mem.u32(exit_data)? == sid("igc-deactivate")
        && dc.mem.u32(exit_data + 4)? == sid(FIRST_DOOR_CUE)
        && dc.mem.u32(exit_data + 8)? == sid("igc-signal")
        && dc.mem.cstr(dc.mem.u32(exit_data + 12)?)? == "sully-open-door"
        && dc.mem.u32(exit_data + 16)? == sid(SULLIVAN_DOOR_CUE))
}
