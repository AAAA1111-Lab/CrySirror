// SPDX-License-Identifier: MPL-2.0
//! BCAS25009 demeanor selections. Configuration overrides, resolved
//! entries, and the selected slot are distinct native records.
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;

const RECORD: u32 = 0xae2e_3050;
const MATRIX: u32 = 0x1609_4dd2;
const ROW_LIST: u32 = 0x0ce3_c3ca;
const AMBIENT_SLOT: u32 = sid("ambient");
const AWARE_SLOT: u32 = sid("aware");
const COMBAT_SLOT: u32 = sid("combat");
pub(crate) const SULLIVAN: u32 = sid("sullivan");
pub(crate) const PUB_BRUTE: u32 = sid("npc-pub-brute-2");
pub(crate) const PUB_BRUTE_ARCHETYPE: u32 = sid("euro-brute-melee-pub");
pub(crate) const LONDON_NORMAL_LIGHT: u32 = sid("euro-melee-zombie");
pub(crate) const LONDON_NORMAL_MEDIUM: u32 = sid("euro-melee-zombie-medium");
const LONDON_NORMAL_SLOTS: [u32; 3] = [sid("*fist-soldier-ambient*"),sid("*fist-soldier-ambient*"),sid("*fist-soldier-combat*")];
const PUB_BRUTE_PROFILES: [u32;3] = [
    sid("*brute-soldier-ambient*"),sid("*brute-soldier-aware*"),sid("*brute-soldier-combat*")
];
const SULLIVAN_PROFILES: [u32; 3] = [sid("*sullivan-ambient*"),sid("*sullivan-aware*"),sid("*sullivan-combat*")];

#[derive(Clone, Debug)]
pub(crate) struct Catalog {
    profiles: HashMap<u32, Vec<u32>>,
    stock_sullivan: [u32; 3],
    stock_pub_brute: Option<[u32;3]>,
    stock_london_normal: Option<[u64;2]>,
    stock_london_thug1_birth: Option<(u64,u32)>,
    stock_victorian_first_pass_birth: Option<(u64,u32)>,
    stock_victorian_sullivan: Option<[u32;3]>,
    stock_victorian_training_enemy: Option<(u64,u32)>,
    stock_chateau_guard: Option<([u32; 3],u64,u32)>,
    stock_docks_pirate_medium: Option<(u64, u32)>,
}

impl Catalog {
    pub(crate) fn read(demeanors:&[u8], matrices:&[u8])->Result<Self> {
        let mut dc=Dc::default();
        let bank=dc.load(sid("npc-demeanors"),demeanors)?.clone();
        let matrix=dc.load(sid("npc-demeanor-matrix"),matrices)?.clone();
        let mem=&dc.mem;
        ensure!(dc.uc3 && !dc.uc1,"UC3 demeanor module layout");
        let profiles=read_profiles(&dc,&bank,&SULLIVAN_PROFILES)?;
        let at=matrix.entries.iter().find(|e|e.0==sid("*sullivan-demeanor-matrix*"))
            .context("UC3 Sullivan matrix not mounted")?.1;
        ensure!(mem.type_of(at)?==MATRIX && mem.u32(at)?==1,"unsupported Sullivan matrix shape");
        let keys=mem.u32(at+4)?;
        // The single outer key is the stored fallback 0xf19e22dc; native
        // 994a90's one-row fallback is used for this matrix family.
        ensure!(mem.u32(keys)?==0xf19e_22dc,"unexpected Sullivan matrix outer fallback");
        let weapon_rows=mem.u32(at+8)?;
        let family=mem.u32(weapon_rows)?;
        ensure!(mem.type_of(family)?==ROW_LIST && mem.u32(family+4)?==9,
            "unsupported Sullivan fallback weapon row layout");
        let addrs=mem.u32(family)?;
        let stock_sullivan=read_slots(&dc,addrs+8*8)?;
        // This first integration uses only the real no-special-weapon
        // Pub branch; the distinct shotgun-class row is not returned.
        ensure!(stock_sullivan==SULLIVAN_PROFILES && SULLIVAN_PROFILES.iter().all(|key|profiles.contains_key(key)),
            "unexpected original Pub Sullivan demeanor slots");
        Ok(Self {profiles,stock_sullivan,stock_pub_brute:None,stock_london_normal:None,stock_london_thug1_birth:None,stock_victorian_first_pass_birth:None,stock_victorian_sullivan:None,stock_victorian_training_enemy:None,stock_chateau_guard:None,stock_docks_pirate_medium:None})
    }
    pub(crate) fn register_pub_brute(&mut self,demeanors:&[u8],matrices:&[u8],archetypes:&[u8])->Result<()> {
        let mut dc=Dc::default();
        let bank=dc.load(sid("npc-demeanors"),demeanors)?.clone();
        let matrix=dc.load(sid("npc-demeanor-matrix"),matrices)?.clone();
        let archetypes=dc.load(sid("ai-archetypes"),archetypes)?.clone();
        let mem=&dc.mem;
        ensure!(dc.uc3 && !dc.uc1,"UC3 Pub brute module layout");
        let arch=archetypes.entries.iter().find(|e|e.0==PUB_BRUTE_ARCHETYPE)
            .context("UC3 Pub brute archetype not mounted")?.1;
        // 10dba4 reads archetype +0x10. 10dbf0 selects class 4
        // (10dc18), and a6c48 passes that row to the EuroThug matrix.
        // This authored ordinary spawn has no weapon-skill handle/name:
        // d6d14 -> a6a3c uses the no weapon row (index 8).
        let family_key=mem.u32(arch+0x10)?;
        ensure!(mem.type_of(arch)?==0xd72c_76c1 && family_key==0x3ebf_34d2
            && mem.u32(arch+0x44)?==0 && mem.u32(arch+0x48)?==0,"unsupported Pub brute archetype");
        let at=matrix.entries.iter().find(|e|e.0==sid("*euro-thug-demeanor-matrix*"))
            .context("UC3 EuroThug matrix not mounted")?.1;
        ensure!(mem.type_of(at)?==MATRIX && mem.u32(at)?==5,"unsupported EuroThug matrix shape");
        let (keys,rows)=(mem.u32(at+4)?,mem.u32(at+8)?);
        let family=(0..5).find_map(|i|(mem.u32(keys+4*i).ok()==Some(family_key))
            .then(||mem.u32(rows+4*i))).transpose()?.context("missing authored EuroThug brute class")?;
        ensure!(mem.type_of(family)?==ROW_LIST && mem.u32(family+4)?==9,"unsupported Pub brute weapon row layout");
        let stock=read_slots(&dc,mem.u32(family)?+8*8)?;
        ensure!(stock==PUB_BRUTE_PROFILES,"unexpected Pub brute demeanor slots");
        let profiles=read_profiles(&dc,&bank,&stock)?;
        self.profiles.extend(profiles);
        self.stock_pub_brute=Some(stock);
        Ok(())
    }

    /// The installed upstairs EuroThugs use the UC3 split archetype
    /// module, not the old UC2 ai/weapons map. Keep this noun-specific
    /// pose admission independent of unported damage and weapon policy.
    pub(crate) fn register_london_normal(&mut self,demeanors:&[u8],matrices:&[u8],archetypes:&[u8])->Result<()> {
        let mut dc=Dc::default();
        let bank=dc.load(sid("npc-demeanors"),demeanors)?.clone();
        let matrix=dc.load(sid("npc-demeanor-matrix"),matrices)?.clone();
        let archetypes=dc.load(sid("ai-archetypes"),archetypes)?.clone();
        ensure!(dc.uc3 && !dc.uc1,"UC3 London archetype layout");
        let m=&dc.mem;
        let row=matrix.entries.iter().find(|r|r.0==sid("*euro-thug-demeanor-matrix*"))
            .context("original EuroThug matrix")?.1;
        ensure!(m.type_of(row)?==MATRIX && m.u32(row)?==5,"UC3 EuroThug matrix family count");
        let (keys, rows)=(m.u32(row+4)?,m.u32(row+8)?);
        let mut skills=[0u64;2];
        for (index, (name, archetype_class, family)) in [
            (LONDON_NORMAL_LIGHT, 0x2ae7_d6db, 0x16a6_6ef3),
            (LONDON_NORMAL_MEDIUM, 0x0494_adba, 0x0494_adba),
        ].into_iter().enumerate() {
            let r=archetypes.entries.iter().find(|r|r.0==name).context("installed upstairs archetype")?.1;
            // 10DBA4 and 10DC00/+20 project light to 0, medium to 1.
            // A6C20/+34/+54 selects this matrix family. D6D14
            // followed by A6A3C leaves the no-weapon row at index 8.
            ensure!(m.type_of(r)?==0xd72c_76c1 && m.u32(r+0x10)?==archetype_class
                && m.u32(r+0x44)?==0 && m.u32(r+0x48)?==0,
                "unsupported original fist EuroThug archetype");
            // E7B8C resolves the actor's archetype at +5E8; E7B94
            // loads its 64-bit skill word (+20), then E7B9C assigns
            // live Configuration +20. The script add/remove wrapper
            // uses that exact word and runs after the initial receipt.
            skills[index]=((m.u32(r+0x20)? as u64)<<32) | m.u32(r+0x24)? as u64;
            ensure!(skills[index]==1<<2,"unexpected original London ScriptSkill roster");
            let family=(0..5).find_map(|i|(m.u32(keys+4*i).ok()==Some(family)).then(||m.u32(rows+4*i)))
                .transpose()?.context("original EuroThug fist family")?;
            ensure!(m.type_of(family)?==ROW_LIST && m.u32(family+4)?==9,"UC3 no-weapon family");
            ensure!(read_slots(&dc,m.u32(family)?+8*8)?==LONDON_NORMAL_SLOTS,"original fist EuroThug slots");
        }
        let thug=archetypes.entries.iter().find(|r|r.0==sid("euro-light-melee-pub-thug-1"))
            .context("mounted London Thug1 archetype")?.1;
        // E7AC4 and E7B4C/E7B64 read +34 as integer points and
        // initialize both max and current with the same selected value.
        // This stock row does not own a timed refill.
        ensure!(m.type_of(thug)?==0xd72c_76c1 && m.u32(thug+0x3c)?==0 && m.u32(thug+0x40)?==0,
            "London Thug1 health archetype layout");
        let stock_points=m.u32(thug+0x34)?;
        let stock_skills=((m.u32(thug+0x20)? as u64)<<32) | m.u32(thug+0x24)? as u64;
        ensure!(stock_points==50 && stock_skills==1<<2,"unexpected original London Thug1 birth row");
        self.profiles.extend(read_profiles(&dc,&bank,&LONDON_NORMAL_SLOTS)?);
        self.stock_london_thug1_birth=Some((stock_skills,stock_points));
        self.stock_london_normal=Some(skills);
        Ok(())
    }

    /// Pirate +10 (10AC0C) enters Soldier 10DFE0. The common
    /// E7B94/E7B9C initialization copies the actual UC3 archetype skill
    /// word. Its E7AC4/E7B4C health path uses the same source record.
    pub(crate) fn register_docks_pirate_medium(&mut self, archetypes: &[u8]) -> Result<()> {
        let mut dc = Dc::default();
        let bank = dc.load(sid("ai-archetypes"), archetypes)?.clone();
        ensure!(dc.uc3 && !dc.uc1, "Docks Pirate archetype layout");
        let (_, row) = bank.entries.iter().copied().find(|(id, _)| *id == sid("pirate-medium"))
            .context("Docks Pirate medium archetype")?;
        let m = &dc.mem;
        ensure!(m.type_of(row)? == 0xd72c_76c1 && m.u32(row + 0x10)? == 0x0494_adba
            && m.u32(row + 0x3c)? == 0 && m.u32(row + 0x40)? == 0,
            "unexpected Docks Pirate birth record");
        let skills = (u64::from(m.u32(row + 0x20)?) << 32) | u64::from(m.u32(row + 0x24)?);
        let points = m.u32(row + 0x34)?;
        ensure!(skills == 0x0f0f_0d84 && points == 100, "unexpected Docks Pirate source values");
        self.stock_docks_pirate_medium = Some((skills, points));
        Ok(())
    }

    pub(crate) fn docks_pirate_medium_birth(&self) -> Option<(u64, u32)> {
        self.stock_docks_pirate_medium
    }

    /// Native Enforcer +10 (105DB8) enters the soldier birth receiver
    /// at 10DFE0, which chooses raw faction Soldier and the shared
    /// E7B94/9C archetype skill/health path. Do not reuse EuroThug rows.
    pub(crate) fn register_victorian_first_pass(&mut self, archetypes: &[u8]) -> Result<()> {
        let mut dc = Dc::default();
        let bank = dc.load(sid("ai-archetypes"), archetypes)?.clone();
        ensure!(dc.uc3 && !dc.uc1, "UC3 Victorian Enforcer archetype layout");
        let (_, row) = bank.entries.iter().find(|e| e.0 == sid("agent-light-melee"))
            .context("Victorian Enforcer archetype")?;
        let m = &dc.mem;
        ensure!(m.type_of(*row)? == 0xd72c_76c1 && m.u32(row + 0x10)? == sid("light")
            && m.u32(row + 0x3c)? == 0 && m.u32(row + 0x40)? == 0
            && m.u32(row + 0x44)? == 0 && m.u32(row + 0x48)? == 0,
            "not the mounted unarmed first-pass Enforcer archetype");
        let skills = (u64::from(m.u32(row + 0x20)?) << 32) | u64::from(m.u32(row + 0x24)?);
        let points = m.u32(row + 0x34)?;
        ensure!(skills == 0x0f03_8584 && points == 100, "unexpected Victorian Enforcer birth data");
        self.stock_victorian_first_pass_birth = Some((skills, points));
        Ok(())
    }

    /// Ordinary silent-pistol birth of the Victorian training role, not
    /// the Pub no-weapon fallback or a new arm/equip or AI action.
    pub(crate) fn register_victorian_sullivan(
        &mut self, matrices: &[u8], archetypes: &[u8], weapons: &[u8],
    ) -> Result<()> {
        let mut dc = Dc::default();
        let matrix = dc.load(sid("npc-demeanor-matrix"), matrices)?.clone();
        let archetypes = dc.load(sid("ai-archetypes"), archetypes)?.clone();
        let weapons = dc.load(sid("ai-weapon-skills"), weapons)?.clone();
        ensure!(dc.uc3 && !dc.uc1, "UC3 Victorian Sullivan tables");
        let m = &dc.mem;
        let row = archetypes.entries.iter().find(|e| e.0 == sid("sullivan-pistol-silenced"))
            .context("Victorian Sullivan archetype")?.1;
        // 15ABB0 / 15AC04 load either property; this stock role supplies
        // the same archetype in both. 15BA00 -> 15A56C falls back to this
        // archetype's skill at +48 when there is no explicit E3DB0E62.
        let weapon_key = m.u32(row + 0x48)?;
        ensure!(m.type_of(row)? == 0xd72c_76c1
            && weapon_key == sid("pistol-silenced-buddy")
            && m.cstr(m.u32(row + 0x44)?)? == "pistol-silenced-buddy",
            "unexpected Victorian Sullivan armed archetype");
        let weapon = weapons.entries.iter().find(|e| e.0 == weapon_key)
            .context("Victorian Sullivan pistol skill")?.1;
        // 15572C clears the alternate selector at birth. For that path
        // D6D14 -> 15A4D0 -> 15A300 resolves config +14 in ai-global-info
        // +4 (ai-weapon-skills), then 110380 -> A6A7C reads its row +4.
        let weapon_class = m.u32(weapon + 4)?;
        ensure!(m.type_of(weapon)? == 0x18a3_250a && m.u32(weapon)? == sid("pistol-silenced")
            && weapon_class == 0 && [0x18, 0x1c, 0x20].into_iter().all(|p| m.u32(weapon + p).ok().is_some_and(|v| v != 0)),
            "unexpected Victorian Sullivan silent-pistol skill");
        let matrix = matrix.entries.iter().find(|e| e.0 == sid("*sullivan-demeanor-matrix*"))
            .context("Victorian Sullivan matrix")?.1;
        ensure!(m.type_of(matrix)? == MATRIX && m.u32(matrix)? == 1
            && m.u32(m.u32(matrix + 4)?)? == 0xf19e_22dc, "Victorian Sullivan fallback family");
        let family = m.u32(m.u32(matrix + 8)?)?;
        ensure!(m.type_of(family)? == ROW_LIST && m.u32(family + 4)? == 9, "Victorian Sullivan weapon rows");
        let slots = read_slots(&dc, m.u32(family)? + weapon_class * 8)?;
        ensure!(slots == SULLIVAN_PROFILES && slots.iter().all(|&key| self.of(key).is_some()),
            "unexpected Victorian Sullivan armed animation set rows");
        self.stock_victorian_sullivan = Some(slots);
        Ok(())
    }

    fn is_victorian_sullivan(spawn: &crate::scene::SpawnerRecord) -> bool {
        use crate::ss::Property;
        let symbol = |key| spawn.properties.iter().find_map(|(k, prop)| (*k == key).then_some(prop))
            .and_then(|p| match p { Property::Str(text) => Some(sid(text)), Property::Sid(v) => Some(*v), _ => None });
        spawn.name == "continue-sullivan-start-17" && spawn.parent.is_none() && spawn.process_type == sid("Sullivan")
            && spawn.art_group.as_deref() == Some("sullivan-london-dirt-02")
            && symbol(0x5b25_d36b) == Some(sid("sullivan-pistol-silenced"))
            && symbol(sid("archetype")) == Some(sid("sullivan-pistol-silenced"))
            && symbol(0x7c87_ff22) == Some(sid("holstered"))
            && !spawn.properties.iter().any(|(k, _)| *k == 0xe3db_0e62)
    }

    pub(crate) fn victorian_sullivan_born(&self, spawn: &crate::scene::SpawnerRecord, generation: u64) -> Option<Slots> {
        if !Self::is_victorian_sullivan(spawn) { return None; }
        Some(Slots { base: self.stock_victorian_sullivan?, overrides: [None; 3], selected: 0, generation })
    }

    pub(crate) fn victorian_sullivan_uses_banks(&self, spawn: &crate::scene::SpawnerRecord) -> bool {
        self.stock_victorian_sullivan.is_some() && Self::is_victorian_sullivan(spawn)
    }

    /// Unlike the pull-around pair, first-pass #4 is authored armed:
    /// its E3DB0E62 override wins at 15BA00 rather than using archetype +48.
    pub(crate) fn register_victorian_training_enemy(&mut self, archetypes: &[u8], weapons: &[u8]) -> Result<()> {
        let mut dc = Dc::default();
        let archetypes = dc.load(sid("ai-archetypes"), archetypes)?.clone();
        let weapons = dc.load(sid("ai-weapon-skills"), weapons)?.clone();
        ensure!(dc.uc3 && !dc.uc1, "UC3 Victorian training archetype layout");
        let m = &dc.mem;
        let row = archetypes.entries.iter().find(|e| e.0 == sid("agent-light"))
            .context("Victorian training enemy archetype")?.1;
        ensure!(m.type_of(row)? == 0xd72c_76c1 && m.u32(row + 0x10)? == sid("light")
            && m.u32(row + 0x3c)? == 0 && m.u32(row + 0x40)? == 0
            && m.u32(row + 0x44)? == 0 && m.u32(row + 0x48)? == 0,
            "not the stock armed placement's archetype");
        let skill = weapons.entries.iter().find(|e| e.0 == sid("cultist-light-pistol-basic"))
            .context("Victorian training enemy pistol skill")?.1;
        ensure!(m.type_of(skill)? == 0x18a3_250a && m.u32(skill)? == 0x8d67_696a && m.u32(skill + 4)? == 0,
            "unexpected Victorian training weapon skill");
        let config = (u64::from(m.u32(row + 0x20)?) << 32) | u64::from(m.u32(row + 0x24)?);
        let points = m.u32(row + 0x34)?;
        ensure!(config == 0x0f0f_0d84 && points == 100, "unexpected Victorian training enemy birth");
        self.stock_victorian_training_enemy = Some((config, points));
        Ok(())
    }

    pub(crate) fn victorian_training_enemy_birth(&self, spawn: &crate::scene::SpawnerRecord) -> Option<(u64,u32)> {
        use crate::ss::Property;
        let id = |key| spawn.properties.iter().find_map(|(k, prop)| (*k == key).then_some(prop))
            .and_then(|p| match p {Property::Str(s) => Some(sid(s)), Property::Sid(s) => Some(*s), _ => None});
        (spawn.name == "npc-first-pass-stealth-4" && spawn.process_type == sid("Enforcer")
            && spawn.parent.is_none() && spawn.flags & 0x4000_0000 != 0
            && spawn.art_group.as_deref() == Some("agent-base-light-random-no-glasses")
            && id(sid("archetype")) == Some(sid("agent-light"))
            && id(0xe3db_0e62) == Some(sid("cultist-light-pistol-basic"))
            && id(0x7c87_ff22) == Some(sid("gunout"))
            && id(0x45c5_1f9f) == Some(sid("dude-alert-stealth-script"))
            && !spawn.properties.iter().any(|(key,_)| *key == 0x10e2_f7bc))
            .then_some(self.stock_victorian_training_enemy).flatten()
    }

    pub(crate) fn victorian_station_birth(&self, spawn: &crate::scene::SpawnerRecord) -> Option<(u64,u32)> {
        self.victorian_first_pass_birth(spawn).or_else(|| self.victorian_training_enemy_birth(spawn))
    }

    pub(crate) fn victorian_first_pass_birth(&self, spawn: &crate::scene::SpawnerRecord) -> Option<(u64,u32)> {
        use crate::ss::Property;
        if !matches!(spawn.name.as_str(), "npc-first-pass-stealth-2" | "npc-first-pass-stealth-3")
            || spawn.process_type != sid("Enforcer") || spawn.parent.is_some()
            || spawn.flags & 0x4000_0000 == 0
            || spawn.art_group.as_deref() != Some("agent-base-light-random-no-glasses") {
            return None;
        }
        let props = |key| spawn.properties.iter().find_map(|(k,p)| (*k == key).then_some(p));
        let symbol = |key| match props(key) {
            Some(Property::Str(text)) => Some(sid(text)),
            Some(Property::Sid(value)) => Some(*value),
            _ => None,
        };
        if symbol(sid("archetype")) != Some(sid("agent-light-melee"))
            || symbol(0x7c87_ff22) != Some(sid("holstered")) { return None; }
        let (skills, base_points) = self.stock_victorian_first_pass_birth?;
        let points = match props(0x10e2_f7bc) {
            Some(Property::Int(points)) if *points > 0 => *points as u32,
            None | Some(Property::Int(_)) => base_points,
            _ => return None,
        };
        Some((skills, points))
    }

    pub(crate) fn london_normal_born(&self,generation:u64,archetype:u32)->Option<(Slots,u64)> {
        let index=match archetype { LONDON_NORMAL_LIGHT=>0, LONDON_NORMAL_MEDIUM=>1, _=>return None };
        let skills=self.stock_london_normal?[index];
        Some((Slots {base:LONDON_NORMAL_SLOTS,overrides:[None;3],selected:0,generation},skills))
    }

    /// Exact original BCAS25009 London office spawner signature. E704C
    /// reads property 9F9E3CCA if its conditional branch is used; E706C
    /// otherwise defaults to 1. These mounted rows explicitly carry 1,
    /// so the original two birth bits are true for either source path.
    pub(crate) fn london_original_melee_permission(&self, spawn:&crate::scene::SpawnerRecord)->bool {
        use crate::ss::Property;
        if self.stock_london_normal.is_none() || spawn.process_type!=sid("EuroThug") || spawn.parent.is_some() {
            return false;
        }
        let (art,archetype)=match spawn.name.as_str(){
            "npc-upstairs-thug-1"=>("eurothug-bar-01",sid("euro-light-melee-pub-thug-1")),
            "npc-upstairs-thug-2"=>("eurothug-bar-07",LONDON_NORMAL_LIGHT),
            "npc-upstairs-thug-3"=>("eurothug-bar-02",LONDON_NORMAL_LIGHT),
            "npc-upstairs-thug-4"|"npc-upstairs-thug-6"=>("eurothug-random-melee",LONDON_NORMAL_LIGHT),
            "npc-upstairs-thug-5"=>("eurothug-pistol-auto-random-melee",LONDON_NORMAL_MEDIUM),
            "npc-upstairs-thug-7"=>("eurothug-bar-06",LONDON_NORMAL_LIGHT),
            _=>return false,
        };
        let id=|key|spawn.properties.iter().find_map(|(k,p)|(*k==key).then_some(p)).and_then(|p|match p {
            Property::Str(s)=>Some(sid(s)),Property::Sid(v)=>Some(*v),_=>None,
        });
        spawn.art_group.as_deref()==Some(art) && id(sid("archetype"))==Some(archetype)
            && id(0x7c87_ff22)==Some(sid("holstered"))
            && spawn.properties.iter().find_map(|(key,prop)|(*key==0x9f9e_3cca).then_some(prop))
                ==Some(&Property::Int(1))
    }

    pub(crate) fn london_original_skill_mask(&self, spawn:&crate::scene::SpawnerRecord)->Option<u64> {
        if !self.london_original_melee_permission(spawn) {return None;}
        match spawn.name.as_str(){
            "npc-upstairs-thug-1"=>self.stock_london_thug1_birth.map(|row|row.0),
            "npc-upstairs-thug-5"=>self.stock_london_normal.map(|row|row[1]),
            _=>self.stock_london_normal.map(|row|row[0]),
        }
    }

    pub(crate) fn london_original_thug1_health(&self, spawn:&crate::scene::SpawnerRecord)->Option<u32> {
        use crate::ss::Property;
        if spawn.name!="npc-upstairs-thug-1" || !self.london_original_melee_permission(spawn) {
            return None;
        }
        // 15B754/60 reads original spawner property 10E2F7BC into
        // init config +94 (absence uses -1). E7AD4–E7AE0 selects a
        // positive override rather than the archetype field.
        match spawn.properties.iter().find_map(|(k,p)|(*k==0x10e2_f7bc).then_some(p)) {
            Some(Property::Int(positive)) if *positive>0=>Some(*positive as u32),
            None|Some(Property::Int(_))=>self.stock_london_thug1_birth.map(|r|r.1),
            _=>None,
        }
    }

    pub(crate) fn london_normal_candidate_banks(&self)->impl Iterator<Item=&[u32]> {
        [LONDON_NORMAL_SLOTS[0], LONDON_NORMAL_SLOTS[2]].into_iter()
            .filter_map(|name| self.stock_london_normal.and_then(|_|self.of(name)))
    }

    pub(crate) fn is_chateau_guard(spawn: &crate::scene::SpawnerRecord) -> bool {
        use crate::ss::Property;
        spawn.name == "npc-cha-grounds-north-4" && spawn.process_type == sid("EuroThug")
            && spawn.art_group.as_deref() == Some("eurothug-random") && spawn.parent.is_none()
            && spawn.flags == 0x4000_0000
            && spawn.properties.iter().any(|(key,v)| *key == sid("archetype")
                && matches!(v,Property::Str(name) if name=="euro-light"))
            && spawn.properties.iter().any(|(key,v)| *key == 0x7c87_ff22
                && matches!(v,Property::Str(name) if name=="gunout"))
            && spawn.properties.iter().any(|(key,v)| *key == 0xe3db_0e62
                && matches!(v,Property::Str(name) if name=="euro-pistol-basic"))
    }

    /// Ship-disc Chateau #4's original light EuroThug pistol setup.
    /// E7B94 copies the archetype's grant word independently of the
    /// 10DBA4/A6A7C class and weapon selectors for its pose banks.
    pub(crate) fn register_chateau_guard(&mut self, rows: &[u8], matrices: &[u8],
        archetypes: &[u8], weapons: &[u8]) -> Result<()> {
        let mut dc = Dc::default();
        let profiles = dc.load(sid("npc-demeanors"), rows)?.clone();
        let matrix = dc.load(sid("npc-demeanor-matrix"), matrices)?.clone();
        let arch = dc.load(sid("ai-archetypes"), archetypes)?.clone();
        let weapons = dc.load(sid("ai-weapon-skills"), weapons)?.clone();
        ensure!(dc.uc3 && !dc.uc1, "Chateau guard original UC3 tables");
        let m = &dc.mem;
        let (_,a) = arch.entries.iter().find(|r| r.0 == sid("euro-light")).copied()
            .context("original Chateau guard archetype")?;
        let skills = (u64::from(m.u32(a+0x20)?) << 32) | u64::from(m.u32(a+0x24)?);
        let health = m.u32(a + 0x34)?;
        ensure!(m.type_of(a)? == 0xd72c_76c1 && m.u32(a+0x10)? == 0x2ae7_d6db
            && m.u32(a+0x3c)? == 0 && m.u32(a+0x40)? == 0
            && skills == 0x0f0f_0d84 && health == 100, "original light birth row");
        let (_,w) = weapons.entries.iter().find(|r| r.0 == sid("euro-pistol-basic")).copied()
            .context("original Chateau guard pistol skill")?;
        let pistol = m.u32(w+4)?;
        ensure!(m.type_of(w)? == 0x18a3_250a && m.u32(w)? == 0x8d67_696a && pistol == 0,
            "original light pistol family");
        let (_,row) = matrix.entries.iter().find(|r| r.0 == sid("*euro-thug-demeanor-matrix*")).copied()
            .context("original EuroThug demeanor matrix")?;
        ensure!(m.type_of(row)? == MATRIX && m.u32(row)? == 5, "original EuroThug matrix family count");
        let (keys,lists) = (m.u32(row+4)?, m.u32(row+8)?);
        let list = (0..5).find_map(|i| (m.u32(keys+4*i).ok() == Some(0x16a6_6ef3))
            .then(|| m.u32(lists+4*i))).transpose()?.context("light EuroThug family")?;
        ensure!(m.type_of(list)? == ROW_LIST && m.u32(list+4)? == 9, "original EuroThug weapon rows");
        let slots = read_slots(&dc, m.u32(list)? + 8*pistol)?;
        ensure!(slots == [0x74b4_8205,0xd63d_6ac7,0xdf93_c029], "Chateau guard stance identity");
        self.profiles.extend(read_profiles(&dc, &profiles, &slots)?);
        self.stock_chateau_guard = Some((slots,skills,health));
        Ok(())
    }

    pub(crate) fn chateau_guard_birth(&self, source: &crate::scene::SpawnerRecord) -> Option<(u64,u32)> {
        let (_, skills, points) = self.stock_chateau_guard?;
        Self::is_chateau_guard(source).then_some((skills,points))
    }

    pub(crate) fn chateau_guard_slots(&self, source: &crate::scene::SpawnerRecord, generation: u64) -> Option<Slots> {
        self.chateau_guard_birth(source)?;
        let (base, _, _) = self.stock_chateau_guard?;
        Some(Slots { base, overrides: [None; 3], selected: 0, generation })
    }

    pub(crate) fn chateau_guard_banks(&self) -> impl Iterator<Item=&[u32]> {
        self.stock_chateau_guard.iter().flat_map(|(keys, _, _)| keys).filter_map(|&id| self.of(id))
    }

    pub(crate) fn pub_brute_born(&self,generation:u64)->Option<Slots> {
        Some(Slots{base:self.stock_pub_brute?,overrides:[None;3],selected:0,generation})
    }

    pub(crate) fn pub_brute_candidate_banks(&self)->impl Iterator<Item=&[u32]> {
        self.stock_pub_brute.iter().flatten().filter_map(|&name|self.of(name))
    }

    pub(crate) fn of(&self,name:u32)->Option<&[u32]> { self.profiles.get(&name).map(Vec::as_slice) }
    pub(crate) fn sullivan_born(&self,generation:u64)->Slots {
        Slots {base:self.stock_sullivan,overrides:[None;3],selected:0,generation}
    }
    pub(crate) fn sullivan_candidate_banks(&self)->impl Iterator<Item=&[u32]> {
        self.stock_sullivan.iter().filter_map(|&name|self.of(name))
    }
}

fn read_profiles(dc:&Dc,bank:&crate::dc::Module,names:&[u32])->Result<HashMap<u32,Vec<u32>>> {
    let mem=&dc.mem;
    let mut profiles=HashMap::new();
    for &(name,at) in &bank.entries {
        if !names.contains(&name) {continue;}
        ensure!(mem.type_of(at)?==RECORD,"UC3 profile is not a demeanor record");
        ensure!(mem.u32(at+4)?==name,"UC3 demeanor symbol/record identity mismatch");
        let list=mem.u32(at+0x10)?;
        let mut sets=Vec::new();
        for i in 0..15 {
            // 10ed1c..48 reads the original zero-terminated row.
            let set=mem.u32(list+4*i)?;
            if set==0 {break;}
            sets.push(set);
        }
        ensure!(!sets.is_empty() && sets.len()<15,"invalid UC3 demeanor animation-set row");
        // d7768 registers the sets in authored order; 7df230..2b0
        // prepends each to the controller, reversing lookup priority.
        sets.reverse();
        ensure!(profiles.insert(name,sets).is_none(),"duplicate selected UC3 demeanor symbol");
    }
    ensure!(names.iter().all(|name|profiles.contains_key(name)),"missing selected UC3 demeanor profile");
    Ok(profiles)
}

fn read_slots(dc:&Dc,row:u32)->Result<[u32;3]> {
    let m=&dc.mem;
    let data=m.u32(row)?;
    ensure!(m.u32(row+4)?==3,"unsupported UC3 number of native demeanor slots");
    let mut result=[0;3];
    for (i,key) in [AMBIENT_SLOT,AWARE_SLOT,COMBAT_SLOT].into_iter().enumerate() {
        let src=data+8*u32::try_from(i)?;
        ensure!(m.u32(src)?==key,"wrong UC3 demeanor slot key");
        result[i]=m.u32(src+4)?;
    }
    Ok(result)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Slots {
    pub(crate) generation:u64,
    base:[u32;3],
    overrides:[Option<u32>;3],
    selected:u32,
}

impl Slots {
    pub(crate) fn current(&self)->u32 {
        let i=self.selected as usize;
        self.overrides[i].unwrap_or(self.base[i])
    }
    pub(crate) fn assign(&mut self,index:u32,profile:u32,catalog:&Catalog)->bool {
        // 13a994 rejects names outside the native type, and +13a9d8
        // writes only the selected config cell. A different active
        // slot's animation/knowledge is not forced.
        //
        // The mounted integration loads clips for these three exact
        // Sullivan profiles only; keep unported props/stances unchanged.
        if !self.base.contains(&profile) || catalog.of(profile).is_none() {return false;}
        let Some(cell)=self.overrides.get_mut(index as usize) else {return false};
        *cell=Some(profile);
        true
    }
    pub(crate) fn force(&mut self,index:u32)->bool {
        if index>=self.base.len() as u32 {return false;}
        self.selected=index;
        true
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use std::path::PathBuf;

    #[test]
    #[ignore="installed UC3 npc-demeanor exports"]
    fn retail_uc3_sullivan_override_does_not_select_a_different_slot() -> Result<()> {
        // Full mounted runtime linkage is checked separately in adapter.
        let dir=PathBuf::from(std::env::var("ND_UC3_DEMEANOR_RAW")?);
        let source=Catalog::read(&std::fs::read(dir.join("UC3-npc-demeanors.bin"))?,
            &std::fs::read(dir.join("UC3-npc-demeanor-matrix.bin"))?)?;
        let mut actor=source.sullivan_born(1);
        let names=["*sullivan-ambient*","*sullivan-aware*","*sullivan-combat*"].map(sid);
        assert_eq!(actor.current(),names[0]);
        assert!(actor.force(2));
        assert_eq!(actor.current(),names[2]);
        assert!(actor.assign(0,names[1],&source));
        assert_eq!(actor.current(),names[2]);
        assert!(actor.assign(2,names[0],&source));
        assert_eq!(actor.current(),names[0]);
        assert!(!actor.force(3));
        assert!(!actor.assign(1,sid("*elena-aware*"),&source));
        assert_eq!(actor.current(),names[0]);
        assert_eq!(source.sullivan_born(1).current(),names[0]);
        assert_ne!(source.of(names[0]),source.of(names[2]));
        Ok(())
    }
}
