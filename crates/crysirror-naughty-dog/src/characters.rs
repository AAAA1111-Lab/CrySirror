// SPDX-License-Identifier: MPL-2.0
//! Character package lists of `dc1.psarc/spawn-character.bin`.
//!
//! `*dev-spawn-characters*` is `{count, array}` of 0x14-byte entries
//! `{name, StringId, spawn info, packages, models}`; both lists are
//! `{count, array of {string, StringId}}`. Packages name the skeleton
//! (`elena-base`, `flynn-base`, `npc-normal-base`), the animation packages
//! (`anim-elena`) and weapons (`pistol-base`, `beretta-pistol`); models are
//! the art groups (`elena-winter`). The player's entry lists only
//! `anim-proto-multiplayer`: its models (`hero-…`) use the rig in
//! `proto.pak`.
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};

#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    pub name: String,
    pub packages: Vec<String>,
    pub models: Vec<String>,
}

/// UC3 looks.bin. A fixed look names exact foreground sections, often
/// distributed over several shared packages. The rig belongs to the look.
#[derive(Clone, Debug)]
pub(crate) struct FixedLook {
    pub base: String,
    pub packages: Vec<String>,
    pub parts: Vec<u32>,
}

pub(crate) fn fixed_looks(bytes: &[u8]) -> Result<std::collections::HashMap<u32, FixedLook>> {
    let mut dc = Dc::default();
    dc.uc3 = true;
    let module = dc.load(sid("looks"), bytes)?.clone();
    let m = &dc.mem;
    let mut out = std::collections::HashMap::new();
    'look: for (_, row) in module.entries {
        if row == 0 || m.type_of(row)? != sid("look") { continue; }
        let key = m.u32(row)?;
        let rig = m.u32(row + 4)?;
        let list = m.u32(row + 0xc)?;
        let packs = m.u32(row + 0x10)?;
        let count = m.u32(row + 0x14)? >> 24;
        if count == 0 || list == 0 || packs == 0 || rig == sid("proto") { continue; }
        let mut parts = Vec::new();
        for i in 0..count {
            let part = m.u32(list + 4 * i)?;
            // Do not treat alternative/conditional selections as fixed parts.
            if part == 0 || m.type_of(part)? != 0xa9a1_0760 || m.u32(part)? != 0
                || m.bytes(part + 8, 20)?.iter().any(|&v| v != 0) {
                continue 'look;
            }
            parts.push(m.u32(part + 4)?);
        }
        let n = m.u32(packs)?;
        ensure!(n <= 1024, "ND look package count");
        let array = m.u32(packs + 4)?;
        let mut packages = Vec::new();
        for i in 0..n {
            let entry = array + 8 * i;
            let name = m.cstr(m.u32(entry)?)?;
            if sid(&name) != m.u32(entry + 4)? { continue 'look; }
            packages.push(name);
        }
        if let Some(base) = packages.iter().find(|name| sid(name) == rig) {
            out.insert(key, FixedLook { base: base.clone(), packages, parts });
        }
    }
    Ok(out)
}

/// The two mutable zero-randomize branch nodes the London office actors
/// can share with other original looks. Preserve the group identity, not
/// a hand-picked outfit from the byte initially stored in each node.
pub(crate) const LONDON_OFFICE_LOOK: &str = "eurothug-pistol-auto-random-melee";
pub(crate) const LONDON_MELEE_LOOK: &str = "eurothug-random-melee";

#[derive(Clone, Debug)]
pub(crate) struct LondonLook {
    pub prepared: FixedLook,
    pub melee_core: FixedLook,
    pub chateau_guard_core: Option<FixedLook>,
    pub cursors: [u8; 3],
    pub options: [Vec<u32>; 3],
    pub users: HashMap<u32, [bool; 3]>,
}

pub(crate) fn london_office_look(bytes: &[u8]) -> Result<Option<LondonLook>> {
    let mut dc = Dc::default();
    dc.uc3 = true;
    let module = dc.load(sid("looks"), bytes)?.clone();
    let Some((key, row)) = module.entries.iter().copied().find(|(name,_)|*name==sid(LONDON_OFFICE_LOOK)) else {return Ok(None)};
    let m = &dc.mem;
    let base = "npc-normal-base";
    ensure!(m.type_of(row)?==sid("look") && m.u32(row)?==key && m.u32(row+4)?==sid(base)
        && m.u32(row+0x14)?==0x0200_0000, "unsupported London office look root");
    let list=m.u32(row+0xc)?;
    let melee_key=sid(LONDON_MELEE_LOOK);
    let (_, melee)=module.entries.iter().copied().find(|(name,_)|*name==melee_key)
        .context("authored London melee core look")?;
    ensure!(m.type_of(melee)?==sid("look") && m.u32(melee)?==melee_key && m.u32(melee+4)?==sid(base)
        && m.u32(melee+0x14)?==0x0300_0000, "unsupported London melee look root");
    let melee_list=m.u32(melee+0xc)?;
    ensure!(m.u32(list)?==m.u32(melee_list+4)?, "original shared head node");
    let groups: [(u32,u32, &[&str]);3] = [
        (m.u32(list)?,0xffe3_14d3,&["eurothug-head-a","eurothug-head-b","eurothug-head-c","eurothug-head-d"]),
        (m.u32(list+4)?,0x91f8_f26c,&["eurothug-body-h","eurothug-body-j"]),
        (m.u32(melee_list+8)?,0xf9ff_673a,&["eurothug-body-a","eurothug-body-b","eurothug-body-c",
            "eurothug-body-d","eurothug-body-e","eurothug-body-f","eurothug-body-g"]),
    ];
    let mut options: [Vec<u32>;3]=Default::default();
    let mut cursors=[0;3];
    let mut shared=[0;3];
    for (i,(group,tag,expected)) in groups.into_iter().enumerate() {
        shared[i]=group;
        ensure!(m.type_of(group)?==0xa9a1_0760 && m.u32(group)?==tag
            && m.u32(group+4)?==0 && m.u32(group+8)?==0 && m.u32(group+0xc)?==0
            && m.u32(group+0x14)? & 0xffff_00ff==((expected.len() as u32)<<16)
            && m.u32(group+0x18)?==0, "unsupported London look selection mask");
        let branches=m.u32(group+0x10)?;
        // BCAS25009 839710 -> 839730 and 9DDC48 -> 9DDC68: a
        // zero word +18 takes the stored byte +16 modulo child count.
        cursors[i]=((m.u32(group+0x14)?>>8)&0xff) as u8;
        for (j, label) in expected.iter().enumerate() {
            let child=m.u32(branches+4*j as u32)?;
            let asset=m.u32(child+4)?;
            ensure!(m.type_of(child)?==0xa9a1_0760 && m.u32(child)?==0 && asset==sid(label)
                && m.bytes(child+8,20)?.iter().all(|&b|b==0), "unsupported London look child");
            options[i].push(asset);
        }
    }
    let packs=m.u32(row+0x10)?;
    let keys=m.u32(packs+4)?;
    let expected=[base,"anim-soldier-base","anim-soldier-combat","anim-soldier-melee",
        "anim-eurothug","eurothug-body-full-all","eurothug-heads-all"];
    ensure!(m.u32(packs)?==expected.len() as u32,"unsupported London look packages");
    let mut packages=Vec::new();
    for (i,name) in expected.into_iter().enumerate() {
        let item=keys+8*i as u32;
        let text=m.cstr(m.u32(item)?)?;
        let melee_packs=m.u32(melee+0x10)?;
        let second=m.u32(melee_packs+4)?+8*i as u32;
        ensure!(m.u32(melee_packs)?==expected.len() as u32 && text==name
            && m.u32(item+4)?==sid(name) && m.cstr(m.u32(second)?)?==name
            && m.u32(second+4)?==sid(name),"unsupported London look package identity");
        packages.push(text);
    }
    let mut users=HashMap::new();
    for &(_, other) in &module.entries {
        if other==0 || m.type_of(other)?!=sid("look") { continue; }
        let children=m.u32(other+0xc)?;
        let count=m.u32(other+0x14)? >> 24;
        if children==0 {continue;}
        let mut mask=[false;3];
        for i in 0..count {
            let child=m.u32(children+4*i)?;
            for (slot, node) in shared.into_iter().enumerate() {
                if child==node {
                    ensure!(!mask[slot],"duplicated London shared appearance group");
                    mask[slot]=true;
                }
            }
        }
        if mask!=[false;3] { users.insert(m.u32(other)?,mask); }
    }
    ensure!(users.len()==5 && users.get(&key)==Some(&[true,true,false])
        && users.get(&melee_key)==Some(&[true,false,true]), "London branch alias census");
    let chateau_key = sid("eurothug-random");
    let chateau_guard_core = module.entries.iter().find(|(key,_)| *key==chateau_key)
        .map(|&(_,at)| -> Result<FixedLook> {
            let fields = m.u32(at+0xc)?;
            ensure!(m.type_of(at)?==sid("look") && m.u32(at)?==chateau_key && m.u32(at+4)?==sid(base)
                && m.u32(at+0x14)?==0x0300_0000
                && m.u32(fields)?==m.u32(melee_list)?
                && m.u32(fields+4)?==shared[0] && m.u32(fields+8)?==shared[2]
                && users.get(&chateau_key)==Some(&[true,false,true]), "Chateau guard look does not share original core");
            let list = m.u32(at+0x10)?;
            let rows = m.u32(list+4)?;
            let expected = [base, "anim-soldier-base", "anim-soldier-combat", "anim-soldier-melee",
                "anim-soldier-reaction", "anim-eurothug", "eurothug-body-full-all", "eurothug-heads-all"];
            ensure!(m.u32(list)? as usize==expected.len(), "Chateau guard resident rig bank count");
            for (i,name) in expected.into_iter().enumerate() {
                let r=rows+8*i as u32;
                ensure!(m.cstr(m.u32(r)?)?==name && m.u32(r+4)?==sid(name), "Chateau guard resident rig bank");
            }
            // The optional random attachment node is outside this basic
            // movement slice. Equip neither an arbitrary hat nor a weapon.
            Ok(FixedLook { base:base.into(), packages:expected.into_iter().map(str::to_owned).collect(),
                parts:options[0].iter().chain(&options[2]).copied().collect() })
        }).transpose().ok().flatten();
    let parts=options[0].iter().chain(&options[1]).copied().collect();
    // The independently randomized optional hat node is not replaced
    // with a guessed asset. The ordinary rig, head and body are certain.
    let melee_parts=options[0].iter().chain(&options[2]).copied().collect();
    Ok(Some(LondonLook {prepared:FixedLook{ base:base.into(), packages:packages.clone(),parts },
        melee_core:FixedLook{base:base.into(),packages,parts:melee_parts},chateau_guard_core,options,cursors,users}))
}

pub(crate) const VICTORIAN_FIRST_PASS_LOOK: &str = "agent-base-light-random-no-glasses";
pub(crate) const VICTORIAN_FIRST_PASS_ANIM: &str = "anim-victorian-station";
pub(crate) const VICTORIAN_FIRST_PASS_CLIPS: [&str; 4] = [
    "ldn-vic-station-drake-into-forced-cover-end-npc-a",
    "ldn-vic-station-drake-into-forced-cover-end-npc-b",
    "ldn-vic-station-drake-into-forced-cover-npc-a",
    "ldn-vic-station-drake-into-forced-cover-npc-b",
];
pub(crate) const VICTORIAN_TRAINING_ENEMY_CLIPS: [&str; 2] = [
    "ldn-vic-station-hands-up-enemy",
    "ldn-vic-station-hands-up-idle-enemy",
];

#[derive(Clone, Debug)]
pub(crate) struct VictorianLook {
    pub prepared: FixedLook,
    pub head_cursor: u8,
    pub head_options: [u32; 5],
    pub users: std::collections::HashSet<u32>,
}

impl VictorianLook {
    pub(crate) fn body() -> u32 { sid("agent-a") }

    pub(crate) fn read(bytes: &[u8]) -> Result<Option<Self>> {
        let mut dc = Dc::default();
        dc.uc3 = true;
        let module = dc.load(sid("looks"), bytes)?.clone();
        let key = sid(VICTORIAN_FIRST_PASS_LOOK);
        let Some((_, row)) = module.entries.iter().copied().find(|(name, _)| *name == key) else {
            return Ok(None);
        };
        let m = &dc.mem;
        let base = "npc-normal-base";
        ensure!(m.type_of(row)? == sid("look") && m.u32(row)? == key
            && m.u32(row + 4)? == sid(base) && m.u32(row + 0x14)? == 0x0200_0000,
            "unsupported station Enforcer look");
        let list = m.u32(row + 0xc)?;
        let body = m.u32(list)?;
        let head = m.u32(list + 4)?;
        for (group, tag, len, mode) in [(body, 0x942c_4de4, 1, 1), (head, 0xda13_446c, 5, 0)] {
            ensure!(m.type_of(group)? == 0xa9a1_0760 && m.u32(group)? == tag
                && (4..=12).step_by(4).all(|i| m.u32(group + i).ok() == Some(0))
                && m.u32(group + 0x14)? & 0xffff_00ff == len << 16
                && m.u32(group + 0x18)? == mode, "unsupported station appearance group");
        }
        let child = |group, index, section| -> Result<()> {
            let children = m.u32(group + 0x10)?;
            let part = m.u32(children + 4 * index)?;
            ensure!(m.type_of(part)? == 0xa9a1_0760 && m.u32(part)? == 0 && m.u32(part + 4)? == section
                && m.bytes(part + 8, 20)?.iter().all(|&b| b == 0), "unsupported station appearance option");
            Ok(())
        };
        child(body, 0u32, Self::body())?;
        let head_options = ["agent-head-a", "agent-head-b", "agent-head-c", "agent-head-d", "agent-head-e"].map(sid);
        for (index, section) in head_options.into_iter().enumerate() {
            child(head, index as u32, section)?;
        }
        let pack_ptr = m.u32(row + 0x10)?;
        let packs = m.u32(pack_ptr + 4)?;
        let expected = [base, "agent-all", "agent-head-all", "agent-misc-all", "anim-soldier-base",
            "anim-soldier-combat", "anim-soldier-melee", "anim-soldier-reaction", "anim-enforcer"];
        ensure!(m.u32(pack_ptr)? as usize == expected.len(), "station look package count");
        let mut packages = Vec::new();
        for (i, name) in expected.into_iter().enumerate() {
            let at = packs + 8 * i as u32;
            let text = m.cstr(m.u32(at)?)?;
            ensure!(text == name && m.u32(at + 4)? == sid(name), "station look package mismatch");
            packages.push(text);
        }
        let mut users = std::collections::HashSet::new();
        for (_, row) in module.entries {
            if row == 0 || m.type_of(row)? != sid("look") { continue; }
            let list = m.u32(row + 0xc)?;
            if list == 0 { continue; }
            let count = m.u32(row + 0x14)? >> 24;
            let mut shared = false;
            for i in 0..count {
                if m.u32(list + i * 4)? == head {
                    ensure!(!shared, "duplicate shared station head node");
                    shared = true;
                }
            }
            if shared { users.insert(m.u32(row)?); }
        }
        let expected_users = [VICTORIAN_FIRST_PASS_LOOK, "agent-base-light-random", "agent-base-light-random-coop",
            "agent-base-medium-grappler-coop", "agent-base-past-random"];
        ensure!(users.len() == expected_users.len() && expected_users.into_iter().all(|name| users.contains(&sid(name))),
            "station look shared-node users changed");
        let parts = std::iter::once(Self::body()).chain(head_options).collect();
        Ok(Some(Self {
            prepared: FixedLook { base: base.into(), packages, parts },
            head_cursor: ((m.u32(head + 0x14)? >> 8) & 0xff) as u8, head_options, users,
        }))
    }

    pub(crate) fn elect_head(&mut self, look: u32) -> Option<u32> {
        self.users.get(&look)?;
        // Enforcer vtable +188 (82756C) reaches the shared 839670
        // implementation. 839730 uses byte +16, 8397BC advances it.
        let slot = usize::from(self.head_cursor) % self.head_options.len();
        self.head_cursor = self.head_cursor.wrapping_add(1);
        Some(self.head_options[slot])
    }
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Character>> {
    let mut dc = Dc::default();
    let module = dc.load(sid("spawn-character"), bytes)?.clone();
    let m = &dc.mem;
    let root = module.entries.iter().find(|(n, _)| *n == sid("*dev-spawn-characters*")).map(|(_, a)| *a).context("spawn-character.bin without *dev-spawn-characters*")?;
    let text = |at: u32| -> String { m.u32(at).ok().filter(|p| *p != 0).and_then(|p| m.cstr(p).ok()).unwrap_or_default() };
    let list = |at: u32| -> Result<Vec<String>> {
        if at == 0 {
            return Ok(Vec::new());
        }
        let n = m.u32(at)?;
        ensure!(n <= 1024, "ND character list size");
        let a = m.u32(at + 4)?;
        Ok((0..n).map(|i| text(a + 8 * i)).filter(|s| !s.is_empty()).collect())
    };
    let count = m.u32(root)?;
    ensure!(count <= 1024, "ND character count");
    let array = m.u32(root + 4)?;
    (0..count)
        .map(|i| {
            let e = array + 0x14 * i;
            Ok(Character { name: text(e), packages: list(m.u32(e + 0xc)?)?, models: list(m.u32(e + 0x10)?)? })
        })
        .collect()
}

/// The character an art group belongs to: by model name, then by a listed
/// model the art group extends (`flynn-heist` → `flynn`).
pub fn character_of<'a>(characters: &'a [Character], art: &str) -> Option<&'a Character> {
    characters.iter().find(|c| c.models.iter().any(|m| m == art)).or_else(|| {
        characters.iter().filter(|c| c.models.iter().any(|m| art.starts_with(&format!("{m}-")))).max_by_key(|c| c.models.iter().filter(|m| art.starts_with(&format!("{m}-"))).map(String::len).max())
    })
}

/// Where a skinned art group without its own skeleton gets one: the
/// skeleton package (`None` for the player rig in `proto.pak`) and the
/// character's animation packages. Matched by model name, then by a
/// listed model the art group extends (`flynn-heist` → `flynn`), then
/// `hero-…` as the player and `…pistol…` as `pistol-base`.
pub fn rig_of(characters: &[Character], art: &str) -> Option<(Option<String>, Vec<String>)> {
    let found = character_of(characters, art);
    let anims = |c: &Character| c.packages.iter().filter(|p| p.starts_with("anim-")).cloned().collect::<Vec<_>>();
    match found {
        Some(c) if c.name == "Player" => Some((None, anims(c))),
        Some(c) => c.packages.iter().find(|p| p.ends_with("-base") && *p != "pistol-base").map(|b| (Some(b.clone()), anims(c))),
        None if art.starts_with("hero-") => Some((None, Vec::new())),
        None if art.contains("pistol") => Some((Some("pistol-base".into()), Vec::new())),
        None => None,
    }
}

/// Variant rows selected by the native actor builder (BCAS20097, 0x10b460).
/// The fallback art from a spawner is not its rendered outfit. Guardians have
/// a fixed body and one separately named section in the shared parts package.
/// Head selection and its weighted collections are not interpreted here.
#[derive(Debug, Default)]
pub struct Variants(std::collections::HashMap<u32,(String,Vec<String>)>, HashMap<u32,String>, HashMap<u32,Vec<String>>, HashMap<u32,Vec<String>>);
use std::collections::HashMap;

/// The original constructor 0x10b460 requests foreground section handles, not
/// an entire package of faces or backpacks. Keep its random head *group*
/// separate from the sections that comprise the one selected face.
#[derive(Clone,Debug)]
pub struct SoldierAssembly {
    pub variant: String,
    pub sections: Vec<String>,
}
fn spawner_text(s:&crate::scene::SpawnerRecord,key:u32)->Option<String>{
    s.properties.iter().find_map(|(k,v)|if *k==key {match v{crate::ss::Property::Str(n)=>Some(n.clone()),_=>None}}else{None})
}
/// Standalone visual stream of retail integer RNG 0x90a65c. We know the
/// recurrence and modulo, not the state of the PS3 global stream at birth.
pub fn actor_variant_random(s:&mut [u32;5])->u32 {
    let v=2_111_111_111u64*s[3] as u64+1492*s[2] as u64+1776*s[1] as u64+5115*s[0] as u64+s[4] as u64;
    *s=[v as u32,s[0],s[1],s[2],(v>>32)as u32];s[0]
}

/// A pre-placed ProcessRagdoll's keyframed controller, not a Soldier or
/// a live actor being converted to a simulated ragdoll. 10A5F0 reads
/// the clip and request flag, 10889C passes that flag to 2DC200.
/// Only the sustained branch is handled here: 10A228 transfers a
/// non-looping pose to physics, not to an endlessly held last frame.
pub(crate) fn authored_ragdoll_loop(s: &crate::scene::SpawnerRecord) -> Option<u32> {
    if s.process_type != sid("ProcessRagdoll") || s.art_group.as_deref() != Some("npc-normal-base")
        || !s.properties.iter().any(|(key, p)| *key == 0xe130_a0cf && matches!(p,crate::ss::Property::Int(1))) {
        return None;
    }
    let name = spawner_text(s, 0x711d_8d5b)?;
    (!name.is_empty()).then(|| sid(&name))
}

impl Variants {
    pub fn parse(bytes:&[u8])->Result<Self>{
        let mut dc=Dc::default(); let module=dc.load(sid("character-variants"),bytes)?.clone();
        let m=&dc.mem; let root=module.entries.iter().find(|(key,_)|*key==0x668d6fb7).context("native character variant list")?.1;
        let (n,a)=(m.u32(root)?,m.u32(root+4)?);ensure!(n<=4096,"ND variant count");
        // Some civilian variants omit the body: do not fabricate a model.
        let sym=|addr:u32|->Result<Option<String>> {
            let p=m.u32(addr)?;if p==0{return Ok(None);}
            let name=m.cstr(p)?;let key=m.u32(addr+4)?;
            ensure!(name.is_empty()||sid(&name)==key,"ND invalid character variant string/hash: {name} / {key:08x}");
            Ok((!name.is_empty()).then_some(name))
        };
        let mut out=Self::default();
        for i in 0..n {
            let v=a+28*i; let Some(key)=sym(v)? else{continue};let Some(body)=sym(v+16)? else{continue};
            let mut parts=Vec::new();let array=m.u32(v+24)?;
            if array!=0 {
                let (n,p)=(m.u32(array)?,m.u32(array+4)?);ensure!(n<=1024,"ND variant art count");
                for j in 0..n {if let Some(name)=sym(p+j*8)? {parts.push(name);}}
            }
            if let Some(head)=sym(v+8)? {out.1.insert(sid(&key),head);}
            out.0.insert(sid(&key),(body,parts));
        }
        // 0x3d688 and 0x3de18 read two independent 12-byte row tables;
        // one lists alternate heads, the other its simultaneously active sections.
        for (table,map) in [(0x494a_c71a,&mut out.2),(0xf18b_a107,&mut out.3)] {
            let Some((_,r))=module.entries.iter().find(|(id,_)|*id==table)else{continue};
            let (n,p)=(m.u32(*r)?,m.u32(*r+4)?);ensure!(n<=4096,"ND head table count");
            for i in 0..n {
                let at=p+12*i;let Some(key)=sym(at)?else{continue};let q=m.u32(at+8)?;if q==0{continue}
                let (n,l)=(m.u32(q)?,m.u32(q+4)?);ensure!(n<=1024,"ND head list count");
                let mut names=Vec::new();for j in 0..n{if let Some(s)=sym(l+j*8)?{names.push(s);}}
                map.insert(sid(&key),names);
            }
        }Ok(out)
    }
    pub fn soldier(&self,s:&crate::scene::SpawnerRecord,random:&mut [u32;5])->Option<SoldierAssembly>{
        let soldier=s.process_type==sid("Soldier");
        let security=s.process_type==sid("SecurityGuard");
        let posed = authored_ragdoll_loop(s).is_some();
        if !soldier && !security && !posed{return None}
        let key=spawner_text(s,sid("character-variant"))?;
        let (body,parts)=self.0.get(&sid(&key))?;
        // A process is not its outfit. The tower placements (e.g. +31880)
        // run Soldier on npc-normal-base but explicitly request this uniform.
        // Only admit the verified recipe; leave the controller class intact.
        let uniformed_soldier = soldier && key == "security-guard-01"
            && body == "sec-body-med-01" && s.art_group.as_deref() == Some("npc-normal-base");
        if !(soldier && matches!(body.as_str(),"sol-body-med-01"|"sol-body-med-02"|"sol-armor-body-01")
            || posed && body=="sol-body-med-01"
            || uniformed_soldier || security && body=="sec-body-med-01"){return None}
        let mut sections=vec![body.clone()];sections.extend_from_slice(parts);
        // 10B858 → 10B460 registers the explicit birth parts when
        // there is no inherited live owner. No speculative RNG draws.
        let head = if posed {
            let head = spawner_text(s,0x9c05_bb08)?;
            if self.2.contains_key(&sid(&head)) { return None; }
            head
        } else {
            spawner_text(s,0x9c05_bb08).or_else(||self.1.get(&sid(&key)).cloned())?
        };
        let selected=if let Some(l)=self.2.get(&sid(&head)){
            if l.is_empty(){return None}l.get(actor_variant_random(random)as usize%l.len())?
        }else{&head};
        sections.extend_from_slice(self.3.get(&sid(selected))?);
        Some(SoldierAssembly{variant:key,sections})
    }
    pub fn guardian(&self,s:&crate::scene::SpawnerRecord)->Option<&(String,Vec<String>)>{
        if s.process_type!=sid("SlaBeast"){return None}
        let key=s.properties.iter().find_map(|(k,v)|(*k==sid("character-variant")).then(||match v{
            crate::ss::Property::Str(n)=>Some(sid(n)),crate::ss::Property::Sid(id)=>Some(*id),_=>None}).flatten())?;
        self.0.get(&key).filter(|(body,parts)|body=="sla" && parts.iter().all(|p|p.starts_with("sla-armor-set-")))
    }
}
