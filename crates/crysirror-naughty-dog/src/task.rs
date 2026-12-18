// SPDX-License-Identifier: MPL-2.0
//! The game task graph (`tasks.bin` `*task-graph*`, type `game-task-graph`).
//!
//! The graph is `{node map, node edges}`; a map is `{count, [(name, value)]}`
//! sorted by `StringId` and an edge list `{count, [(from, to)]}` uses the
//! pseudo-tasks `%start` and `%end`. A `game-task-node` is `{name, world,
//! ss-module}` (each as string pointer and `StringId`), its subnode map and
//! subnode edges. A `game-task-subnode` holds name, title, level part
//! (`pak22.txt` level), a combined name, checkpoint data and at +0x28 a
//! `continue` record whose first string names the player's continue
//! spawner and +0x38 the companion's. The subnode's +0x38 is a start
//! lambda, +0x3c its end lambda, and +0x40 its task-manager record ([`Manager`]).
//! At a checkpoint the reverse edge walk finishes strict predecessors,
//! including prior chapters. Their end lambdas can also complete siblings
//! before a join. Enumeration order alone cannot reconstruct these records.
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, HashSet, VecDeque};

mod profile_label;

/// What a subnode presents (+0x40 record `{?, type, flag, params, name
/// string, name}`).
#[derive(Clone, Debug, PartialEq)]
pub enum Manager {
    None,
    /// `TaskManagerPlayMovie`: `movie1/NAME.m2v`.
    PlayMovie(String),
    /// `TaskManagerMessageDialog`: a text catalog key.
    MessageDialog(String),
    /// `TaskManagerMainMenu`.
    MainMenu,
    Other(u32),
}

#[derive(Clone, Debug)]
pub struct Subnode {
    pub name: String,
    pub id: u32,
    /// 7E4518 inserts this original +18 word into the named subnode map.
    full_id: u32,
    /// 41FE48 uses this raw selected-row title key (subnode+0x0c).
    profile_title: u32,
    /// 7E5FE0 / 7E3620 test bit 0x40 (subnode+0x24).
    profile_flags: u32,
    /// `pak22.txt` level of the subnode.
    pub level: String,
    /// Continuation spawners (subnode +0x28: `{string, StringId}` slots):
    /// the player's at +0, allies' (`continue-flynn-…`, `continue-ally-…`,
    /// `continue-rescuer-…`) at +0x10…+0x48 and the camera's at +0x50.
    pub continue_player: Option<String>,
    /// Optional ledge locator in the post-spawn hanging request (not a party member).
    pub continue_grip: Option<u32>,
    pub continue_allies: Vec<String>,
    /// Named actors backed by checkpoint-specific continue spawners. The
    /// canonical role comes from the slot, not the spawner's display name.
    pub continue_roles: Vec<(u32, String)>,
    pub continue_camera: Option<String>,
    /// Optional SsProcess script StringId started by GameTaskSubnodePlay (+0x30).
    pub state_script: Option<u32>,
    pub manager: Manager,
    /// Script lambda run when the subnode starts (+0x38).
    pub on_start: Option<u32>,
    pub on_end: Option<u32>,
    pub address: u32,
}

/// The StringId of a spawner named in the task graph: its name, or a UC3
/// `#xxxxxxxx` StringId.
pub fn spawner_id(name: &str) -> u32 {
    name.strip_prefix('#').and_then(|h| u32::from_str_radix(h, 16).ok()).unwrap_or_else(|| sid(name))
}

impl Subnode {
    /// TaskManagerPlayMovie::start (7EDEF8 → D93B8). The subnode's
    /// manager+8 is not the movie options word; follow manager+12.
    pub(crate) fn movie_options(&self, dc: &Dc) -> Result<u32> {
        if !matches!(self.manager, Manager::PlayMovie(_)) { return Ok(0); }
        // UC3: the manager sits at +0x6c and its parameters lead with the
        // movie name, moving the flags to +0xc.
        let (at, flags) = if dc.uc3 { (0x6c, 0xc) } else { (0x40, 8) };
        let manager = dc.mem.u32(self.address + at)?;
        let params = dc.mem.u32(manager + 12)?;
        if params == 0 { return Ok(0); }
        dc.mem.u32(params + flags)
    }

    /// UC3: the authored running time in seconds (movie parameters +0x14).
    pub(crate) fn uc3_movie_length(&self, dc: &Dc) -> Result<Option<f32>> {
        if !dc.uc3 || !matches!(self.manager, Manager::PlayMovie(_)) { return Ok(None); }
        let params = dc.mem.u32(dc.mem.u32(self.address + 0x6c)? + 12)?;
        if params == 0 { return Ok(None); }
        Ok(Some(dc.mem.f32(params + 0x14)?))
    }

    pub(crate) fn movie_flags(&self, dc: &Dc) -> Result<u32> {
        let f = self.movie_options(dc)?;
        Ok((f & 1) | ((f & 0x1c) >> 1) | ((f & 0x80) >> 3))
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub id: u32,
    pub world: String,
    /// The node's state-script module (`ss-…`).
    pub ss_module: String,
    pub subnodes: Vec<Subnode>,
    /// Subnode ids in `%start`-first order.
    pub order: Vec<u32>,
    /// Subnode `(from, to)` edges.
    pub edges: Vec<(u32, u32)>,
    pub address: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
    node_edges: Vec<(u32,u32)>,
    /// Node ids in `%start`-first order.
    pub order: Vec<u32>,
}

fn string(dc: &Dc, ptr_at: u32) -> Result<String> {
    match dc.mem.u32(ptr_at)? {
        0 => Ok(String::new()),
        p => dc.mem.cstr(p),
    }
}

fn map(dc: &Dc, at: u32) -> Result<Vec<(u32, u32)>> {
    let entries = dc.map_entries(at)?;
    ensure!(entries.len() < 4096, "task map size");
    Ok(entries)
}

/// Breadth-first order of an edge list from `%start`, excluding the
/// pseudo-tasks.
fn order(edges: &[(u32, u32)]) -> Vec<u32> {
    let (start, end) = (sid("%start"), sid("%end"));
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for (a, b) in edges {
        next.entry(*a).or_default().push(*b);
    }
    let (mut out, mut seen, mut queue) = (Vec::new(), HashSet::new(), VecDeque::from([start]));
    while let Some(t) = queue.pop_front() {
        for n in next.get(&t).into_iter().flatten() {
            if seen.insert(*n) {
                if *n != end {
                    out.push(*n);
                }
                queue.push_back(*n);
            }
        }
    }
    out
}

/// Live record and predecessor state, not checkpoint traversal order.
/// 7E40B8 admits Eligible only; 140EFC → 7E4020 also accepts Running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Activation {
    Blocked,
    Eligible,
    Running,
    Complete,
}

impl Graph {
    fn record(dc: &Dc, sub: &Subnode) -> Result<u32> {
        let record = dc.mem.u32(sub.address + 0x1c)?;
        ensure!(record != 0, "missing task runtime record: {}", sub.name);
        dc.mem.u32(record)
    }

    /// Authored hard gates at 7E6488..7E66BC, after 7E63F0 has
    /// published a running task. This is not selection/permission to
    /// write a profile, nor the explicit script auto-save-game gate.
    pub(crate) fn progression_checkpoint_allows_autosave(&self, dc: &Dc, at: (usize, usize)) -> Result<bool> {
        let Some(sub) = self.nodes.get(at.0).and_then(|node| node.subnodes.get(at.1)) else {
            return Ok(false);
        };
        let cp = dc.mem.u32(sub.address + 0x28)?;
        if cp == 0 || dc.mem.u32(cp + 0x68)? & 6 == 0 || dc.mem.u32(sub.address + 0x24)? & 1 != 0 {
            return Ok(false);
        }
        let record = dc.mem.u32(sub.address + 0x1c)?;
        Ok(record != 0 && dc.mem.u32(record)? == 2)
    }

    /// 7EB9D8 / 7EBC30: published ordinary manager and a real +28
    /// continuation. The +8 death-admission bit belongs to the later
    /// 7E9708 receipt, not to the FF9959E6 binding.
    pub(crate) fn primary_death_manager(&self, dc: &Dc, at: (usize, usize)) -> Result<Option<u32>> {
        let Some(sub) = self.nodes.get(at.0).and_then(|node| node.subnodes.get(at.1)) else {
            return Ok(None);
        };
        if sub.manager != Manager::Other(sid("TaskManager")) || sub.continue_player.is_none() {
            return Ok(None);
        }
        let cp = dc.mem.u32(sub.address + 0x28)?;
        if cp == 0 || dc.mem.u32(cp + 0x68)? & 6 == 0 || Self::record(dc, sub)? != 2 {
            return Ok(None);
        }
        let manager = dc.mem.u32(sub.address + 0x40)?;
        Ok((manager != 0).then_some(manager))
    }

    /// Direct self-retry only: 7E17B8 tests the authored continue flags
    /// before 7E53C8 can clear the running record with reason 0. Earlier
    /// checkpoint search and persistent/special task managers are separate.
    pub(crate) fn current_retry_record(&self, dc: &Dc, at: (usize, usize)) -> Result<Option<u32>> {
        let Some(sub) = self.nodes.get(at.0).and_then(|node| node.subnodes.get(at.1)) else {
            return Ok(None);
        };
        if sub.manager != Manager::Other(sid("TaskManager"))
            || sub.profile_flags & 0x1001 != 0 || sub.continue_player.is_none()
        {
            return Ok(None);
        }
        let cp = dc.mem.u32(sub.address + 0x28)?;
        if cp == 0 || dc.mem.u32(cp + 0x68)? & 6 == 0 { return Ok(None); }
        let record = dc.mem.u32(sub.address + 0x1c)?;
        Ok((record != 0 && dc.mem.u32(record)? == 2).then_some(record))
    }

    /// 7E15D8 (incoming) → E01590 / 7E1B78 tests current records for
    /// equality to 3, independently for every parent. At %start,
    /// 7E1428 → E01560 / 7E1858 continues at the previous node's %end.
    /// Do not collapse a fork to the one arm with a player spawner.
    pub(crate) fn activation(&self, dc: &Dc, at: (usize, usize)) -> Result<Activation> {
        let sub = &self.nodes[at.0].subnodes[at.1];
        match Self::record(dc, sub)? {
            2 => return Ok(Activation::Running),
            3 => return Ok(Activation::Complete),
            _ => {}
        }
        let mut pending = vec![(at.0, sub.id)];
        let mut visited = HashSet::new();
        while let Some((idx, target)) = pending.pop() {
            if !visited.insert((idx, target)) { continue; }
            let node = &self.nodes[idx];
            for &(parent, _) in node.edges.iter().filter(|(_, end)| *end == target) {
                if parent == sid("%start") || parent == sid("%end") {
                    for &(previous, _) in self.node_edges.iter().filter(|(_, end)| *end == node.id) {
                        if let Some(j) = self.nodes.iter().position(|n| n.id == previous) {
                            pending.push((j, sid("%end")));
                        }
                    }
                } else if let Some(pred) = node.subnodes.iter().find(|p| p.id == parent)
                    && Self::record(dc, pred)? != 3
                {
                    return Ok(Activation::Blocked);
                }
            }
        }
        Ok(Activation::Eligible)
    }

    fn named_subnode(&self, full: u32) -> Result<Option<(usize, usize)>> {
        ensure!(!self.nodes.is_empty(), "no registered task graph");
        let mut matches = self.nodes.iter().enumerate().flat_map(|(i,n)|
            n.subnodes.iter().enumerate().filter_map(move |(j,s)| (s.full_id == full).then_some((i,j))));
        let at = matches.next();
        ensure!(matches.next().is_none(), "ambiguous named subnode");
        Ok(at)
    }

    /// 7E6DE8: a running task is true, a completed one false; a
    /// not-yet-running task reads every immediate prerequisite.
    /// No initialized graph is unknown, not a proven negative.
    pub(crate) fn named_subnode_open(&self, dc: &Dc, full: u32) -> Result<bool> {
        let Some(at) = self.named_subnode(full)? else { return Ok(false); };
        Ok(matches!(self.activation(dc, at)?, Activation::Running | Activation::Eligible))
    }

    /// 7E6D70 -> 7E0C28: one registered full key, one live record. Only
    /// status 3 is complete; there is deliberately no prerequisite check.
    pub(crate) fn named_subnode_complete(&self, dc: &Dc, full: u32) -> Result<bool> {
        let Some((node, subnode)) = self.named_subnode(full)? else { return Ok(false); };
        Ok(Self::record(dc, &self.nodes[node].subnodes[subnode])? == 3)
    }

    pub fn read(dc: &Dc) -> Result<Self> {
        let g = *dc.symbols.get(&sid("*task-graph*")).context("tasks module is not loaded")?;
        ensure!(dc.mem.type_of(g)? == sid("game-task-graph"), "*task-graph* type");
        if dc.uc3 {
            return Self::read_uc3(dc, g);
        }
        let mut nodes = Vec::new();
        for (id, n) in map(dc, dc.mem.u32(g)?)? {
            let mut subnodes = Vec::new();
            for (sid_, s) in map(dc, dc.mem.u32(n + 0x18)?)? {
                let cont = dc.mem.u32(s + 0x28)?;
                let opt = |at: u32| -> Result<Option<String>> { Ok(if cont == 0 { None } else { Some(string(dc, cont + at)?).filter(|s| !s.is_empty()) }) };
                let manager = match dc.mem.u32(s + 0x40)? {
                    0 => Manager::None,
                    r => match dc.mem.u32(r + 4)? {
                        t if t == sid("none") => Manager::None,
                        t if t == sid("TaskManagerPlayMovie") => Manager::PlayMovie(string(dc, r + 0x10)?),
                        t if t == sid("TaskManagerMessageDialog") => Manager::MessageDialog(string(dc, r + 0x10)?),
                        t if t == sid("TaskManagerMainMenu") => Manager::MainMenu,
                        t => Manager::Other(t),
                    },
                };
                let callback = |offset| -> Result<Option<u32>> {
                    let lambda = dc.mem.u32(s + offset)?;
                    if lambda == 0 { return Ok(None); }
                    ensure!(dc.mem.type_of(lambda)? == crate::dc::TYPE_SCRIPT_LAMBDA, "invalid task callback at +{offset:#x}");
                    Ok(Some(lambda))
                };
                // 579790..579808: after player creation, bit 3 requests
                // 791956B2 with the alternate locator SID (+0x0c), or the
                // player locator SID (+4) when that slot is empty.
                let continue_grip = if cont != 0 && dc.mem.u32(cont + 0x68)? & 8 != 0 {
                    let alternate = dc.mem.u32(cont + 0x0c)?;
                    Some(if alternate != 0 { alternate } else { dc.mem.u32(cont + 4)? })
                        .filter(|&id| id != 0)
                } else { None };
                let mut continue_roles = Vec::new();
                // In tasks.bin the +0x20 slot holds Elena and +0x28 Chloe.
                // Both also contain generically named "continue-ally" spawners.
                // +0x48 supplies Flynn: all 24 museum cast records use continue-flynn-*;
                // the later gompa-tunnel-with-flynn uses a generic ally spawner.
                for (offset, role) in [(0x20, "elena"), (0x28, "chloe"), (0x38, "rescuer"), (0x48, "flynn")] {
                    if let Some(spawner) = opt(offset)? { continue_roles.push((sid(role), spawner)); }
                }
                subnodes.push(Subnode { name: string(dc, s)?, id: sid_, full_id: dc.mem.u32(s + 0x18)?, profile_title: dc.mem.u32(s + 0x0c)?, profile_flags: dc.mem.u32(s + 0x24)?, level: string(dc, s + 0x10)?, continue_player: opt(0)?, continue_grip, continue_allies: (0x10..=0x48).step_by(8).map(opt).collect::<Result<Vec<_>>>()?.into_iter().flatten().collect(), continue_roles, continue_camera: opt(0x50)?, state_script: Some(dc.mem.u32(s + 0x30)?).filter(|v| *v != 0), manager, on_start: callback(0x38)?, on_end: callback(0x3c)?, address: s });
            }
            let edges = map(dc, dc.mem.u32(n + 0x1c)?)?;
            nodes.push(Node { name: string(dc, n)?, id, world: string(dc, n + 8)?, ss_module: string(dc, n + 0x10)?, subnodes, order: order(&edges), edges, address: n });
        }
        let edges = map(dc, dc.mem.u32(g + 4)?)?;
        Ok(Self { nodes, order: order(&edges), node_edges:edges })
    }

    /// UC3 layout. A node is `{name, StringId, world, StringId, subnode
    /// map, subnode edges, 0}` (no state-script module). A subnode is 0x80
    /// bytes: `{name, StringId, ?, level, StringId, ...}` with a `continue`
    /// record at +0x54 whose first word is the player spawner's StringId
    /// (UC2 stores names). Spawners named only by StringId are kept as
    /// `#xxxxxxxx` ([`spawner_id`]). Start/end lambdas are at +0x64/+0x68
    /// and the manager record at +0x6c; the lambda at +0x60 (two subnodes),
    /// allies and camera are not mapped yet.
    fn read_uc3(dc: &Dc, g: u32) -> Result<Self> {
        let mut nodes = Vec::new();
        for (id, n) in map(dc, dc.mem.u32(g)?)? {
            let mut subnodes = Vec::new();
            for (sid_, s) in map(dc, dc.mem.u32(n + 0x10)?)? {
                let cont = dc.mem.u32(s + 0x54)?;
                let has_continue = cont != 0 && dc.mem.type_of(cont)? == sid("continue");
                let player = if has_continue { dc.mem.u32(cont)? } else { 0 };
                // UC3 stores packed spawner StringIds. In pub-upstairs +20/+24
                // resolve to npc-sullivan-21 and npc-cutter-1 respectively.
                let mut continue_roles = Vec::new();
                if has_continue {
                    for (offset, role) in [(0x20, "sullivan"), (0x24, "cutter")] {
                        let id = dc.mem.u32(cont + offset)?;
                        if id != 0 { continue_roles.push((sid(role), format!("#{id:08x}"))); }
                    }
                }
                // The manager record (+0x6c) keeps the UC2 type word (+4). A movie
                // names `{name, title key, title StringId}` at +0xc; a
                // dialog holds only its message `StringId` (+0x10).
                let manager = match dc.mem.u32(s + 0x6c)? {
                    0 => Manager::None,
                    r => match dc.mem.u32(r + 4)? {
                        t if t == sid("none") => Manager::None,
                        t if t == sid("TaskManagerPlayMovie") => Manager::PlayMovie(match dc.mem.u32(r + 0xc)? {
                            0 => String::new(),
                            movie => string(dc, movie)?,
                        }),
                        t if t == sid("TaskManagerMessageDialog") => Manager::MessageDialog(format!("#{:08x}", dc.mem.u32(r + 0x10)?)),
                        t if t == sid("TaskManagerMainMenu") => Manager::MainMenu,
                        t => Manager::Other(t),
                    },
                };
                // Start and end lambdas sit before the manager, as in UC2
                // (+0x38/+0x3c before +0x40).
                let callback = |offset| -> Result<Option<u32>> {
                    let lambda = dc.mem.u32(s + offset)?;
                    if lambda == 0 { return Ok(None); }
                    ensure!(dc.mem.type_of(lambda)? == crate::dc::TYPE_SCRIPT_LAMBDA, "invalid UC3 task callback at +{offset:#x}");
                    Ok(Some(lambda))
                };
                subnodes.push(Subnode {
                    name: string(dc, s)?, id: sid_, full_id: sid_, profile_title: dc.mem.u32(s + 8)?, profile_flags: 0,
                    level: string(dc, s + 0x0c)?, continue_player: (player != 0).then(|| format!("#{player:08x}")),
                    continue_grip: None, continue_allies: continue_roles.iter().map(|(_, name)| name.clone()).collect(),
                    continue_roles, continue_camera: None,
                    state_script: None, manager, on_start: callback(0x64)?, on_end: callback(0x68)?, address: s,
                });
            }
            let edges = map(dc, dc.mem.u32(n + 0x14)?)?;
            // The node's state scripts live in `ss-NODE` (`ss-london`).
            let name = string(dc, n)?;
            nodes.push(Node { ss_module: format!("ss-{name}"), name, id, world: string(dc, n + 8)?, subnodes, order: order(&edges), edges, address: n });
        }
        let edges = map(dc, dc.mem.u32(g + 4)?)?;
        Ok(Self { nodes, order: order(&edges), node_edges: edges })
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn find_in_node(&self, chapter: u32, subnode: u32) -> Option<(usize, usize)> {
        let i = self.nodes.iter().position(|n| n.id == chapter)?;
        Some((i, self.nodes[i].subnodes.iter().position(|s| s.id == subnode)?))
    }

    /// Notebook/checkpoint order from the authored graph, preserving the chapter
    /// for repeated subnode names (notably the two visits to the train wreck).
    pub fn ordered_subnodes(&self) -> Vec<(usize, usize)> {
        self.order.iter().filter_map(|id| self.nodes.iter().position(|n| n.id == *id))
            .flat_map(|i| self.nodes[i].order.iter().filter_map(move |id|
                self.nodes[i].subnodes.iter().position(|s| s.id == *id).map(|j| (i, j))))
            .collect()
    }

    /// `(node, subnode)` of a subnode name.
    pub fn find(&self, subnode: u32) -> Option<(usize, usize)> {
        self.nodes.iter().enumerate().find_map(|(i, n)| n.subnodes.iter().position(|s| s.id == subnode).map(|j| (i, j)))
    }

    /// The first subnode of a node in task order.
    pub fn first(&self, node: usize) -> Option<usize> {
        let n = &self.nodes[node];
        n.order.iter().find_map(|id| n.subnodes.iter().position(|s| s.id == *id))
    }

    fn predecessors(edges:&[(u32,u32)], current:u32)->HashSet<u32> {
        let mut parents:HashMap<u32,Vec<u32>>=HashMap::new();
        for &(a,b) in edges {parents.entry(b).or_default().push(a);}
        let mut out=HashSet::new();let mut visit=vec![current];
        while let Some(node)=visit.pop(){for &p in parents.get(&node).into_iter().flatten(){
            if p!=current && out.insert(p){visit.push(p);}
        }}
        out
    }

    /// Rebuild original task records for a checkpoint. Traversal listing
    /// order is not a timeline: a short parallel AI arm can reach a join
    /// before the middle of the long foreground arm has been enumerated.
    pub(crate) fn completed_at(&self, (node,sub):(usize,usize))->HashSet<(usize,usize)> {
        let n=&self.nodes[node];
        let chapters=Self::predecessors(&self.node_edges,n.id);
        let earlier=Self::predecessors(&n.edges,n.subnodes[sub].id);
        self.nodes.iter().enumerate().flat_map(|(i,g)|{
            let chapter=chapters.contains(&g.id);
            let earlier=&earlier;
            g.subnodes.iter().enumerate().filter_map(move |(j,s)|
                (chapter || (i==node && earlier.contains(&s.id))).then_some((i,j)))
        }).collect()
    }

    /// Restore the parallel side effects of skipped task-end callbacks.
    /// 7E5058 calls 7E15D8 with E01788 → 7E6384 → 7E6108(task,0).
    /// The zero is *not* a veto: +3C still runs at 7E6220. The task-only
    /// closures call script-funcs' 81A97A4C, which finds a chapter-qualified
    /// subnode and completes it even without a running process (13F5E4).
    /// Use the real two lambdas and the VM; collect only their record writes.
    /// A checkpoint does not own the previous world's entities or processes.
    /// Do not run unrelated cutscene/world end scripts in this projection.
    pub(crate) fn restored_sides(
        &self,
        dc: &mut Dc,
        here: (usize, usize),
        completed: &HashSet<(usize, usize)>,
    ) -> Result<HashSet<(usize, usize)>> {
        use crate::script::{MAX_ARGS, Natives, Outcome, Status, Thread};
        const COMPLETE_BY_NAME: u32 = 0x81a9_7a4c;
        struct Calls<'a> {
            graph: &'a Graph,
            found: Option<(usize, usize)>,
            target: Option<(usize, usize)>,
            failed: bool,
        }
        impl Natives for Calls<'_> {
            fn lookup(&self, name: u32) -> Option<u32> {
                if name == sid("task-find") { Some(0) }
                else if name == sid("task-subnode-complete") { Some(1) }
                else { None }
            }
            fn call(&mut self, _: &mut Dc, id: u32, a: &[u32; MAX_ARGS], n: u32) -> Result<(u32, Status)> {
                let address = |(i,j): (usize,usize)| self.graph.nodes[i].subnodes[j].address;
                match (id,n) {
                    (0,2) => {
                        self.found = self.graph.find_in_node(a[0],a[1]);
                        Ok((self.found.map_or(0,address), Status::Continue))
                    }
                    (1,1) => {
                        self.target = self.found.filter(|&at| address(at)==a[0]);
                        Ok((0, Status::Continue))
                    }
                    _ => Ok((0, Status::Abort)),
                }
            }
            fn error(&mut self, _: String) { self.failed = true; }
        }
        let mut sides = HashSet::new();
        if !dc.symbols.contains_key(&COMPLETE_BY_NAME) { return Ok(sides); }
        let node = &self.nodes[here.0];
        for (j,sub) in node.subnodes.iter().enumerate() {
            if !completed.contains(&(here.0,j)) { continue; }
            let Some(end) = sub.on_end else { continue };
            let statics = dc.mem.u32(end+4)?;
            if statics == 0 || dc.mem.u32(statics)? != COMPLETE_BY_NAME { continue; }
            let mut calls = Calls { graph:self, found:None, target:None, failed:false };
            let outcome = Thread::new(dc,end,&[sub.address,0])?.run_immediate(dc,&mut calls)?;
            if calls.failed || !matches!(outcome,Outcome::Returned(_)) { continue; }
            let Some((i,k)) = calls.target else { continue };
            if i!=here.0 || k==here.1 { continue; }
            // 7E6108 recursively walks the target's own predecessors too.
            let id = node.subnodes[k].id;
            let parents = Self::predecessors(&node.edges,id);
            for (idx,side) in node.subnodes.iter().enumerate() {
                if (side.id==id || parents.contains(&side.id)) &&
                   idx!=here.1 && !completed.contains(&(i,idx)) {
                    sides.insert((i,idx));
                }
            }
        }
        Ok(sides)
    }

    /// Whether a foreground checkpoint has already completed this task.
    pub fn before(&self, sub: (usize, usize), current: (usize, usize)) -> bool {
        self.completed_at(current).contains(&sub)
    }

    /// Concurrent script-only arms of a fork while this foreground subnode is
    /// between the fork and its join. They have no player continue or presentation
    /// manager but can name a level already resident in the foreground. The movie leading into the Shambhala courtyard
    /// forks into the pre-combat checkpoint AND a region-addressable AI process.
    /// Reconstructing this scope also works when resuming the checkpoint.
    pub(crate) fn parallel_scripts(&self, (node, sub): (usize, usize)) -> Vec<(usize, usize)> {
        let n = &self.nodes[node];
        let here = n.subnodes[sub].id;
        let earlier=Self::predecessors(&n.edges,here);
        let mut result = Vec::new();
        for (j, side) in n.subnodes.iter().enumerate() {
            // A parallel process may name a resident level (retail train-wreck
            // weather and warzone AI do). The absence of a continue spawner,
            // not an empty level name, distinguishes these from a foreground
            // checkpoint. The owner checks residency before starting it.
            if j == sub || side.continue_player.is_some() || side.manager != Manager::None ||
                side.state_script.is_none() || side.on_start.is_some() || side.on_end.is_some() { continue; }
            let joins: HashSet<_> = n.edges.iter().filter(|(a, _)| *a == side.id).map(|(_, b)| *b).collect();
            if joins.is_empty() || joins.contains(&here) || !joins.is_disjoint(&earlier) { continue; }
            let parents: HashSet<_> = n.edges.iter().filter(|(_, b)| *b == side.id).map(|(a, _)| *a).collect();
            let mut queue: VecDeque<_> = n.edges.iter().filter(|(a, b)| parents.contains(a) && *b != side.id)
                .map(|(_, b)| *b).collect();
            let mut visited = HashSet::new();
            while let Some(id) = queue.pop_front() {
                if id == side.id || joins.contains(&id) || !visited.insert(id) { continue; }
                if id == here { result.push((node,j)); break; }
                queue.extend(n.edges.iter().filter(|(a, _)| *a == id).map(|(_, b)| *b));
            }
        }
        result
    }

    /// The subnode that follows `at`: among its successors (subnodes run
    /// in parallel after a fork, such as weather tasks) the first with a
    /// continue spawner, else the first; at the node's `%end` the first
    /// subnode of the next node.
    pub fn next(&self, (node, sub): (usize, usize)) -> Option<(usize, usize)> {
        let n = &self.nodes[node];
        let id = n.subnodes[sub].id;
        let successors: Vec<usize> = n.edges.iter().filter(|(a, _)| *a == id).filter_map(|(_, b)| n.subnodes.iter().position(|s| s.id == *b)).collect();
        if let Some(j) = successors.iter().find(|j| n.subnodes[**j].continue_player.is_some()).or(successors.first()) {
            return Some((node, *j));
        }
        let at = self.order.iter().position(|x| *x == n.id)?;
        self.order[at + 1..].iter().find_map(|x| {
            let i = self.nodes.iter().position(|y| y.id == *x)?;
            Some((i, self.first(i)?))
        })
    }
}
