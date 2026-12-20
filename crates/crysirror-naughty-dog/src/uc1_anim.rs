// SPDX-License-Identifier: MPL-2.0
//! UC1 animation actor records are not UC2's 72-byte States. The actor
//! points at 64-byte states, with 44-byte edges in each tagged group.
//! Only parse and validate the original graph. Its predicate callbacks,
//! shared edges and blend execution must not acquire UC2 semantics.
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};

const TYPE: u32 = 0x1c07_46f3;
const CLASS: u32 = 0x7b08_62d8;
const TRANSITIONS: u32 = 0x6cf8_af5e;
const TRANSITION_CONDITION: u32 = 0x0df8_cda2;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Name {
    pub name: String,
    pub id: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RootKind {
    Clip,
    Composite,
}

#[derive(Clone, Debug)]
pub struct Graph {
    pub name: Name,
    pub initial: u32,
    pub states: Vec<State>,
    actor: u32,
}
#[derive(Clone, Debug)]
pub struct State {
    pub name: Name,
    pub clip_hint: Name,
    pub root: RootKind,
    pub root_address: u32,
    pub flags: u32,
    pub callbacks: [u32; 2],
    pub transitions: Vec<Edge>,
}
#[derive(Clone, Debug)]
pub struct Edge {
    pub request: Name,
    pub target: Name,
    pub flags: u32,
    pub condition: Option<u32>,
    /// Two floats and a final field at +0x20/+0x24/+0x28;
    /// left raw before implementing native transitions.
    pub params: [u32; 3],
}

impl Graph {
    /// Preserve the first registration when two stock rows share a name;
    /// callers requiring a uniquely named state can use the iterator.
    pub fn states_named(&self, id: u32) -> impl Iterator<Item = &State> {
        self.states.iter().filter(move |state| state.name.id == id)
    }

    pub fn read(dc: &Dc, name: u32) -> Result<Self> {
        let module = dc
            .module(name)
            .context("UC1 animation module is not loaded")?;
        ensure!(dc.uc1, "not a UC1 animation module");
        let mem = &dc.mem;
        let span = |p: u32, length: u32| -> Result<()> {
            ensure!(
                p.checked_sub(module.base)
                    .and_then(|o| o.checked_add(length))
                    .is_some_and(|end| end <= module.len),
                "UC1 animation outside source module"
            );
            Ok(())
        };
        let tag = |p: u32, n: u32| -> Result<u32> {
            let t = p.checked_sub(4).context("UC1 animation tag address")?;
            span(t, n + 4)?;
            mem.u32(t)
        };
        let pair = |p: u32| -> Result<Name> {
            span(p, 8)?;
            let (text, id) = (mem.u32(p)?, mem.u32(p + 4)?);
            span(text, 1)?;
            let name = mem.cstr(text)?;
            span(text, u32::try_from(name.len())? + 1)?;
            ensure!(
                id == sid(&name) && id != 0,
                "UC1 animation name/id mismatch"
            );
            Ok(Name { name, id })
        };
        let actor = module
            .entries
            .iter()
            .find_map(|&(sym, p)| (sym == name && mem.type_of(p).ok() == Some(TYPE)).then_some(p))
            .context("UC1 animation actor export absent")?;
        ensure!(
            tag(actor, 0x30)? == CLASS,
            "UC1 animation actor class mismatch"
        );
        let actor_name = pair(actor)?;
        ensure!(actor_name.id == name, "UC1 animation actor export mismatch");
        let (count, table, initial) = (
            mem.u32(actor + 0x20)?,
            mem.u32(actor + 0x24)?,
            mem.u32(actor + 0x28)?,
        );
        ensure!((1..=4096).contains(&count), "UC1 animation state count");
        span(table, count * 0x40)?;
        let mut states = Vec::with_capacity(count as usize);
        for i in 0..count {
            let at = table + i * 0x40;
            let (root_address, edges) = (mem.u32(at + 0x10)?, mem.u32(at + 0x28)?);
            let root = match tag(root_address, 0x18)? {
                0x4ff5_50fd => RootKind::Clip,
                0x8755_393d => RootKind::Composite,
                type_id => anyhow::bail!("UC1 unfamiliar animation node {type_id:#010x}"),
            };
            ensure!(
                tag(edges, 8)? == TRANSITIONS,
                "UC1 animation transition group tag"
            );
            let (count, table) = (mem.u32(edges)?, mem.u32(edges + 4)?);
            ensure!(count <= 256, "UC1 animation transition count");
            span(table, count * 0x2c)?;
            let mut transitions = Vec::with_capacity(count as usize);
            for j in 0..count {
                let p = table + j * 0x2c;
                let condition = mem.u32(p + 0x0c)?;
                if condition != 0 {
                    ensure!(
                        tag(condition, 4)? == TRANSITION_CONDITION,
                        "UC1 animation edge condition"
                    );
                }
                transitions.push(Edge {
                    request: pair(p)?,
                    target: pair(p + 0x10)?,
                    flags: mem.u32(p + 8)?,
                    condition: (condition != 0).then_some(condition),
                    params: [mem.u32(p + 0x20)?, mem.u32(p + 0x24)?, mem.u32(p + 0x28)?],
                });
            }
            let callbacks = [mem.u32(at + 0x2c)?, mem.u32(at + 0x30)?];
            for callback in callbacks.into_iter().filter(|&p| p != 0) {
                span(callback, 12)?;
                ensure!(
                    mem.type_of(callback)? == crate::dc::TYPE_SCRIPT_LAMBDA,
                    "UC1 animation callback type"
                );
            }
            states.push(State {
                name: pair(at)?,
                clip_hint: pair(at + 0x14)?,
                root,
                root_address,
                flags: mem.u32(at + 0x0c)?,
                callbacks,
                transitions,
            });
        }
        ensure!(
            states.iter().any(|state| state.name.id == initial),
            "UC1 animation initial state missing"
        );
        Ok(Self {
            name: actor_name,
            initial,
            states,
            actor,
        })
    }
}

#[cfg(test)]
#[test]
#[ignore = "uses installed UC1 original animation modules"]
fn uc1_original_npc_graphs_keep_local_and_nonlocal_targets() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc = Dc::default();
    let shapes = [
        ("anim-descendant", 139, 184),
        ("anim-eddie", 120, 171),
        ("anim-elena", 528, 932),
        ("anim-navarro", 70, 274),
        ("anim-pirate-1lg", 735, 1412),
        ("anim-pirate-1p", 739, 1432),
        ("anim-ragdollsample", 1, 1),
        ("anim-roman", 3, 4),
        ("anim-sullivan-sg", 17, 43),
        ("anim-sullivan", 260, 493),
    ];
    for (module, states, edges) in shapes {
        let name = sid(module);
        dc.load(
            name,
            &std::fs::read(root.join("dc1").join(format!("{module}.bin")))?,
        )?;
        let graph = Graph::read(&dc, name).with_context(|| module.to_owned())?;
        assert_eq!(graph.states.len(), states, "{module}");
        assert_eq!(
            graph
                .states
                .iter()
                .map(|s| s.transitions.len())
                .sum::<usize>(),
            edges,
            "{module}"
        );
        if module == "anim-elena" {
            assert_eq!(graph.initial, sid("s_idle"));
            let tense = graph
                .states_named(sid("s_idle-tense"))
                .next()
                .context("authored dive-boat pose")?;
            assert_eq!(
                (tense.root, tense.clip_hint.name.as_str()),
                (RootKind::Composite, "nw-idle-ready")
            );
            assert_eq!(tense.transitions.len(), 14);
            assert!(
                graph
                    .states
                    .iter()
                    .flat_map(|s| &s.transitions)
                    .any(|edge| graph.states_named(edge.target.id).next().is_none())
            );
        }
        if module == "anim-sullivan" {
            let pose = checkpoint_pose(&dc, "sullivan-amazon")?;
            assert_eq!(pose[0].clip, "nw-idle");
            assert_eq!(pose[1].phase, 0.5);
            assert_eq!(pose[2].phase, 0.5);
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PoseLayer {
    pub clip: String,
    pub phase: f32,
    pub blend: f32,
    pub additive: bool,
}

/// Initial neutral subtree of the stock A/B occupants' idle1 states.
/// The two authored look axes receive the NPC info fields at +28/+2c.
/// Until the live NPC produces a changed look sample, use those fields'
/// original default; don't approximate either axis with a body-only clip.
pub(crate) fn boat_crew_idle_pose(dc: &Dc, graph: &Graph, state: &State) -> Result<Vec<PoseLayer>> {
    let (body, horizontal, vertical) = match state.name.name.as_str() {
        "s_pirate_boat_a_gunman_b_idle1" => (
            "pirate-boat-a-gunman-b-idle1",
            "pirate-boat-a-gunman-b-idle1-aim-add-all--left-right",
            "pirate-boat-a-gunman-b-idle1-aim-add-all--up-down"),
        "s_pirate_boat_b_gunman_a_idle1" => (
            "pirate-boat-b-gunman-a-idle1",
            "pirate-boat-b-gunman-a-idle1-aim-add-all--left-right",
            "pirate-boat-b-gunman-a-idle1-aim-add-all--up-down"),
        "s_pirate_boat_b_gunman_b_idle1" => (
            "pirate-boat-b-gunman-b-idle1",
            "pirate-boat-b-gunman-b-idle1-aim-add-all--left-right",
            "pirate-boat-b-gunman-b-idle1-aim-add-all--up-down"),
        // D1's stock turret occupant is a different state, but its two
        // blend operators and live controller phase accessors are identical.
        "s_pirate_boat_turret_idle" => (
            "turret-aim-all--base", "turret-aim-all--left-right", "turret-aim-all--up-down"),
        _ => anyhow::bail!("unadmitted UC1 crew idle state"),
    };
    ensure!(graph.name.id == sid("anim-pirate-1p") && state.root == RootKind::Composite,
        "UC1 crew idle branch not admitted");
    let m = &dc.mem;
    let info = m.u32(graph.actor + 0x18)?;
    ensure!(m.u32(info - 4)? == 0x9b61_145e, "UC1 crew idle info type");
    let code_is = |lambda, expected: &[u32]| -> Result<u32> {
        ensure!(m.type_of(lambda)? == crate::dc::TYPE_SCRIPT_LAMBDA, "UC1 crew idle lambda type");
        let (code, statics) = (m.u32(lambda)?, m.u32(lambda + 4)?);
        let bytes = u32::try_from(expected.len())? * 4;
        ensure!(code.checked_add(bytes + 4) == Some(statics), "UC1 crew idle callback size");
        for (i, &word) in expected.iter().enumerate() {
            ensure!(m.u32(code + i as u32 * 4)? == word, "UC1 crew idle callback shape");
        }
        Ok(statics)
    };
    let phase = code_is(state.callbacks[0], &[0x16004000, 0x16014100, 0x16024200,
        0x16034300, 0x16044400, 0x17050200, 0x0c060000, 0x09060600, 0x15060600,
        0x17070300, 0x17080400, 0x16400700, 0x16410800, 0x1c060602, 0x05050506, 0x00050500])?;
    ensure!(m.u32(phase)? == sid("from-ups"), "UC1 crew idle does not advance phase natively");
    let branches = |at| -> Result<(u32, u32)> {
        ensure!(m.u32(at - 4)? == 0x8755_393d && m.u32(at + 8)? == 1
            && m.u32(at + 16)? == 0, "UC1 crew idle blend is not additive");
        let statics = code_is(m.u32(at + 12)?,
            &[0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x0a030300, 0x00030300])?;
        ensure!(m.u32(statics)? == 1f32.to_bits(), "UC1 crew idle blend weight changed");
        Ok((m.u32(at)?, m.u32(at + 4)?))
    };
    let (body_and_horizontal, up_down) = branches(state.root_address)?;
    let (base, left_right) = branches(body_and_horizontal)?;
    let leaf = |at, expected: &str, axis: Option<u32>| -> Result<PoseLayer> {
        ensure!(m.u32(at - 4)? == 0x4ff5_50fd, "UC1 crew idle clip type");
        let clip = m.cstr(m.u32(at)?)?;
        ensure!(clip == expected && m.u32(at + 4)? == sid(&clip), "UC1 crew idle clip identity");
        let lambda = m.u32(at + 12)?;
        let mut shape = vec![0x16004000, 0x16014100, 0x16024200, 0x16034300];
        let phase = if let Some(field) = axis {
            shape.extend([0x18040100, 0x0c050000 | (field << 8), 0x01040405, 0x0e040400, 0x00040400]);
            m.f32(info + field)?
        } else {
            shape.extend([0x17040200, 0x00040400]);
            0.
        };
        code_is(lambda, &shape)?;
        ensure!((0. ..=1.).contains(&phase), "UC1 crew idle info phase outside the authored span");
        Ok(PoseLayer { clip, phase, blend: 1., additive: axis.is_some() })
    };
    Ok(vec![
        leaf(base, body, None)?,
        leaf(left_right, horizontal, Some(0x28))?,
        leaf(up_down, vertical, Some(0x2c))?,
    ])
}

#[cfg(test)]
#[test]
#[ignore = "uses the external retail UC1 1P pirate animation graph"]
fn uc1_retail_crew_idle_two_native_axes_use_distinct_info_fields() -> Result<()> {
    let directory = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN")
        .context("set ND_UC1_MAIN")?);
    let mut dc = Dc::default();
    let id = sid("anim-pirate-1p");
    dc.load(id, &std::fs::read(directory.join("dc1/anim-pirate-1p.bin"))?)?;
    let graph = Graph::read(&dc, id)?;
    let key = sid("s_pirate_boat_b_gunman_a_idle1");
    let state = graph.states_named(key).next().context("original B boat gunman A idle1")?;
    let original = boat_crew_idle_pose(&dc, &graph, state)?;
    assert_eq!((original[1].phase, original[2].phase), (0.5, 0.5));
    let info = dc.mem.u32(graph.actor + 0x18)?;
    dc.mem.write_u32(info + 0x28, 0.375f32.to_bits())?;
    dc.mem.write_u32(info + 0x2c, 0.625f32.to_bits())?;
    let changed = boat_crew_idle_pose(&dc, &graph, state)?;
    assert_eq!((changed[1].phase, changed[2].phase), (0.375, 0.625));
    assert_eq!(changed[0], original[0]);
    let lambda = dc.mem.u32(state.root_address + 12)?;
    let code = dc.mem.u32(lambda)?;
    dc.mem.write_u32(code + 4 * 4, 0x0a030301)?;
    assert!(boat_crew_idle_pose(&dc, &graph, state).is_err(),
        "do not substitute generic composition for another original branch");
    Ok(())
}

/// Exact opening boat checkpoint, before the NPC receives input. Do not
/// turn a state-level clip hint into a running pose: the actual original
/// tree has a body and two additive look layers, and tests a torch layer.
/// These straight-line guest callbacks are recognized (not guessed) and
/// substitute the actor's own default +0x30/+0x34/+0x60 info fields only.
pub(crate) fn checkpoint_pose(dc: &Dc, outfit: &str) -> Result<Vec<PoseLayer>> {
    stock_pose_tree(dc,outfit,false)
}

/// The Temple companion's original walk is a looping GRAF state
/// consuming a single non-looped 15 Hz animation packet. Keep its root
/// curve separate from the displayed body, rather than advancing both
/// the skinned root and placement by the same authored displacement.
#[cfg(feature="runtime")]
#[derive(Clone,Debug)]
pub(crate) struct SullivanWalkCycle([f32;17]);

#[cfg(feature="runtime")]
impl SullivanWalkCycle {
    const FPS:f64=15.;
    const LAST:usize=16;
    pub(crate) const SECONDS:f64=Self::LAST as f64/Self::FPS;

    pub(crate) fn source(dc:&Dc,bank:&crate::mesh::Loaded,rig:&crate::skeleton::Skeleton)
        ->Result<(Vec<PoseLayer>,Vec<crate::anim::Clip>,Self)>
    {
        let pose=stock_pose_tree(dc,"sullivan-amazon",true)?;
        let mut clips=Vec::with_capacity(pose.len());
        for layer in &pose {
            let mut rows=crate::anim::items(bank).filter(|(name,_)|*name==layer.clip);
            let (name,address)=rows.next().context("original Sullivan walk clip missing")?;
            ensure!(rows.next().is_none() && crate::anim::controller_clip_binds(bank,address,rig)?,
                "unexpected Sullivan walk rig owner");
            let clip=crate::anim::decode(bank,address,name,rig.animated)?;
            ensure!(clip.unsupported.is_empty() && clip.additive==layer.additive,
                "unsupported native Sullivan walk layer");
            clips.push(clip);
        }
        let body=clips.first().context("original Sullivan walk body")?;
        ensure!(body.name=="nw-walk" && body.frames==17 && body.fps==Self::FPS as f32
            && !body.looping && body.align.len()==17, "unexpected Sullivan walk timing");
        let mut distance=[0.;17];
        for (out,(at,_)) in distance.iter_mut().zip(&body.align){
            ensure!(at.is_finite() && at.x.abs()<1e-5 && at.y.abs()<1e-5,
                "non-longitudinal Sullivan walk key");
            *out=at.z;
        }
        ensure!(distance[0]==0. && distance[Self::LAST]>0. && distance.windows(2).all(|p|p[0]<=p[1]),
            "unsupported direction in Sullivan root curve");
        Ok((pose,clips,Self(distance)))
    }

    pub(crate) fn sample(&self,seconds:f64)->(f32,f64) {
        let t=seconds.max(0.)*Self::FPS;
        let laps=(t/Self::LAST as f64).floor();
        let local=t.rem_euclid(Self::LAST as f64);
        let i=(local.floor() as usize).min(Self::LAST-1);
        let partial=(local-i as f64) as f32;
        let d=self.0[i]+partial*(self.0[i+1]-self.0[i]);
        ((local/Self::FPS) as f32,laps*f64::from(self.0[Self::LAST])+f64::from(d))
    }
}

/// The Calendar director issues `igc-npc-move-to(locator,1)`, not
/// the earlier Temple walk order. BCAS 4D81F0 resolves the run label;
/// the NPC receiver stores that mode at +7516. Preserve both body
/// leaves and live actor-owned gates in the run graph.
#[cfg(feature="runtime")]
pub(crate) struct SullivanRunSource {
    base:[PoseLayer;4],
    remap:[f32;4],
}
#[cfg(feature="runtime")]
impl SullivanRunSource {
    pub(crate) fn read(dc:&Dc)->Result<Self>{
        let id=sid("anim-sullivan");
        let g=Graph::read(dc,id)?;
        let m=&dc.mem;
        let mut states=g.states_named(sid("s_run"));
        let state=states.next().context("native Sullivan run state")?;
        ensure!(g.initial==sid("s_idle") && states.next().is_none() && state.flags==0
            && state.root==RootKind::Composite && state.clip_hint.name=="nw-run","unexpected Sullivan run tree");
        let words=|at|crate::script::lambda_code(dc,at);
        let branch=|at,mode|->Result<(u32,u32,u32)>{
            ensure!(m.u32(at-4)?==0x8755393d && m.u32(at+8)?==mode,"expected native run blend");
            Ok((m.u32(at)?,m.u32(at+4)?,m.u32(at+12)?))
        };
        let (horizontal,v,weight_v)=branch(state.root_address,1)?;
        let (mix,h,weight_h)=branch(horizontal,1)?;
        let (slow,fast,weight)=branch(mix,0)?;
        for at in [weight_h,weight_v]{
            let (args,ops)=words(at)?;
            ensure!(ops==[0x16004000,0x16014100,0x16024200,0x0c030000,0x0a030300,0x00030300]
                && m.f32(args)?==1.,"stock run gaze blend");
        }
        let (args,ops)=words(weight)?;
        ensure!(ops==[0x16004000,0x16014100,0x16024200,0x18030100,0x0c042400,0x01030304,0x0e030300,
            0x18040100,0x0c052000,0x01040405,0x0e040400,0x0c050000,0x09050500,0x15050500,
            0x0c060100,0x0a060600,0x0c070200,0x0a070700,0x0c080300,0x0a080800,0x0c090400,0x0a090900,
            0x180a0100,0x0c0b1c00,0x010a0a0b,0x0e0a0a00,0x16400600,0x16410700,0x16420800,
            0x16430900,0x16440a00,0x1c050505,0x07040405,0x07030304,0x00030300]
            && m.u32(args)?==sid("lerp-scale"),"unexpected native run speed callback");
        let remap=[m.f32(args+4)?,m.f32(args+8)?,m.f32(args+12)?,m.f32(args+16)?];
        ensure!(remap==[3.97,7.93,0.,1.],"stock run speed range changed");
        let mut layers=Vec::with_capacity(4);
        for (at,name,field) in [(slow,"nw-run",None),(fast,"nw-par-run-fast",None),
            (h,"nw-add-run-look-at--left-right",Some(0x30u32)),(v,"nw-add-run-look-at--up-down",Some(0x34u32))]{
            ensure!(m.u32(at-4)?==0x4ff550fd && m.cstr(m.u32(at)?)?==name && m.u32(at+4)?==sid(name) && m.u32(at+8)?==0,
                "original Sullivan run leaf {name}");
            let (_,ops)=words(m.u32(at+12)?)?;
            let prefix=[0x16004000,0x16014100,0x16024200,0x16034300];
            ensure!(ops.starts_with(&prefix),"invalid Sullivan run phase input");
            if let Some(field)=field {
                ensure!(ops[4..]==[0x18040100,0x0c050000|(field<<8),0x01040405,0x0e040400,0x00040400],
                    "run gaze must use original actor input {field:x}");
            }else{
                ensure!(ops[4..]==[0x17040200,0x00040400],"run body must follow common phase");
            }
            layers.push(PoseLayer{clip:name.to_owned(),phase:0.,blend:1.,additive:field.is_some()});
        }
        Ok(Self{base:layers.try_into().ok().context("four original run leaves")?,remap})
    }

    /// 18BD00 clamps the normalized scale and evaluates a fused lerp.
    /// The graph then applies the two live factors, in authored order.
    pub(crate) fn pose(&self,phase:f32,speed:f32,mix:f32,enable:f32,gaze:[f32;2])->Option<[PoseLayer;4]>{
        if !speed.is_finite() || ![phase,mix,enable,gaze[0],gaze[1]].into_iter().all(|p|(0. ..=1.).contains(&p)){
            return None;
        }
        let [lo,hi,out_lo,out_hi]=self.remap;
        let t=((speed-lo)/(hi-lo)).clamp(0.,1.);
        let weight=enable*(mix*((1.-t).mul_add(out_lo,t*out_hi)));
        let mut out=self.base.clone();
        for body in &mut out[..2]{body.phase=phase;}
        out[0].blend=1.-weight;
        out[1].blend=weight;
        out[2].phase=gaze[0];
        out[3].phase=gaze[1];
        Some(out)
    }

    pub(crate) fn bank_clips(&self,bank:&crate::mesh::Loaded,rig:&crate::skeleton::Skeleton)->Result<Vec<crate::anim::Clip>>{
        let mut out=Vec::with_capacity(4);
        for layer in &self.base{
            let mut rows=crate::anim::items(bank).filter(|(n,_)|*n==layer.clip);
            let (name,at)=rows.next().with_context(||format!("missing original {}",layer.clip))?;
            ensure!(rows.next().is_none() && crate::anim::controller_clip_binds(bank,at,rig)?,"original run rig/core binding");
            let clip=crate::anim::decode(bank,at,name,rig.animated)?;
            ensure!(clip.unsupported.is_empty() && clip.additive==layer.additive,"unsupported Sullivan run pose {name}");
            if !layer.additive{
                ensure!(clip.align.len()>=2 && clip.align.last().unwrap().0.z>clip.align[0].0.z,"run leaf has no forward root motion");
            }
            out.push(clip);
        }
        Ok(out)
    }
}

/// Root curves for the two body leaves of the stock run graph. The
/// additive gaze leaves never contribute to world-space displacement.
#[cfg(feature="runtime")]
#[derive(Clone,Debug)]
pub(crate) struct SullivanRunCycles([[f32;11];2]);

#[cfg(feature="runtime")]
impl SullivanRunCycles {
    const FPS:f64=15.;
    const LAST:usize=10;
    const DURATION:f64=Self::LAST as f64/Self::FPS;

    pub(crate) fn read(clips:&[crate::anim::Clip])->Result<Self>{
        let mut curves=[[0.;11];2];
        for ((name,clip),out) in ["nw-run","nw-par-run-fast"].into_iter().zip(clips).zip(&mut curves){
            ensure!(clip.name==name && !clip.additive && !clip.looping
                && clip.frames==Self::LAST+1 && clip.fps==Self::FPS as f32
                && clip.align.len()==Self::LAST+1,"unexpected original {name} root duration");
            for ((at,_),dest) in clip.align.iter().zip(out.iter_mut()){
                ensure!(at.is_finite() && at.x.abs()<1e-5 && at.y.abs()<1e-5,
                    "unexpected non-longitudinal original {name} align");
                *dest=at.z;
            }
            ensure!(out[0]==0. && out[Self::LAST]>0. && out.windows(2).all(|x|x[0]<=x[1]),
                "unexpected original {name} root direction");
        }
        ensure!(clips.len()==4 && curves[1][Self::LAST]>curves[0][Self::LAST],
            "missing native fast run body or gaze leaves");
        Ok(Self(curves))
    }

    /// Evaluate one native fixed-weight run section. Callers must keep the
    /// chronology and integrate per-span when the actor changes blend
    /// weight; never retroactively reweight an already traversed route.
    pub(crate) fn sample(&self,seconds:f64,fast_weight:f32)->Option<(f32,f64)>{
        if !seconds.is_finite() || seconds<0. || !(0. ..=1.).contains(&fast_weight){return None}
        let tick=seconds*Self::FPS;
        if !tick.is_finite(){return None}
        let laps=(tick/Self::LAST as f64).floor();
        let local=tick.rem_euclid(Self::LAST as f64);
        let i=(local.floor() as usize).min(Self::LAST-1);
        let t=(local-i as f64) as f32;
        let [base,fast]=self.0.map(|curve|{
            laps*f64::from(curve[Self::LAST])+f64::from(t.mul_add(curve[i+1]-curve[i],curve[i]))
        });
        let distance=f64::from(fast_weight).mul_add(fast-base,base);
        distance.is_finite().then_some(((local/Self::FPS/Self::DURATION) as f32,distance))
    }
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounted original Sullivan run graph and all four legacy animation packets"]
fn uc1_calendar_run_uses_original_double_body_and_gaze()->Result<()>{
    use crysirror_core::vfs::VfsProvider as _;
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc=Dc::default();
    dc.load(sid("anim-sullivan"),&std::fs::read(disc.join("dc1/anim-sullivan.bin"))?)?;
    let run=SullivanRunSource::read(&dc)?;
    let parts=crate::adapter::tests::installed_archive_at(&disc,"uc1-calendar-typed-run","actor20.psarc")?;
    let rig=crate::mesh::Loaded::read(parts.open("sullivan-amazon.pak")?.as_ref(),128<<20)?;
    let rig=crate::skeleton::of_package(&rig)?.context("original Amazon Sullivan skeleton")?;
    let bank=crate::mesh::Loaded::read(parts.open("sullivan-base.pak")?.as_ref(),128<<20)?;
    let clips=run.bank_clips(&bank,&rig)?;
    let pose=|speed,enable|run.pose(0.25,speed,0.5,enable,[0.2,0.8]).unwrap();
    assert_eq!((pose(2.,1.)[0].blend,pose(2.,1.)[1].blend),(1.,0.));
    assert!((pose(5.95,1.)[1].blend-0.25).abs()<1e-6);
    assert_eq!((pose(9.,1.)[0].blend,pose(9.,1.)[1].blend),(0.5,0.5));
    assert_eq!(pose(9.,0.)[1].blend,0.);
    assert_eq!(pose(9.,1.).map(|v|v.phase),[0.25,0.25,0.2,0.8]);
    assert!(run.pose(0.,f32::NAN,0.5,0.,[0.,0.]).is_none());
    let cycle=SullivanRunCycles::read(&clips)?;
    let time=SullivanRunCycles::DURATION;
    let phase_and_distance=|t,weight|cycle.sample(t,weight).unwrap();
    let base=f64::from(clips[0].align.last().unwrap().0.z);
    let fast=f64::from(clips[1].align.last().unwrap().0.z);
    assert_eq!(phase_and_distance(time,0.),(0.,base));
    assert_eq!(phase_and_distance(time,1.),(0.,fast));
    assert!((phase_and_distance(time*2.,0.25).1-(base*1.5+fast*0.5)).abs()<1e-7);
    assert!((phase_and_distance(time*0.25,0.).0-0.25).abs()<1e-6);
    assert!(cycle.sample(f64::NAN,0.).is_none() && cycle.sample(time,1.1).is_none());
    let body=clips.iter().take(2).map(|c|(&c.name,c.frames,c.fps,c.align.last().unwrap().0.z)).collect::<Vec<_>>();
    eprintln!("Original Calendar run mode: two real body curves {body:?} and two authored gaze selectors, not a faster walk");
    Ok(())
}

fn stock_pose_tree(dc:&Dc,outfit:&str,walk:bool)->Result<Vec<PoseLayer>>{
    let (id, requested, body, elena) = match outfit {
        "elena-divesuit" => (
            sid("anim-elena"),
            sid("s_idle-tense"),
            "nw-idle-ready",
            true,
        ),
        "sullivan-amazon" if walk => (sid("anim-sullivan"),sid("s_walk"),"nw-walk",false),
        "sullivan-amazon" => (sid("anim-sullivan"), sid("s_idle"), "nw-idle", false),
        _ => anyhow::bail!("UC1 unverified checkpoint actor"),
    };
    let graph = Graph::read(dc, id)?;
    ensure!(
        elena || graph.initial == sid("s_idle"),
        "UC1 Sullivan default state changed"
    );
    let mut states = graph.states_named(requested);
    let state = states.next().context("UC1 checkpoint starting pose")?;
    ensure!(states.next().is_none(), "UC1 ambiguous checkpoint state");
    ensure!(!walk || state.flags==0 && state.root==RootKind::Composite,"original Sullivan ground walk tree");
    let m = &dc.mem;
    let module = dc.module(id).context("UC1 Elena original module")?;
    let actor = module
        .entries
        .iter()
        .find(|(name, _)| *name == id)
        .context("UC1 Elena actor")?
        .1;
    let info = m.u32(actor + 0x18)?;
    ensure!(
        m.u32(info - 4)? == 0x9b61_145e,
        "UC1 Elena authoring data class"
    );
    let code_is = |callback: u32, ops: &[u32]| -> Result<()> {
        ensure!(
            m.type_of(callback)? == crate::dc::TYPE_SCRIPT_LAMBDA,
            "UC1 pose callback"
        );
        let code = m.u32(callback)?;
        for (i, expected) in ops.iter().enumerate() {
            ensure!(
                m.u32(code + i as u32 * 4)? == *expected,
                "unexpected UC1 pose callback at {callback:#x}"
            );
        }
        Ok(())
    };
    let branches = |at: u32, expected_flags| -> Result<(u32, u32, u32)> {
        ensure!(
            m.u32(at - 4)? == 0x8755_393d && m.u32(at + 8)? == expected_flags,
            "unexpected UC1 Elena blend"
        );
        Ok((m.u32(at)?, m.u32(at + 4)?, m.u32(at + 12)?))
    };
    let (upper, torch) = if elena {
        let (upper, torch, torch_weight) = branches(state.root_address, 0)?;
        code_is(
            torch_weight,
            &[
                0x16004000, 0x16014100, 0x16024200, 0x18030100, 0x0c046000, 0x01030304, 0x0e030300,
                0x00030300,
            ],
        )?;
        (upper, Some(torch))
    } else {
        // Sullivan's original initial state has the two look layers
        // but no torch branch, and its base is nw-idle.
        (state.root_address, None)
    };
    let (horizontal, vertical, vertical_weight) = branches(upper, 1)?;
    let (base, left_right, left_right_weight) = branches(horizontal, 1)?;
    for lambda in [vertical_weight, left_right_weight] {
        code_is(
            lambda,
            &[
                0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x0a030300, 0x00030300,
            ],
        )?;
        ensure!(
            m.u32(m.u32(lambda + 4)?)? == 1f32.to_bits(),
            "UC1 Elena look weight changed"
        );
    }
    let leaf =
        |at: u32, expected: &str, phase_field: Option<u32>, blend, additive| -> Result<PoseLayer> {
            ensure!(m.u32(at - 4)? == 0x4ff5_50fd, "UC1 Elena pose leaf");
            let clip = m.cstr(m.u32(at)?)?;
            ensure!(
                clip == expected && sid(&clip) == m.u32(at + 4)?,
                "UC1 Elena pose clip changed"
            );
            let phase_lambda = m.u32(at + 12)?;
            let args = [0x16004000, 0x16014100, 0x16024200, 0x16034300];
            let phase = if let Some(field) = phase_field {
                let shape = args
                    .into_iter()
                    .chain([
                        0x18040100,
                        0x0c050000 | (field << 8),
                        0x01040405,
                        0x0e040400,
                        0x00040400,
                    ])
                    .collect::<Vec<_>>();
                code_is(phase_lambda, &shape)?;
                m.f32(info + field)?
            } else {
                let shape = args
                    .into_iter()
                    .chain([0x17040200, 0x00040400])
                    .collect::<Vec<_>>();
                code_is(phase_lambda, &shape)?;
                0.
            };
            ensure!(
                phase.is_finite() && (0. ..=1.).contains(&phase),
                "UC1 Elena pose phase"
            );
            Ok(PoseLayer {
                clip,
                phase,
                blend,
                additive,
            })
        };
    if let Some(torch) = torch {
        let torch_weight = m.f32(info + 0x60)?;
        ensure!(torch_weight == 0., "stock boat checkpoint carries a torch");
        leaf(
            torch,
            "nw-par-idle-carry-torch-low",
            None,
            torch_weight,
            false,
        )?;
    }
    Ok(vec![
        leaf(base, body, None, 1., false)?,
        leaf(
            left_right,
            if walk{"nw-add-walk-look-at--left-right"}else{"nw-add-idle-look-at--left-right"},
            Some(0x30),
            1.,
            true,
        )?,
        leaf(
            vertical,
            if walk{"nw-add-walk-look-at--up-down"}else{"nw-add-idle-look-at--up-down"},
            Some(0x34),
            1.,
            true,
        )?,
    ])
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="compares the original Sullivan locomotion tree with actual actor20 clips"]
fn uc1_sullivan_walk_tree_has_two_real_gaze_selectors_and_authored_root_motion()->Result<()>{
    use crysirror_core::vfs::VfsProvider;
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc=Dc::default();
    dc.load(sid("anim-sullivan"),&std::fs::read(disc.join("dc1/anim-sullivan.bin"))?)?;
    let actor=crate::adapter::tests::installed_archive_at(&disc,"uc1-amazon-sullivan-ground-pose","actor20.psarc")?;
    let scene=crate::mesh::Loaded::read(actor.open("sullivan-amazon.pak")?.as_ref(),1_000_000_000)?;
    let bank=crate::mesh::Loaded::read(actor.open("sullivan-base.pak")?.as_ref(),1_000_000_000)?;
    let rig=crate::skeleton::of_package(&scene)?.context("original live Amazon character hierarchy")?;
    let (stock,bound,cycle)=SullivanWalkCycle::source(&dc,&bank,&rig)?;
    assert_eq!(stock.iter().map(|l|l.phase).collect::<Vec<_>>(),[0.,0.5,0.5]);
    assert_eq!(stock.iter().map(|l|l.additive).collect::<Vec<_>>(),[false,true,true]);
    assert_eq!(bound.len(),3);
    assert_eq!(cycle.sample(0.),(0.,0.));
    let (phase,travel)=cycle.sample(2.*SullivanWalkCycle::SECONDS+0.25);
    assert!((phase-0.25).abs()<1e-6);
    assert!((travel-2.*f64::from(cycle.0[16])-cycle.sample(0.25).1).abs()<1e-6);
    for layer in &stock {
        let mut rows=crate::anim::items(&bank).filter(|(n,_)|*n==layer.clip);
        let (name,address)=rows.next().context("original walk tree clip resident")?;
        assert!(rows.next().is_none());
        assert!(crate::anim::controller_clip_binds(&bank,address,&rig)?);
        let clip=crate::anim::decode(&bank,address,name,rig.animated)?;
        assert_eq!(clip.additive,layer.additive);
        assert!(clip.unsupported.is_empty());
        if !layer.additive{
            let first=clip.align.first().context("authored walk root-motion first key")?.0;
            let last=clip.align.last().context("authored walk root-motion last key")?.0;
            let secs=crate::anim::duration(&bank,address)?;
            let loop_flag=crate::anim::looping(&bank,address)?;
            let channels=crate::anim::raw_channels(&bank,address);
            eprintln!("Sullivan stock walk packs {} frames at {}Hz; raw loop {loop_flag}, decoded loop {}, first {:?} last {:?} over {secs}s; channels {channels:?}",clip.frames,clip.fps,clip.looping,first,last);
            // The GRAF state owns repetition; this installed ANIM
            // exposes a single captured cycle and has no loop bit.
            assert!(!loop_flag && !clip.looping && clip.frames==17 && clip.fps==15.);
            assert!((secs-16./15.).abs()<1e-6 && first==glam::Vec3::ZERO);
            assert!((last.z-1.6286498).abs()<1e-6 && last.x.abs()<1e-6 && last.y==0.);
        }
    }
    Ok(())
}

/// The ordinary pirate process has no explicit entry state on this
/// birth. anim-pirate-1p selects s_ambient-idle, with the base clip's
/// current phase and two weight-one additive look leaves.
pub(crate) fn pirate_ambient_birth_pose(dc: &Dc) -> Result<Vec<PoseLayer>> {
    ordinary_pirate_ambient_birth_pose(dc,false)
}

/// BCAS20024 3AE838 and 3B0234 choose the ordinary 1lg graph for the
/// original archetype weapon category 1, and 1p for category 0.
pub(crate) fn ordinary_pirate_ambient_birth_pose(dc:&Dc,long_gun:bool)->Result<Vec<PoseLayer>> {
    let graph = Graph::read(dc, if long_gun {sid("anim-pirate-1lg")} else {sid("anim-pirate-1p")})?;
    ensure!(graph.initial == sid("s_ambient-idle"), "unexpected UC1 pirate startup state");
    let mut states = graph.states_named(graph.initial);
    let state = states.next().context("UC1 pirate ambient birth state")?;
    ensure!(states.next().is_none() && state.root == RootKind::Composite,
        "ambiguous UC1 pirate ambient birth tree");
    let m = &dc.mem;
    let info = m.u32(graph.actor + 0x18)?;
    ensure!(m.u32(info - 4)? == 0x9b61_145e, "UC1 pirate ambient info");
    let split = |node, group| -> Result<(u32, u32)> {
        ensure!(m.u32(node - 4)? == 0x8755_393d && m.u32(node + 8)? == 1
            && m.u32(node + 16)? == 0 && m.u32(node + 20)? == group, "UC1 pirate ambient blend");
        let (statics, code) = crate::script::lambda_code(dc, m.u32(node + 12)?)?;
        ensure!(m.u32(statics)? == 1f32.to_bits()
            && code == [0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x0a030300, 0x00030300],
            "UC1 pirate ambient look weight");
        Ok((m.u32(node)?, m.u32(node + 4)?))
    };
    let (inner, vertical) = split(state.root_address, 2)?;
    let (base, horizontal) = split(inner, 1)?;
    let leaf = |node, name: &str, field: Option<u32>| -> Result<PoseLayer> {
        ensure!(m.u32(node - 4)? == 0x4ff5_50fd && m.cstr(m.u32(node)?)? == name
            && m.u32(node + 4)? == sid(name) && m.u32(node + 8)? == 0,
            "UC1 pirate ambient leaf changed");
        let (_, code) = crate::script::lambda_code(dc, m.u32(node + 12)?)?;
        let args = [0x16004000, 0x16014100, 0x16024200, 0x16034300];
        let phase = if let Some(field) = field {
            ensure!(code.iter().copied().eq(args.into_iter().chain([
                0x18040100, 0x0c050000 | (field << 8), 0x01040405, 0x0e040400, 0x00040400,
            ])), "UC1 pirate ambient axis owner");
            m.f32(info + field)?
        } else {
            ensure!(code.iter().copied().eq(args.into_iter().chain([0x17040200, 0x00040400])),
                "UC1 pirate ambient base clock");
            0.
        };
        ensure!(phase.is_finite() && (0. ..=1.).contains(&phase), "UC1 pirate ambient phase");
        Ok(PoseLayer { clip: name.into(), phase, blend: 1., additive: field.is_some() })
    };
    Ok(vec![
        leaf(base, "idle", None)?,
        leaf(horizontal, if long_gun {"1lg-cover-stand-aim-add-look-at--left-right"}
            else {"1p-cover-stand-aim-add-look-at--left-right"}, Some(0x30))?,
        leaf(vertical, if long_gun {"1lg-cover-stand-aim-add-look-at--up-down"}
            else {"1p-cover-stand-aim-add-look-at--up-down"}, Some(0x34))?,
    ])
}

/// Original ordinary ambient-idle repeats through the zero-blend automatic
/// graph edge, independently of the physical ANIM bank's loop flag.
pub(crate) fn ordinary_pirate_ambient_cycle(dc:&Dc,long_gun:bool,
    clip:&crate::anim::Clip)->Result<bool>{
    let graph=Graph::read(dc,if long_gun{sid("anim-pirate-1lg")}else{sid("anim-pirate-1p")})?;
    if graph.initial!=sid("s_ambient-idle") || clip.name!="idle" || clip.additive
        || clip.looping || clip.frames!=48 || clip.phase_frames!=47 || clip.fps!=15.
        || clip.phase_per_frame.to_bits()!=0x3cae_4c41
    {return Ok(false);}
    let mut states=graph.states_named(graph.initial);
    let Some(state)=states.next() else{return Ok(false);};
    let mut autos=state.transitions.iter().filter(|edge|edge.request.id==sid("auto"));
    let Some(edge)=autos.next() else{return Ok(false);};
    let Some(cond)=edge.condition else{return Ok(false);};
    let m=&dc.mem;
    let range=m.u32(cond)?;
    if states.next().is_some() || autos.next().is_some() || edge.target.id!=graph.initial
        || edge.flags!=0x40 || edge.params!=[0,(-1f32).to_bits(),0]
        || m.u32(cond+4)?!=1 || m.u32(cond+8)?!=0 || m.type_of(range)?!=0x5af7_39bd
        || m.u32(range)?!=2 || m.u32(range+4)?!=1f32.to_bits() || m.u32(range+8)?!=0
    {return Ok(false);}
    let (statics,code)=crate::script::lambda_code(dc,state.callbacks[0])?;
    Ok(m.u32(statics)?==sid("from-ups") && code==[
        0x16004000,0x16014100,0x16024200,0x16034300,0x16044400,0x17050200,
        0x0c060000,0x09060600,0x15060600,0x17070300,0x17080400,0x16400700,
        0x16410800,0x1c060602,0x05050506,0x00050500,
    ])
}

/// The four certified arrival states (Jungle A-1 and Dive Boat C) do not freeze
/// on their final key. The retail animator evaluates an automatic edge into
/// its composed front pose using the condition at 0x38d858.
#[derive(Clone, Debug)]
pub(crate) struct PirateEntryExit {
    pub blend_seconds: f32,
    pub base: String,
    pub aim: String,
    /// Ordered fields of the *live* actor animation info, not the spawner.
    aim_fields: [u32; 3],
}

impl PirateEntryExit {
    /// The three occurrences of the aim clip are not duplicate layers.
    /// Their native selectors address three different strips of the clip.
    /// Each lambda preserves single-precision mul / add / div order.
    pub(crate) fn phases(&self, info: impl Fn(u32) -> f32, runtime_divisor: f32) -> Option<[f32; 3]> {
        if !runtime_divisor.is_finite() || runtime_divisor <= 0. {
            return None;
        }
        let common = info(self.aim_fields[0]) * 10.;
        let phases = [
            common / runtime_divisor,
            ((common + 5.) + info(self.aim_fields[1]) * 2.) / runtime_divisor,
            ((common + 1.) + info(self.aim_fields[2]) * 2.) / runtime_divisor,
        ];
        phases.iter().all(|&p| p.is_finite()).then_some(phases)
    }
}

impl Graph {
    /// BCUS98103 386b5c validates the declared type before
    /// 386dd0 copies the default info to the live actor's new controller.
    /// This is a birth snapshot, never an assumption about later aiming
    /// parameters once the native NPC controller has updated them.
    pub(crate) fn pirate_birth_info(&self, dc: &Dc) -> Result<([u32; 3], [f32; 3])> {
        let ty = sid("AnimNpcInfo");
        ensure!(self.name.id == sid("anim-pirate-1p")
            && dc.mem.u32(self.actor + 0x14)? == ty, "not a UC1 pirate animation controller");
        let at = dc.mem.u32(self.actor + 0x18)?;
        ensure!(at != 0 && dc.mem.type_of(at)? == ty, "UC1 pirate default animation info type");
        dc.mem.bytes(at, 132)?;
        let fields = [0x10, 0x28, 0x2c];
        let mut values = [0.; 3];
        for (&field, value) in fields.iter().zip(&mut values) {
            *value = f32::from_bits(dc.mem.u32(at + field)?);
            ensure!(value.is_finite(), "invalid UC1 pirate default animation info");
        }
        Ok((fields, values))
    }

    pub(crate) fn pirate_entry_exit(&self, dc: &Dc, requested: u32) -> Result<PirateEntryExit> {
        ensure!(self.name.id == sid("anim-pirate-1p"), "not a UC1 pirate graph");
        let once = |id| -> Result<&State> {
            let mut found = self.states_named(id);
            let state = found.next().context("UC1 pirate entry state missing")?;
            ensure!(found.next().is_none(), "ambiguous UC1 pirate entry state");
            Ok(state)
        };
        let entry = once(requested)?;
        let [auto] = entry.transitions.as_slice() else { anyhow::bail!("unsupported pirate entry edges"); };
        let condition = auto.condition.context("missing UC1 pirate entry finish condition")?;
        let m = &dc.mem;
        let arg = m.u32(condition)?;
        ensure!(entry.root == RootKind::Clip && entry.flags == 0xc3a
            && auto.request.id == sid("auto") && auto.target.id == sid("s_gunout-pose-normal")
            && auto.flags == 0x100 && auto.params == [0.2f32.to_bits(), (-1f32).to_bits(), 0]
            && m.u32(condition + 4)? == 1 && m.u32(condition + 8)? == 0
            && m.u32(arg - 4)? == 0x5af7_39bd && m.u32(arg)? == 2
            && m.u32(arg + 4)? == 1f32.to_bits() && m.u32(arg + 8)? == 0,
            "unexpected UC1 pirate completion gate");
        let dest = once(auto.target.id)?;
        ensure!(dest.root == RootKind::Composite, "UC1 pirate exit must be composed");
        let exact = |lambda: u32, ops: &[u32], data: &[u32]| -> Result<()> {
            ensure!(m.type_of(lambda)? == crate::dc::TYPE_SCRIPT_LAMBDA, "UC1 pirate lambda");
            let (code, statics) = (m.u32(lambda)?, m.u32(lambda + 4)?);
            for (idx, &word) in ops.iter().enumerate() {
                let actual = m.u32(code + 4 * idx as u32)?;
                ensure!(actual == word, "UC1 pirate callback {lambda:#x} op {idx}: {actual:#x}, not {word:#x}");
            }
            for (idx, &word) in data.iter().enumerate() {
                ensure!(m.u32(statics + 4 * idx as u32)? == word, "UC1 pirate callback constant changed");
            }
            Ok(())
        };
        let branches = |at, strip| -> Result<(u32, u32)> {
            ensure!(m.u32(at - 4)? == 0x8755_393d && m.u32(at + 8)? == 1
                && m.u32(at + 16)? == 0 && m.u32(at + 20)? == strip,
                "UC1 pirate blend node changed");
            exact(m.u32(at + 12)?, &[0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x0a030300, 0x00030300],
                &[1f32.to_bits()])?;
            Ok((m.u32(at)?, m.u32(at + 4)?))
        };
        let (lower, overlay2) = branches(dest.root_address, 2)?;
        let (lower, overlay1) = branches(lower, 2)?;
        let (base, overlay0) = branches(lower, 1)?;
        let read_clip = |at, expected: &str| -> Result<(String, u32)> {
            ensure!(m.u32(at - 4)? == 0x4ff5_50fd, "UC1 pirate clip leaf");
            let name = m.cstr(m.u32(at)?)?;
            ensure!(name == expected && m.u32(at + 4)? == sid(expected), "unexpected UC1 pirate leaf");
            Ok((name, m.u32(at + 12)?))
        };
        let (base, base_phase) = read_clip(base, "1p-gunout-pose-pirate-front-idle")?;
        let simple = [0x16004000, 0x16014100, 0x16024200, 0x16034300, 0x17040200, 0x00040400];
        exact(base_phase, &simple, &[])?;
        let name = "1p-gunout-pose-pirate-front-add-aim-all";
        for (i, at) in [overlay0, overlay1, overlay2].into_iter().enumerate() {
            let (_, phase) = read_clip(at, name)?;
            let mut op = vec![
                0x16004000, 0x16014100, 0x16024200, 0x16034300,
                0x18040100, 0x0c051000, 0x01040405, 0x0e040400,
                0x0c050000, 0x0a050500, 0x07040405,
            ];
            if i > 0 {
                op.extend([if i == 1 { 0x0c050500 } else { 0x0c050100 }, 0x1a050500,
                    0x05040405, 0x18050100, if i == 1 { 0x0c062800 } else { 0x0c062c00 },
                    0x01050506, 0x0e050500, 0x0c060100, 0x0a060600, 0x07050506, 0x05040405]);
            }
            op.extend([0x17050300, 0x08040405, 0x00040400]);
            let data = [10f32.to_bits(), 2f32.to_bits()];
            exact(phase, &op, &data[..if i == 0 { 1 } else { 2 }])?;
        }
        Ok(PirateEntryExit { blend_seconds: f32::from_bits(auto.params[0]), base,
            aim: name.to_owned(), aim_fields: [0x10, 0x28, 0x2c] })
    }
}

#[cfg(test)]
#[test]
#[ignore = "uses the installed original UC1 pirate compiler tables"]
fn uc1_original_pirate_arrival_successor_separates_three_aim_tracks() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc = Dc::default();
    let id = sid("anim-pirate-1p");
    dc.load(id, &std::fs::read(root.join("dc1/anim-pirate-1p.bin"))?)?;
    let graph = Graph::read(&dc, id)?;
    assert_eq!(graph.pirate_birth_info(&dc)?, ([0x10, 0x28, 0x2c], [0.0, 0.5, 0.5]));
    for state in ["s_spawn-ja1-zone1-wave1-jumper1", "s_spawn-ja1-zone1-wave1-jumper2",
        "s_spawn-dive-boat-zone1-wave1-jumper1", "s_spawn-dive-boat-zone1-wave1-jumper2"] {
        let exit = graph.pirate_entry_exit(&dc, sid(state))?;
        assert_eq!(exit.blend_seconds, 0.2);
        assert_eq!(exit.base, "1p-gunout-pose-pirate-front-idle");
        assert_eq!(exit.aim, "1p-gunout-pose-pirate-front-add-aim-all");
        assert_eq!(exit.phases(|field| match field { 0x10 => 0.05, 0x28 => 0.25, 0x2c => 0.75, _ => unreachable!() }, 10.),
            Some([0.05, 0.60, 0.30]));
        assert_eq!(exit.phases(|_| 0.5, 0.), None);
    }
    assert!(graph.pirate_entry_exit(&dc, sid("s_gunout-pose-normal")).is_err());
    Ok(())
}
