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
