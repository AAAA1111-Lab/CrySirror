// SPDX-License-Identifier: MPL-2.0
//! BCUS98103 particles.bin is a legacy DC00 catalogue, not a UC2 v8
//! descriptor package. The retail loader expands one original group at
//! 492914 and copies existing +0x28 records in 0x170-byte steps. Keep its
//! asset ownership explicit without treating an admitted group as a draw.
#[path = "uc1_particle_splash.rs"]
pub(crate) mod splash;
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;
use crate::dc::{Dc, sid};
#[path = "uc1_particle_flame.rs"]
pub(crate) mod flame;
#[path = "uc1_particle_shaft.rs"]
mod shaft;
#[path = "uc1_particle_mist.rs"]
mod mist;

pub(crate) use shaft::{ShadowDrawFrame, RegisterFrame, package as shaft_program_package};
pub(crate) use mist::{PreparedMist,RegisterFrame as MistRegisterFrame,package as mist_program_package};

pub(crate) const MODULE: &str = "particles";
pub(crate) const LOCATOR_SCALE: u32 = crate::dc::sid_bytes(b"crysirror-uc1-native-particle-locator-scale");
const GROUP_TYPE: u32 = 0xe575_36b9;
const EMITTER_BYTES: u32 = 0x170;

#[derive(Clone, Debug)]
pub(crate) struct Emitter {
    pub(crate) name: String,
    /// Original render variant word at emitter +0xb0. Registration does
    /// not yet imply the corresponding CPU/SPU and shader support.
    pub(crate) variant: u32,
    /// Source of the particle-local pivot factors in particle_cull
    /// 0x32b4..0x335c. Live size comes from a different stream.
    pub(crate) pivot_factors: [f32; 3],
    pub(crate) shaft_distance: Option<ShaftDistance>,
    pub(crate) mist_uv: Option<([f32;4],f32)>,
    /// Native +0x2c points at the +0x66-count material SID table.
    pub(crate) materials: Vec<u32>,
    /// Original copied +0x6c and +0x70 dispatch tables, not the
    /// UC2 four-byte spawn/update VM. No op is implicitly skipped.
    pub(crate) dispatch: [Vec<LegacyDispatch>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LegacyDispatch {
    pub(crate) opcode: u16,
    pub(crate) arguments: [u16; 7],
}

impl LegacyDispatch {
    fn read(mem: &crate::dc::Memory, start: u32) -> Result<Vec<Self>> {
        let mut out=Vec::new();
        for i in 0..=256 {
            let raw=mem.bytes(start.checked_add(16*i).context("UC1 particle dispatch address")?,16)?;
            let half=|index| u16::from_be_bytes([raw[2*index],raw[2*index+1]]);
            let opcode=half(0);
            // Native PPU copies the terminator row; no payload from it is
            // read as an active command.
            if opcode==0 { return Ok(out); }
            out.push(Self{opcode,arguments:std::array::from_fn(|i|half(i+1))});
        }
        anyhow::bail!("UC1 particle dispatch stream has no terminator")
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Group {
    pub(crate) name: String,
    pub(crate) emitters: Vec<Emitter>,
    /// Original +0x2c constant array (group +0x18 word count).
    pub(crate) constants: Vec<u32>,
    pub(crate) splash: Option<splash::Profile>,
    pub(crate) flame: Option<flame::Profile>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Bank {
    pub(crate) groups: BTreeMap<u32, Group>,
}

impl Bank {
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        let module = dc.load(sid(MODULE), bytes)?.clone();
        ensure!(dc.uc1 && !dc.uc3, "not the original UC1 particle catalogue layout");
        let mem = &dc.mem;
        let mut groups = BTreeMap::new();
        for (id, address) in module.entries {
            if mem.type_of(address)? != GROUP_TYPE { continue; }
            mem.bytes(address, 0x30)?;
            let name = mem.cstr(mem.u32(address)?)?;
            ensure!(sid(&name) == id, "UC1 particle group name/SID mismatch: {name}");
            let count = mem.u32(address + 8)?;
            ensure!(count <= 32, "UC1 particle emitter count {name}: {count}");
            let first = mem.u32(address + 0x28)?;
            let constant_words = mem.u32(address + 0x18)?;
            ensure!(constant_words <= 8192, "UC1 particle constant-table size {name}");
            let constants = if constant_words == 0 { Vec::new() } else {
                mem.bytes(mem.u32(address + 0x2c)?,(constant_words*4) as usize)?
                    .chunks_exact(4).map(|word|u32::from_be_bytes(word.try_into().unwrap())).collect()
            };
            let mut emitters = Vec::with_capacity(count as usize);
            let mut splash = None;
            let mut fire = None;
            if count != 0 {
                mem.bytes(first, (count * EMITTER_BYTES) as usize)?;
                for i in 0..count {
                    let record = first + i * EMITTER_BYTES;
                    let name = mem.cstr(mem.u32(record)?)
                        .with_context(|| format!("UC1 particle emitter {name}[{i}]"))?;
                    ensure!(!name.is_empty(), "empty UC1 particle emitter name");
                    let material_count = usize::from(u16::from_be_bytes(
                        mem.bytes(record + 0x66, 2)?.try_into()?));
                    ensure!(material_count <= 32, "UC1 particle material count {name}: {material_count}");
                    let mut materials = Vec::with_capacity(material_count);
                    if material_count != 0 {
                        let table = mem.u32(record + 0x2c)?;
                        materials.extend(mem.bytes(table, material_count * 4)?.chunks_exact(4)
                            .map(|word|u32::from_be_bytes(word.try_into().unwrap())));
                    }
                    let pivot_factors = [
                        f32::from_bits(mem.u32(record + 0xd0)?),
                        f32::from_bits(mem.u32(record + 0xd4)?),
                        f32::from_bits(mem.u32(record + 0xd8)?),
                    ];
                    ensure!(pivot_factors.iter().all(|v|v.is_finite()), "invalid UC1 particle pivot {name}");
                    let dispatch = [
                        LegacyDispatch::read(mem, mem.u32(record + 0x6c)?)?,
                        LegacyDispatch::read(mem, mem.u32(record + 0x70)?)?,
                    ];
                    let variant = mem.u32(record + 0xb0)?;
                    if name=="part-jungle-falls-splash4" && variant==0x200 {
                        ensure!(splash.is_none(), "duplicate UC1 waterfall spray emitter");
                        splash=Some(splash::Profile::read(mem,address,record)?);
                    }
                    if name=="part-temple-brazier-flame" && variant==0 {
                        ensure!(fire.is_none(),"duplicate UC1 Temple flame emitter");
                        fire=Some(flame::Profile::read(mem,address,record)?);
                    }
                    let shaft_distance = if (variant == 0xa1 && matches!(name.as_str(),
                        "part-temple-god-ray" | "part-temple-god-ray-big" | "part-temple-god-ray-huge"))
                        || (variant == 0x204 && name=="part-jungle-falls-mist4") {
                        Some(ShaftDistance::new([
                            f32::from_bits(mem.u32(record + 0xc0)?),
                            f32::from_bits(mem.u32(record + 0xc4)?),
                            f32::from_bits(mem.u32(record + 0xc8)?),
                            f32::from_bits(mem.u32(record + 0xcc)?),
                        ]).context("invalid UC1 native particle distance range")?)
                    } else { None };
                    // PPU draw header 0x494618..0x494660 selects the
                    // 368B emitter and passes +0xf0 as class-6 globals.
                    let mist_uv=if variant==0x204 && name=="part-jungle-falls-mist4" {
                        let a=[0xf0,0xf4,0xf8,0xfc].map(|o|mem.f32(record+o))
                            .into_iter().collect::<Result<Vec<_>>>()?;
                        ensure!(a.iter().all(|v|v.is_finite()),"UC1 mist texture scroll declaration");
                        let facing_full=mem.f32(record+0xe8)?;
                        ensure!(facing_full.is_finite() && facing_full>0.,"UC1 mist facing transition");
                        Some((a.try_into().unwrap(),facing_full))
                    } else {None};
                    emitters.push(Emitter { name, variant, pivot_factors, shaft_distance, mist_uv, materials, dispatch });
                }
            }
            ensure!(groups.insert(id, Group { name, emitters, constants, splash,flame:fire }).is_none(),
                "duplicate UC1 particle group {id:08x}");
        }
        ensure!(!groups.is_empty(), "empty UC1 particle catalogue");
        Ok(Self { groups })
    }

    /// Resolve a stock spawner's exact copied group string. Do not admit
    /// prefix/typo matches; temple-falls-mist and temple-falls-mist1 differ.
    pub(crate) fn group(&self, authored: &str) -> Option<&Group> {
        self.groups.get(&sid(authored)).filter(|g| g.name == authored)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Sampler {
    Material(u32),
    Renderer(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Pass {
    pub(crate) vertex_instructions: u16,
    pub(crate) fragment_bytes: u32,
    pub(crate) shader_index: u32,
    pub(crate) draw_mode: u32,
    pub(crate) vertex_hash: u64,
    pub(crate) fragment_hash: u64,
    pub(crate) fragment_texture_reads: Vec<u8>,
    pub(crate) shaft_wgsl: Option<String>,
    pub(crate) mist_wgsl: Option<String>,
    pub(crate) splash_wgsl: Option<String>,
    pub(crate) flame_wgsl: Option<String>,
    pub(crate) samplers: BTreeMap<u16, Sampler>,
    pub(crate) shaft_sampler_words: Option<[[u32;3];5]>,
    pub(crate) shaft_gradient_clamped: bool,
    pub(crate) state: [u32; 4],
}

#[derive(Clone, Debug)]
pub(crate) struct Material {
    pub(crate) name: String,
    pub(crate) passes: Vec<Pass>,
}

/// Particle assets refer to the StringId of the case-sensitive material
/// name. UC1 +0x14 is an unrelated material key, not that StringId, and
/// +0x18 is outside the UC1 material row. Only examine installed requested
/// materials; other rendering families keep their own pass readers.
pub(crate) fn materials(
    p: &crate::mesh::Loaded, table: usize, requested: &std::collections::BTreeSet<u32>,
) -> Result<BTreeMap<u32, Material>> {
    let count = p.u32(table + 12)? as usize;
    ensure!(count <= 4096, "UC1 particle material table size");
    let list = p.ptr(table + 32)?;
    let shaders = p.ptr(table + 28)?;
    let cstr = |offset: usize| -> Result<String> {
        let bytes = p.data.get(offset..).context("UC1 particle material string")?;
        let size = bytes.iter().take(1024).position(|b| *b == 0).context("UC1 particle material string length")?;
        Ok(std::str::from_utf8(&bytes[..size])?.to_owned())
    };
    let code_hash = |offset: usize, size: usize| -> Result<u64> {
        Ok(p.data.get(offset..offset + size).context("UC1 particle program extent")?
            .iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)))
    };
    let mut found = BTreeMap::new();
    for i in 0..count {
        let row = p.ptr(list + 4 * i)?;
        let name = cstr(p.ptr(row)?)?;
        let id = sid(&name);
        if !requested.contains(&id) { continue; }
        let n = p.u32(row + 12)? as usize;
        ensure!((1..=64).contains(&n), "UC1 particle material pass count");
        let passes = p.ptr(row + 16)?;
        let mut list = Vec::with_capacity(n);
        for i in 0..n {
            let pass = p.ptr(passes + 4 * i)?;
            ensure!(p.u32(pass + 12)? == 0x12345 && p.u32(pass + 8)? == 1,
                "UC1 particle legacy pass descriptor");
            let draw_mode=p.u32(pass+4)?;
            let data = p.ptr(p.ptr(pass + 16)?)?;
            let shader_index = p.u32(data)?;
            ensure!(shader_index < p.u32(table + 8)?, "UC1 particle program index");
            let shader = shaders + 24 * shader_index as usize;
            let (vp, fp) = (p.ptr(shader + 16)?, p.ptr(shader + 20)?);
            let (vertex_instructions, fragment_bytes) = (p.u16(vp)?, p.u32(fp)?);
            ensure!(vertex_instructions <= 512 && fragment_bytes <= 0x8000,
                "UC1 particle shader size");
            let vertex_hash = code_hash(vp + p.u32(vp + 16)? as usize, usize::from(vertex_instructions) * 16)?;
            let f = fp + p.u32(fp + 16)? as usize;
            let fragment_hash = code_hash(f, fragment_bytes as usize)?;
            let fragment_texture_reads = crate::rsx::decode(&p.data[f..f + fragment_bytes as usize])
                .iter().filter(|i|matches!(i.op,0x17 | 0x18 | 0x19 | 0x2f))
                .map(|i|i.texture).collect::<Vec<_>>();
            let shaft_wgsl = if matches!((draw_mode,shader_index),(0,126)|(2,128))
                && (vertex_hash,fragment_hash)==(0x11a5_8fb8_e6c3_71cc,0xfb7d_b68a_e1e5_8ccd) {
                Some(shaft::wgsl(p,vp,fp,data)?)
            } else { None };
            let mist_wgsl = if (draw_mode,shader_index,vertex_hash,fragment_hash)
                ==(0,162,0x4ec9_f962_dbf4_0344,0x2437_e079_fdc1_6d74) {
                let state=[p.u32(data+0x20)?,p.u32(data+0x24)?,p.u32(data+0x28)?,
                    p.u32(data+0x2c)?,p.u32(data+0x30)?,p.u32(data+0x34)?];
                mist::fixed_state(state)?;
                for (j, (unit, expected)) in [
                    (11,[0x2600,0x2600,0,0,0]), (0,[0x2703,0x2601,0,0,0]),
                    (1,[0x2703,0x2601,0,0,0x70_0000]),
                ].into_iter().enumerate(){
                    let row=data+0x40+16*(22+j);
                    ensure!(p.u16(row)?==unit,"UC1 mist stock texture order");
                    let f=p.ptr(row+12)?;
                    ensure!([p.u32(f+4)?,p.u32(f+8)?,p.u32(f+0xc)?,p.u32(f+0x10)?,p.u32(f+0x1c)?]==expected,
                        "UC1 mist stock sampler state {unit}");
                }
                Some(mist::wgsl(p,vp,fp,data)?)
            } else { None };
            let splash_wgsl = if name=="General/Particles/splashfoam/Default"
                && matches!((draw_mode,shader_index),(0,102)|(2,104))
                && (vertex_hash,fragment_hash)==(0xc2ee_27ed_cf30_52e0,0xcd92_3e46_ac63_9ff6) {
                    Some(splash::wgsl(p,vp,fp,data)?)
                }else{None};
            let flame_wgsl = if (draw_mode,shader_index,vertex_hash,fragment_hash)
                ==(0,24,0xe3dc_cfe7_7b92_d4ac,0x9c89_4c5f_7ee9_c730)
                && let Some((_,_,texture))=flame::MATERIALS.iter().find(|(_,sid,_)|*sid==id)
            {
                ensure!([0x20,0x24,0x28,0x2c,0x30,0x34].into_iter()
                    .map(|o|p.u32(data+o)).collect::<Result<Vec<_>>>()?
                    ==[0x7a800000,0x02070203,0,0x80068006,0x00010001,0x00010001],
                    "Temple flame original additive receiver state");
                Some(flame::wgsl(p,vp,fp,data,*texture)?)
            }else{None};
            let mut shaft_sampler_words=None;
            let mut shaft_gradient_clamped=false;
            if shaft_wgsl.is_some() {
                ensure!((p.u16(data+0x20)?,p.u32(data+0x24)?,p.u32(data+0x2c)?,p.u32(data+0x30)?,p.u32(data+0x34)?)
                    ==(0x7a80,0x0207_0203,0x8006_8006,0x0001_0001,0x0001_0001),
                    "UC1 shaft stock additive/depth state");
                let mut words=[[0;3];5];
                for (j, (unit, expected)) in [
                    (12,[0x2703,0x2601,0]), (15,[0x2703,0x2601,0]),
                    (14,[0x2600,0x2600,0]), (1,[0x2703,0x2601,0x70_0000]), (0,[0x2703,0x2601,0]),
                ].into_iter().enumerate() {
                    let row=data+0x40+16*(20+j);
                    ensure!(p.u16(row)?==unit,"UC1 shaft sampler order");
                    let filter=p.ptr(row+12)?;
                    let actual=[p.u32(filter+4)?,p.u32(filter+8)?,p.u32(filter+0x1c)?];
                    ensure!(actual==expected,"UC1 shaft sampler filter/gamma flags {unit}");
                    let wrap=[p.u32(filter+0x0c)?,p.u32(filter+0x10)?];
                    // Legacy material wrap class 0 repeats; class 1 is
                    // edge-clamp. The special room targets are renderer
                    // sampler objects rather than unsigned file samplers.
                    if unit==0 { ensure!(wrap==[0,0],"UC1 shaft noise wrap"); }
                    if unit==1 {
                        ensure!(matches!(wrap,[0,0]|[1,1]),"UC1 shaft gradient wrap");
                        shaft_gradient_clamped=wrap==[1,1];
                    }
                    words[j]=actual;
                }
                shaft_sampler_words=Some(words);
            }
            let bindings = p.u32(data + 16)? as usize;
            ensure!(bindings <= 256, "UC1 particle shader binding count");
            let mut samplers = BTreeMap::new();
            for j in 0..bindings {
                let slot = data + 0x40 + 16 * j;
                let input = match p.u16(slot + 6)? {
                    0x201 => Sampler::Renderer(cstr(p.ptr(slot + 8)?)?),
                    0x202 => Sampler::Material(p.u32(p.ptr(p.ptr(slot + 12)?)?)?),
                    _ => continue,
                };
                ensure!(samplers.insert(p.u16(slot)?, input).is_none(), "duplicate UC1 particle texture unit");
            }
            let state = [0x20, 0x24, 0x30, 0x34].map(|offset| p.u32(data + offset))
                .into_iter().collect::<Result<Vec<_>>>()?.try_into().unwrap();
            list.push(Pass { vertex_instructions, fragment_bytes, shader_index, draw_mode, vertex_hash,
                fragment_hash, fragment_texture_reads, shaft_wgsl, mist_wgsl, splash_wgsl, flame_wgsl, samplers, shaft_sampler_words, shaft_gradient_clamped, state });
        }
        ensure!(found.insert(id, Material { name, passes: list }).is_none(),
            "duplicate UC1 particle material {id:08x}");
    }
    Ok(found)
}

/// Stock T0/T1 resources of the two same-code ray variants. Never merge
/// color and mask as the generic sprite backend would: the native FP
/// takes raw filtered X and XYZ lanes.
#[derive(Debug)]
pub(crate) struct ShaftTexture {
    pub(crate) packed: Vec<u8>,
    pub(crate) name: String,
    pub(crate) size: [u32; 2],
    pub(crate) levels:u32,
}

pub(crate) fn shaft_texture(p:&crate::mesh::Loaded, reader:&dyn crysirror_core::service::AssetReader,
    id:u32) -> Result<ShaftTexture> {
    const SHAFT_FILES: [(u32,&str,[u32;2],u32);2]=[
        (0x1957_7640,"fog-trans.tga",[512,512],10),
        (0x95b2_a4a5,"lightshaft-color.tga",[128,128],8),
    ];
    let (_,name,size,levels)=SHAFT_FILES.iter().find(|(k,..)|*k==id).context("UC1 shaft file SID")?;
    native_particle_texture(p,reader,id,name,*size,*levels)
}

pub(crate) fn mist_texture(p:&crate::mesh::Loaded, reader:&dyn crysirror_core::service::AssetReader,
    id:u32) -> Result<ShaftTexture> {
    let name=match id {
        0xe32f_1192 => "clouds-height.tga",
        0xcb8f_0fc3 => "mist-color.tga",
        _ => anyhow::bail!("UC1 mist file SID {id:08x}"),
    };
    native_particle_texture(p,reader,id,name,[256,256],9)
}

pub(super) fn native_particle_texture(p:&crate::mesh::Loaded, reader:&dyn crysirror_core::service::AssetReader,
    id:u32,name:&str,size:[u32;2],levels:u32) -> Result<ShaftTexture> {
    let mut candidates=p.directory.items.iter().filter(|item|item.kind=="VRAM_DESC"
        && p.u32(item.payload_offset as usize+12).ok()==Some(id));
    let at=candidates.next().context("UC1 native particle original texture descriptor")?.payload_offset;
    ensure!(candidates.next().is_none(),"duplicate UC1 native particle texture descriptor");
    let d=crate::texture::VramDesc::read(reader,at)?;
    ensure!((d.id,[d.width,d.height],d.levels)==(id,size,levels) && d.name.contains(name),
        "UC1 native particle stock sampler resource profile");
    let packed=d.encode_native_2d_bc(reader,p.directory.texture_base)?;
    let verified=crysirror_scene::program::decode_bc_texture(&packed)?.context("UC1 native particle BC upload")?;
    ensure!(verified.levels.len()==levels as usize,"UC1 native particle BC authored level count");
    Ok(ShaftTexture{packed,name:d.name,size,levels})
}

/// Particle manager reset/stock-process epoch (16-bit). This isn't a
/// per-frame counter: the retail notification at 0x493180 does the
/// teardown and increment only for event 3; cold construction zeros it.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ManagerEpoch(u16);
#[allow(dead_code)]
impl ManagerEpoch {
    pub(crate) fn notify(&mut self, event: u32) -> bool {
        if event != 3 { return false; }
        self.0 = self.0.wrapping_add(1);
        true
    }
}

/// One native ParticleSpawner's replay gate. The native loader records the
/// epoch and clears its old slot *before* resolving/allocating the group,
/// and does not retry a failed lookup until event 3 changes the epoch.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OwnerLifecycle {
    last_epoch: u16,
    slot: Option<std::num::NonZeroU32>,
}
impl Default for OwnerLifecycle {
    fn default() -> Self { Self { last_epoch: u16::MAX, slot: None } }
}
#[allow(dead_code)]
impl OwnerLifecycle {
    pub(crate) fn is_live(self) -> bool { self.slot.is_some() }

    pub(crate) fn refresh(
        &mut self, epoch: ManagerEpoch, allocate: impl FnOnce() -> Option<std::num::NonZeroU32>,
    ) -> bool {
        if self.last_epoch == epoch.0 { return false; }
        self.last_epoch = epoch.0;
        self.slot = None;
        self.slot = allocate();
        true
    }

    /// Retail 0x115e78 first resolves and validates the slot generation.
    /// The resolver owns flags 0x6000 and returns false for lost handles.
    pub(crate) fn release(&mut self, mark: impl FnOnce(std::num::NonZeroU32) -> bool) -> bool {
        if !self.slot.is_some_and(mark) { return false; }
        self.slot = None;
        true
    }
}

#[test]
fn stock_uc1_particle_owner_is_bound_to_the_manager_epoch_not_the_frame() {
    use std::num::NonZeroU32;
    let mut manager = ManagerEpoch::default();
    let mut owner = OwnerLifecycle::default();
    assert!(owner.refresh(manager, || None));
    assert!(!owner.refresh(manager, || panic!("retry in the same epoch")));
    assert!(!manager.notify(2));
    assert!(!owner.refresh(manager, || panic!("event 2 does not respawn")));
    assert!(manager.notify(3));
    assert!(owner.refresh(manager, || NonZeroU32::new(20)));
    assert!(!owner.release(|slot| { assert_eq!(slot.get(), 20); false }));
    assert!(owner.release(|slot| { assert_eq!(slot.get(), 20); true }));
    assert!(!owner.release(|_| panic!("already gone")));
    assert!(!owner.refresh(manager, || panic!("same epoch after release")));
    manager.0 = u16::MAX;
    assert!(manager.notify(3));
    assert_eq!(manager, ManagerEpoch(0));
}

/// The four operations used by the stock temple-god-ray initializer
/// and update streams. The caller supplies already resolved SPU pages:
/// per-particle, the selected parent-geometry slice, and packed constants.
/// The scheduler (binding those pages at real birth time) is separate.
#[allow(dead_code)]
pub(crate) struct DispatchFrame<'a> {
    pub(crate) particle: &'a mut [u32; 32],
    pub(crate) group: &'a [u32; 32],
    pub(crate) constants: &'a [u32],
}

#[allow(dead_code)]
impl DispatchFrame<'_> {
    fn read(&self, offset: u16, lane: usize) -> Result<u32> {
        ensure!(offset & 3 == 0, "unaligned UC1 particle operand");
        let (data, index): (&[u32], usize) = match offset {
            0..=127 => (&*self.particle,usize::from(offset)/4),
            128..=255 => (self.group,usize::from(offset-128)/4),
            384.. => (self.constants,usize::from(offset-384)/4),
            _ => anyhow::bail!("unsupported UC1 particle indexed/random operand"),
        };
        data.get(index+lane).copied().context("UC1 particle operand bounds")
    }

    fn vec3(&self,offset:u16)->Result<[f32;3]> {
        Ok([self.read(offset,0)?,self.read(offset,1)?,self.read(offset,2)?].map(f32::from_bits))
    }

    pub(crate) fn execute(&mut self, commands: &[LegacyDispatch]) -> Result<()> {
        for LegacyDispatch {opcode,arguments:[dst,a,b,c,_,_,_]} in commands.iter().copied() {
            ensure!(dst & 3 == 0 && dst<128,"UC1 shaft must write its own particle lanes");
            let dst=usize::from(dst)/4;
            if opcode==4 {
                // 0x9864 resolves the source then copies an unchanged
                // 32-bit word; in particular do not canonicalize NaN or -0.
                self.particle[dst]=self.read(a,0)?;
                continue;
            }
            if opcode==0x14 {
                // a3b8..a4f4 packs one raw word from each of the
                // three source operands, independently of their pages.
                let value=[self.read(a,0)?,self.read(b,0)?,self.read(c,0)?];
                self.particle.get_mut(dst..dst+3).context("UC1 particle result bounds")?
                    .copy_from_slice(&value);
                continue;
            }
            let xyz: [f32; 3] = match opcode {
                0x16 => { // 0xa868: packed three-component add
                    let (a,b)=(self.vec3(a)?,self.vec3(b)?);
                    std::array::from_fn(|i|a[i]+b[i])
                },
                0x19 => { // 0x9aa0: vector + scalar * vector, FMA
                    let (a,b,c)=(self.vec3(a)?,self.vec3(b)?,f32::from_bits(self.read(c,0)?));
                    std::array::from_fn(|i|c.mul_add(b[i],a[i]))
                },
                0x2b => { // 0x7cc0: vector + 2 * (qw cross0 + cross1)
                    let (q,v,w)=(self.vec3(a)?, self.vec3(b)?,f32::from_bits(self.read(a,3)?));
                    let cross = |a:[f32;3],b:[f32;3]| -> [f32;3] { std::array::from_fn(|i|{
                        let (j,k)=((i+1)%3,(i+2)%3);
                        (-b[j]).mul_add(a[k],a[j]*b[k])
                    })};
                    let d=cross(q,v); let e=cross(q,d);
                    std::array::from_fn(|i|2f32.mul_add(w.mul_add(d[i],e[i]),v[i]))
                }
                _=>anyhow::bail!("unsupported UC1 particle opcode {opcode:#x}"),
            };
            self.particle.get_mut(dst..dst+3).context("UC1 particle result bounds")?
                .copy_from_slice(&xyz.map(f32::to_bits));
        }
        Ok(())
    }
}

/// Distance-only visibility for an original axial shaft. The cull SPU
/// 0x815c..0x82e4 has open interpolation ranges: at the exact outside
/// boundary itself the original comparison falls through to 1, not 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShaftDistance([f32; 4]);

impl ShaftDistance {
    fn new(lanes: [f32; 4]) -> Option<Self> {
        let [n0,n1,f0,f1] = lanes;
        (lanes.into_iter().all(f32::is_finite) &&
            0. <= n0 && n0 < n1 && n1 <= f0 && f0 < f1).then_some(Self(lanes))
    }

    pub(crate) fn lanes(self) -> [f32; 4] { self.0 }

    pub(crate) fn opacity(self, distance: f32) -> Option<f32> {
        if !distance.is_finite() || distance < 0. { return None; }
        let [n0,n1,f0,f1] = self.0;
        Some(if distance < n0 || distance > f1 {
            0.
        } else if distance > n0 && distance < n1 {
            (distance - n0) * (1. / (n1 - n0))
        } else if distance > f0 && distance < f1 {
            (distance - f0).mul_add(-1. / (f1 - f0), 1.)
        } else { 1. })
    }

    /// The SPU uses estimate + refine for square root; we use IEEE
    /// square root on the same left-to-right squared distance.
    pub(crate) fn from_points(self, eye: [f32; 3], centre: [f32; 3]) -> Option<f32> {
        let [x,y,z] = std::array::from_fn(|i| eye[i] - centre[i]);
        self.opacity(((x*x + y*y) + z*z).sqrt())
    }
}

/// Stock particle_cull 0x41b8..0x4268 computes the sphere radius from
/// the xyz length of a weighted sum of the already-sized basis columns.
#[allow(dead_code)]
pub(crate) fn stock_axial_radius(columns: [[f32;4];4], emitter_flags: u32) -> Option<f32> {
    if columns[..3].iter().flatten().any(|v|!v.is_finite()) { return None; }
    // fsmbi 0x8800 => X/Y * .5. fsmbi 0x0080 => Z * .5.
    let weights = if emitter_flags & 0x200 == 0 { [0.5,0.5,0.] } else { [0.,0.,0.5] };
    let [x,y,z] = std::array::from_fn(|i|
        columns[2][i].mul_add(weights[2], columns[1][i].mul_add(weights[1], columns[0][i]*weights[0])));
    let square = (x*x + y*y) + z*z;
    square.is_finite().then(|| if square >= f32::MIN_POSITIVE {square.sqrt()} else {0.})
}

/// Stock particle_cull 0x8010 consumes five already-built camera
/// plane rows. An exactly tangent sphere is admitted. No sixth/far
/// plane is inserted here: distance culling is a separate stage.
#[allow(dead_code)]
pub(crate) fn stock_sphere_in_planes(planes: [[f32;4];5], centre: [f32;3], radius: f32) -> Option<bool> {
    if !radius.is_finite() || radius < 0. ||
        planes.iter().flatten().copied().chain(centre).any(|v| !v.is_finite()) { return None; }
    let [x,y,z] = centre;
    for [nx,ny,nz,d] in planes {
        let edge = (((nx*x + ny*y) + nz*z) + d) + radius;
        if !edge.is_finite() { return None; }
        if edge < 0. { return Some(false); }
    }
    Some(true)
}

/// A prepared, non-live axial group packet. The renderer and particle
/// scheduler still own the admission/lifetime of an individual instance.
#[derive(Clone, Debug)]
pub(crate) struct PreparedShaft {
    pub(crate) position: [f32;3],
    pub(crate) scale: [f32;3],
    pub(crate) initial_xy: [f32;2],
    pub(crate) distance: ShaftDistance,
    pub(crate) color: [f32;4],
    pub(crate) rotation: [f32;4],
    material: u32,
    emitter_flags: u32,
    pivot: [f32;3],
    size: [f32;3],
}

impl PreparedShaft {
    pub(crate) fn from_spawner(group:&Group, s:&crate::scene::SpawnerRecord) -> Result<Option<Self>> {
        let Some(e)=group.emitters.first().filter(|e| e.variant==0xa1) else { return Ok(None); };
        if !matches!(group.name.as_str(),"group-temple-god-ray"|"group-temple-god-ray-big"|"group-temple-god-ray-huge") {
            return Ok(None);
        }
        let Some([sx,sy,sz,_])=s.properties.iter().find_map(|(key,value)|match value {
            crate::ss::Property::Vec4(v) if *key==LOCATOR_SCALE=>Some(*v),
            _=>None,
        }) else { return Ok(None); };
        // 0x1160cc..0x116120 prepares this layout; 0x495f4c..0x495f90
        // copies it into the per-parent frame consumed by the SPU VM.
        let mut geometry=[0;32];
        geometry[0..4].copy_from_slice(&s.rotation.map(f32::to_bits));
        geometry[4..7].copy_from_slice(&s.position.map(f32::to_bits));
        geometry[8..11].copy_from_slice(&[sx,sy,sz].map(f32::to_bits));
        // The ordinary SPU birth pack at 0xda7c..0xdb70 copies the
        // parent's quaternion and size before the authored init program.
        // This source has no bone-relative axes/positions.
        let mut props=[0;32];
        props[..4].copy_from_slice(&geometry[..4]);
        props[8..11].copy_from_slice(&geometry[8..11]);
        let mut frame=DispatchFrame{particle:&mut props,group:&geometry,constants:&group.constants};
        frame.execute(&e.dispatch[0])?;
        let position=frame.vec3(0x10)?;
        let size=frame.vec3(0x20)?;
        let initial_xy=[size[0],size[1]];
        let rotation=[frame.read(0,0)?,frame.read(0,1)?,frame.read(0,2)?,frame.read(0,3)?].map(f32::from_bits);
        // This exact family authors only position += constants[0] *
        // velocity on update. The installed first constant is zero,
        // and there is no other color/size/orientation animation.
        ensure!(e.dispatch[1].as_slice()==[LegacyDispatch{opcode:0x19,arguments:[0x10,0x10,0x40,0x180,0,0,0]}]
            && group.constants.first()==Some(&0),"UC1 shaft unsupported live emitter");
        let [material]=*e.materials.as_slice() else { anyhow::bail!("UC1 axial shaft material list") };
        let color=[frame.read(0x30,0)?,frame.read(0x30,1)?,frame.read(0x30,2)?,frame.read(0x30,3)?].map(f32::from_bits);
        ensure!(position.into_iter().chain(size).chain(rotation).chain(color).all(|x|x.is_finite()),
            "nonfinite prepared UC1 shaft lanes");
        Ok(Some(Self{position,scale:[sx,sy,sz],initial_xy,color,rotation,size,pivot:e.pivot_factors,emitter_flags:e.variant,material,
            distance:e.shaft_distance.context("original UC1 shaft distance declaration")?}))
    }

    pub(crate) fn draw(&self, camera:&crysirror_scene::Camera, canvas:[u32;2], origin:glam::Vec3)
        -> Option<(u32,[[f32;4];4],[f32;4],[f32;4])> {
        use glam::{Mat4,Quat,Vec3};
        if canvas.contains(&0) || camera.orthographic.is_some() || self.emitter_flags!=0xa1 { return None; }
        let eye=Vec3::from_array(camera.eye);
        let target=Vec3::from_array(camera.target);
        let forward=(target-eye).try_normalize()?;
        let q=Quat::from_array(self.rotation);
        let axes=Mat4::from_quat(q);
        let basis=AxialBasis::stock((axes.y_axis.truncate()).to_array(),forward.to_array(),axes.z_axis.truncate().to_array())?;
        let mut cols=basis.orient_columns(AxialBasis::sized_columns(self.size,self.pivot)?);
        let position=Vec3::from_array(self.position)-origin;
        let radius=stock_axial_radius(cols,self.emitter_flags)?;
        let view=Mat4::look_at_rh(eye,target,Vec3::from_array(camera.up));
        let clip=(camera.projection(canvas[0] as f32 / canvas[1] as f32)*view).transpose();
        let sides=[clip.w_axis+clip.x_axis,clip.w_axis-clip.x_axis,
            clip.w_axis+clip.y_axis,clip.w_axis-clip.y_axis,clip.z_axis];
        let planes=sides.map(|v|(v/v.truncate().length()).to_array());
        if !stock_sphere_in_planes(planes,position.to_array(),radius)? { return None; }
        let visibility=self.distance.from_points(camera.eye,position.to_array())?;
        let color=shaft::stock_constant_color(self.color,visibility)?;
        if color[3]==0. { return None; }
        for i in 0..3 { cols[3][i]+=position[i]; }
        Some((self.material,cols,shaft::stock_radial_length(self.size),color))
    }
}

/// The original cull job's flags +0xb0 bit 0x20 takes 0x0544→0x0ad8.
/// It keeps the owner's axial vector, projects the negative view axis
/// onto its plane and normalizes only the projection; parallel views
/// keep the already resolved fallback. The lateral vector uses the
/// exact old axis × facing component order. Rendering still requires
/// the original draw packet, depth and shadow inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct AxialBasis {
    pub(crate) lateral: [f32; 3],
    pub(crate) axial: [f32; 3],
    pub(crate) facing: [f32; 3],
}

#[allow(dead_code)]
impl AxialBasis {
    pub(crate) fn stock(axial: [f32; 3], view: [f32; 3], parallel_fallback: [f32; 3]) -> Option<Self> {
        if axial.into_iter().chain(view).chain(parallel_fallback).any(|v|!v.is_finite()) { return None; }
        let camera = view.map(|v|-v);
        let dot = (axial[0]*camera[0] + axial[1]*camera[1]) + axial[2]*camera[2];
        let corrected: [f32; 3] = std::array::from_fn(|i|(-axial[i]).mul_add(dot,camera[i]));
        let m = corrected.map(|v|v*v);
        let len2 = (m[0]+m[1])+m[2];
        if !len2.is_finite() { return None; }
        // The host uses a correctly rounded floating-point sqrt; the
        // stock SPU uses an estimate and one Newton iteration.
        let facing = if len2 > f32::from_bits(0x0da2_425f) {
            let inverse = len2.sqrt().recip();
            corrected.map(|v|v*inverse)
        } else { parallel_fallback };
        let lateral = std::array::from_fn(|i| {
            let (j,k) = ((i+1)%3,(i+2)%3);
            (-facing[j]).mul_add(axial[k],axial[j]*facing[k])
        });
        Some(Self { lateral, axial, facing })
    }

    /// Build the four native input columns for the ordinary live-size path
    /// (particle_cull 0x32a8..0x3378), before applying orientation.
    pub(crate) fn sized_columns(size: [f32; 3], pivot: [f32; 3]) -> Option<[[f32; 4]; 4]> {
        if size.into_iter().chain(pivot).any(|v|!v.is_finite()) { return None; }
        let [dx, dy, dz] = std::array::from_fn(|i| size[i] * -pivot[i]);
        if ![dx,dy,dz].iter().all(|v|v.is_finite()) { return None; }
        let [x, y, z] = size;
        Some([[x,0.,0.,0.], [0.,y,0.,0.], [0.,0.,z,0.], [dx,dy,dz,1.]])
    }

    /// Compose the four original particle-local columns with the resolved
    /// axial basis (particle_cull 0x0550..0x0624). The final native packet
    /// position is a separate stage; these columns preserve input W.
    pub(crate) fn orient_columns(self, local: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
        local.map(|[x, y, z, w]| {
            let [a, b, c] = std::array::from_fn(|i| {
                self.facing[i].mul_add(z, self.axial[i].mul_add(y, self.lateral[i] * x))
            });
            [a, b, c, w]
        })
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axial_particle_basis_matches_original_cull_job_rows() {
        // Independent replay of the original instructions 0x0ad8..0x0bac
        // using the same group stream entry (normal sqrt seed).
        for (axis, view, backup, side, face) in [
            ([0.,1.,0.],[0.,0.,1.],[1.,0.,0.],[-1.,0.,0.],[0.,0.,-1.]),
            ([0.,1.,0.],[0.,1.,0.],[1.,0.,0.],[0.,0.,-1.],[1.,0.,0.]),
            ([0.,1.,0.],[0.6,0.,0.8],[1.,0.,0.],[-0.8,0.,0.6],[-0.6,0.,-0.8]),
            ([0.6,0.8,0.],[0.,0.,1.],[1.,0.,0.],[-0.8,0.6,0.],[0.,0.,-1.]),
            ([0.,0.,1.],[-0.8,0.6,0.],[0.,1.,0.],[0.6,0.8,0.],[0.8,-0.6,0.]),
        ] {
            assert_eq!(AxialBasis::stock(axis,view,backup),
                Some(AxialBasis{lateral:side,axial:axis,facing:face}));
        }
        assert!(AxialBasis::stock([0.,1.,0.],[0.,f32::NAN,1.],[1.,0.,0.]).is_none());
    }

    #[test]
    fn axial_particle_columns_match_stock_spu_order() {
        // Independently replayed stock instructions 0x0ad8..0x0624 with
        // four mixed columns, including the non-unit W lane.
        let columns = [[2.,3.,5.,7.],[-2.,4.,-8.,1.],[0.25,-0.5,1.5,0.],[11.,13.,17.,1.]];
        for (axis, view, expected) in [
            ([0.,1.,0.],[0.,0.,1.], [[-2.,3.,-5.,7.],[2.,4.,8.,1.],[-0.25,-0.5,-1.5,0.],[-11.,13.,-17.,1.]]),
            ([0.,1.,0.],[0.,1.,0.], [[5.,3.,-2.,7.],[-8.,4.,2.,1.],[1.5,-0.5,-0.25,0.],[17.,13.,-11.,1.]]),
            ([0.,1.,0.],[0.6,0.,0.8], [[-4.6,3.,-2.8,7.],[6.4,4.,5.2,1.],[-1.1,-0.5,-1.05,0.],[-19.,13.,-7.,1.]]),
            ([0.6,0.8,0.],[0.,0.,1.], [[0.2,3.6,-5.,7.],[4.,2.,8.,1.],[-0.5,-0.25,-1.5,0.],[-1.,17.,-17.,1.]]),
        ] {
            let actual = AxialBasis::stock(axis,view,[1.,0.,0.]).unwrap().orient_columns(columns);
            for (a,b) in actual.into_iter().flatten().zip(expected.into_iter().flatten()) {
                assert!((a-b).abs() < 0.000002, "{a} != {b}");
            }
        }
    }

    #[test]
    fn axial_particle_size_and_pivot_match_stock_stream() {
        for (size, pivot, expected) in [
            ([2.,3.,5.],[0.25,-0.5,1.5],[-0.5,1.5,-7.5]),
            ([0.,16.,2.],[1.,1.,1.],[-0.0,-16.,-2.]),
            ([0.6,-1.5,0.125],[2.,0.25,-4.],[-1.2,0.375,0.5]),
        ] {
            let cols = AxialBasis::sized_columns(size,pivot).unwrap();
            let [x,y,z] = size;
            let [a,b,c] = expected;
            assert_eq!(cols.map(|c| c.map(f32::to_bits)),
                [[x,0.,0.,0.],[0.,y,0.,0.],[0.,0.,z,0.],[a,b,c,1.]].map(|c| c.map(f32::to_bits)));
        }
        assert!(AxialBasis::sized_columns([f32::MAX,1.,1.],[2.,1.,1.]).is_none());
    }

    #[test]
    fn stock_shaft_dispatch_matches_original_spu_command_rows() -> Result<()> {
        let row=|opcode, dst,a,b,c| LegacyDispatch{opcode,arguments:[dst,a,b,c,0,0,0]};
        let mut particle=[0;32];
        let mut group=[0;32];
        let mut constant=[0;16];
        constant[12]=0x4e3e_bc20;
        constant[13]=0x8000_0000;
        let mut frame=DispatchFrame{particle:&mut particle, group:&group, constants:&constant};
        frame.execute(&[row(4,0x64,0x1b0,0,0),row(4,0x10,0x1b4,0,0)])?;
        assert_eq!(particle[0x64/4],0x4e3e_bc20);
        assert_eq!(particle[0x10/4],0x8000_0000);
        let write_at=|page:&mut [u32], at:usize, values:[f32;4]|page[at..at+4].copy_from_slice(&values.map(f32::to_bits));
        for (op,q,expected) in [
            (0x2b,[0.,0.,0.,1.],[2.,3.,4.]),
            (0x2b,[0.,0.,std::f32::consts::FRAC_1_SQRT_2,std::f32::consts::FRAC_1_SQRT_2],[-2.9999995,2.0000002,4.]),
            (0x2b,[1.,0.,0.,0.],[2.,-3.,-4.]),
            (0x16,[0.;4],[3.,5.,7.]),
            (0x19,[0.;4],[3.25,5.5,7.75]),
        ] {
            write_at(&mut particle,4,[2.,3.,4.,f32::from_bits(0x1234)]);
            write_at(&mut particle,16,[10.,20.,30.,80.]);
            write_at(&mut group,0,q);
            write_at(&mut group,4,[1.,2.,3.,7.]);
            constant[0]=0.125f32.to_bits();
            let mut frame=DispatchFrame{particle:&mut particle, group:&group, constants:&constant};
            let args=match op {
                0x2b=>row(op,0x10,0x80,0x10,0),
                0x16=>row(op,0x10,0x90,0x10,0),
                _=>row(op,0x10,0x10,0x40,0x180)
            };
            frame.execute(&[args])?;
            let xyz=frame.vec3(0x10)?;
            assert!(xyz.into_iter().zip(expected).all(|(a,b)|(a-b).abs()<0.000001));
            assert_eq!(particle[7],0x1234);
        }
        let mut frame=DispatchFrame{particle:&mut particle, group:&group, constants:&constant};
        assert!(frame.execute(&[row(4,0x10,0x100,0,0)]).is_err());
        assert!(frame.execute(&[row(0x19,0x78,0x10,0x40,0x180)]).is_err());
        Ok(())
    }

    #[test]
    fn stock_uc1_shaft_distance_keeps_the_open_fade_intervals() {
        let profile=ShaftDistance::new([10.,14.,70.,80.]).unwrap();
        let original=[
            (0.,0.),(9.,0.),(10.,1.),(10.5,0.125),(12.,0.5),(13.5,0.875),(14.,1.),
            (20.,1.),(69.5,1.),(70.,1.),(72.5,0.75),(75.,0.5),(79.5,0.049999986),
            (80.,1.),(80.5,0.),(100.,0.),
        ];
        for (distance, opacity) in original {
            assert!((profile.opacity(distance).unwrap()-opacity).abs()<=0.00000012, "{distance}");
        }
        assert_eq!(profile.from_points([8.,5.,4.],[4.,5.,4.]),Some(0.));
        assert_eq!(profile.from_points([13.,5.,4.],[1.,5.,4.]),Some(0.5));
        assert!(profile.opacity(f32::NAN).is_none());
        assert!(ShaftDistance::new([10.,10.,70.,80.]).is_none());
    }

    #[test]
    fn stock_uc1_shaft_radius_and_five_cull_planes_are_separate_from_distance() {
        let columns = [[6.,0.,0.,0.],[0.,8.,0.,0.],[0.,0.,10.,0.],[17.,3.,5.,1.]];
        assert_eq!(stock_axial_radius(columns,0xa1),Some(5.));
        let scaled = [[6.,0.,0.,0.],[0.,8.,0.,0.],[0.,0.,14.,0.],[17.,3.,5.,1.]];
        assert_eq!(stock_axial_radius(scaled,0xa1),Some(5.));
        assert_eq!(stock_axial_radius(scaled,0x2a1),Some(7.));
        let planes = [[1.,0.,0.,10.],[-1.,0.,0.,10.],[0.,1.,0.,10.],[0.,-1.,0.,10.],[0.,0.,-1.,-1.]];
        for centre in [[15.,0.,-128.],[-15.,0.,-128.],[0.,15.,-128.],[0.,-15.,-128.],[0.,0.,4.]] {
            assert_eq!(stock_sphere_in_planes(planes,centre,5.),Some(true));
        }
        for centre in [[15.01,0.,-128.],[-15.01,0.,-128.],[0.,15.01,-128.],[0.,-15.01,-128.],[0.,0.,4.01]] {
            assert_eq!(stock_sphere_in_planes(planes,centre,5.),Some(false));
        }
        assert_eq!(stock_sphere_in_planes(planes,[0.,0.,f32::NAN],5.),None);
    }

    #[test]
    #[ignore = "uses the installed original UC1 particle data and EBOOT"]
    fn stock_uc1_particle_bank_resolves_legacy_temple_rows() -> Result<()> {
        let disc = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let elf = std::fs::read(disc.ancestors().nth(2).context("original USRDIR")?.join("EBOOT.elf"))?;
        let word = |a: usize| u32::from_be_bytes(elf[a - 0x10000..a - 0x10000 + 4].try_into().unwrap());
        for (va, op) in [(0x48fbe8,0xb39d_0020),(0x493180,0x2f84_0003),
            (0x49334c,0xa139_0020),(0x493358,0x3929_0001),(0x493368,0xb139_0020),
            (0x115950,0xb01f_0114),(0x115f78,0xa069_0020),(0x115f80,0xa01f_0114),
            (0x116034,0xb07f_0114),(0x11603c,0x9272_000c),(0x11612c,0x9072_000c),
            (0x115ef8,0x6000_6000),(0x115f10,0x9123_000c)] {
            assert_eq!(word(va),op);
        }
        assert_eq!(word(0x1160ec), 0x90fb_0000);
        assert_eq!(word(0x1160dc), 0x92db_0010);
        assert_eq!(word(0x116118), 0x917b_0020);
        assert_eq!(word(0x116120), 0x4838_0229);
        assert_eq!(word(0x495f68), 0x9017_0000);
        assert_eq!(word(0x495f7c), 0x90b7_0010);
        assert_eq!(word(0x495f88), 0x93b7_0020);
        assert_eq!(word(0x8c558), 0x3800_0206);
        assert_eq!(word(0x8c560), 0x5007_e006);
        assert_eq!(word(0x8c564), 0x90e8_0008);
        assert_eq!(word(0x8c8d0), 0x3800_0206);
        assert_eq!(word(0x8c8d4), 0x5006_e006);
        for (va, op) in [(0x499f30,0x8123_3690),(0x499f3c,0x1d29_002c),
            (0x499f50,0x912b_1e04),(0x49b2f0,0x3963_3310),(0x49b31c,0x7c00_49ce),
            (0x49b320,0x3923_3360),(0x49b32c,0x3923_33b0),(0x49b338,0x3923_3400),
            (0x4a09cc,0x6084_bb1a),(0x4a09d8,0x639c_0001),(0x4a0a94,0x3800_0040),
            (0x8e704,0x813e_82ec),(0x8e760,0x9001_0170),(0x8eb30,0xf801_0090),
            (0x165e00,0x80a1_0674),(0x165fc8,0x7c00_29ce),
            (0x8f26c,0xc1a9_00d0),(0x8f2d0,0x1129_016b),(0x8f2f8,0x38c6_0770),
            (0x8f330,0x10a9_39ae),(0x8f358,0x10a8_502e),(0x8f368,0x10ac_3a6e),
            (0x8f378,0x10ad_0aee),(0x8f3d8,0x7c07_31ce)] {
            assert_eq!(word(va),op);
        }
        let u32_at = |offset| u32::from_be_bytes(elf[offset..offset + 4].try_into().unwrap());
        assert_eq!(u32_at(0x777294), 0x1001_0e98); // TOC 0x78efa8 - 32020
        assert_eq!(&elf[0x7c0870..0x7c0880], &[16,17,18,19,4,5,6,7,8,9,10,11,12,13,14,15]);
        assert_eq!(std::array::from_fn::<_,16,_>(|i| f32::from_bits(u32_at(0x7d0e98 + i*4))),
            [0.25,0.25,-0.25,0.25, 0.25,0.75,-0.25,0.25,
             0.25,0.25,-0.25,0.75, 0.25,0.75,-0.25,0.75]);
        for (offset, bits) in [(0x7772e4,200f32),(0x7772ec,16.),(0x7772f4,4.),
                (0x7772fc,9.),(0x777304,0.0625)] {
            assert_eq!(u32_at(offset), bits.to_bits());
        }
        assert_eq!(word(0x4b4c0),0x3800_04c0);
        assert_eq!(word(0x4b4d0),0x901f_002c);
        assert_eq!(word(0x4a6434), 0x1021_6b6e);
        assert_eq!(word(0x4a6438), 0x1001_532e);
        assert_eq!(word(0x4a6450), 0x393f_0290);
        for (va, op) in [(0x8e91c,0x104c_58ae),(0x166b28,0x1001_f84a),
            (0x166b5c,0x3c00_3f80),(0x166bc8,0x7c00_59ce),(0x166be8,0x7c00_39ce),
            (0x166c74,0x1023_306e),(0x166c90,0x116b_084a),(0x166cc4,0x7d60_39ce),
            (0x166d0c,0x11ad_032f),(0x166d58,0x7da0_39ce)] {
            assert_eq!(word(va),op);
        }
        for (va, op) in [(0x15d11c,0xc1a4_01d4),(0x15d130,0xc184_01d0),
            (0x15d204,0x118c_9aee),(0x15d230,0x7c20_31ce),(0x15d238,0x7d80_39ce),
            (0x15d24c,0xc004_01d0),(0x15d304,0x7c00_39ce),
            (0x92fc4,0xec00_4a3a),(0x92fc8,0xd01f_5374),(0x167184,0x1000_226e)] {
            assert_eq!(word(va),op);
        }
        assert_eq!(u32_at(0x77744c), 0x3fa6_d03e);
        assert_eq!(u32_at(0x777454), 0x3f66_6d5c);
        for (va, op) in [(0x8ec4c,0xedad_0032),(0x8edcc,0x38a5_0690),
            (0x8edd8,0x7ca0_29ce),(0x8edec,0x38a5_06a0),(0x8edf8,0x7ca0_29ce),
            (0x4a64ac,0x7c20_59ce),(0x4a64b8,0x7c00_29ce)] {
            assert_eq!(word(va),op);
        }
        for (offset, bits) in [(0x7772c8,0x3f7f_ff58),(0x7772c0,0xba83_126f),
            (0x7772d0,0x3f63_8e4b),(0x77730c,61f32.to_bits())] {
            assert_eq!(u32_at(offset), bits);
        }
        assert_eq!(word(0x4a64a8), 0x1021_502e);
        assert_eq!(word(0x4a64c0), 0x7c20_41ce);
        assert_eq!(u32::from_be_bytes(elf[0x81aff0..0x81aff4].try_into().unwrap()),2432f32.to_bits());
        assert_eq!(word(0x4925c4), 0x3c00_e575);
        assert_eq!(word(0x4925cc), 0x6000_36b9);
        assert_eq!(word(0x492930), 0x8335_0008);
        assert_eq!(word(0x4929d4), 0x8135_0028);
        assert_eq!(word(0x492ab0), 0x3b7b_0170);
        assert_eq!(word(0x492c18), 0x8095_0028);
        assert_eq!(word(0x492ca4), 0xa13f_0066);
        assert_eq!(word(0x492da8), 0x809f_002c);
        assert_eq!(word(0x492cc4), 0x817f_006c);
        assert_eq!(word(0x492ce0), 0x38a5_0010);
        assert_eq!(word(0x492cfc), 0x815f_0070);
        assert_eq!(word(0x492b4c), 0x8155_0018);
        assert_eq!(word(0x492c30), 0x93b8_005c);
        assert_eq!(word(0x492c34), 0x8095_002c);
        assert_eq!(word(0x492c44), 0x482c_c09d);

        assert_eq!(word(0x492d20), 0x396b_0010);
        assert_eq!(word(0x492de0), 0x809f_006c);
        assert_eq!(word(0x492dfc), 0x809f_0070);
        let cull = |a: usize| {
            const RAW:usize = 0x100c9080 - 0x100a0000 + 0x860000;
            u32::from_be_bytes(elf[RAW+a..RAW+a+4].try_into().unwrap())
        };
        assert_eq!(cull(0x20c), 0x3402_c32a);
        assert_eq!(cull(0x540), 0x1408_11bf);
        assert_eq!(cull(0x544), 0x2100_b2bf);
        assert_eq!(cull(0xae8), 0x482a_8447);
        assert_eq!(cull(0xb24), 0xd071_8bc7);
        assert_eq!(cull(0xb5c), 0x3720_1731);
        assert_eq!(cull(0xb7c), 0x81a3_8e0f);
        assert_eq!(cull(0xb90), 0xd182_c690);
        assert_eq!(cull(0xbac), 0x327f_3480);
        assert_eq!(cull(0x0554), 0x3400_ca3b);
        assert_eq!(cull(0x05a8), 0xe8b3_cb92);
        assert_eq!(cull(0x05d8), 0xe6b1_0e45);
        assert_eq!(cull(0x0618), 0x2400_1099);
        assert_eq!(cull(0x0624), 0x2400_d09d);
        assert_eq!(cull(0x32b4), 0x3403_53b5);
        assert_eq!(cull(0x335c), 0x58c2_cda8);
        assert_eq!(cull(0x3378), 0x2402_40a8);
        for (va, op) in [(0x41b8,0x182c_98b0),(0x41ec,0x852b_152b),
            (0x4220,0xe429_1123),(0x4264,0x8142_4588),(0x426c,0x3307_b480),
            (0x8014,0x3404_4195),(0x8030,0x3401_0a93),(0x810c,0x5884_510f),
            (0x8144,0x5841_8e02),(0x8164,0x3403_0d07),(0x81cc,0x5841_c8ce),
            (0x8234,0x5842_88a6),(0x828c,0x58ca_848b),(0x82dc,0xd60c_5933)] {
            assert_eq!(cull(va),op);
        }
        let calc = |a: usize| {
            const RAW: usize = 0x100b2f80 - 0x100a0000 + 0x860000;
            u32::from_be_bytes(elf[RAW+a..RAW+a+4].try_into().unwrap())
        };
        for (jump, handler) in [(0x6840,0x9864),(0x68dc,0x7cc0),(0x6888,0xa868),(0x6894,0x9aa0)] {
            assert_eq!(calc(jump),handler+0x4000);
        }
        assert_eq!(calc(0x19b0),0x1c17_0204);
        assert_eq!(calc(0x98cc),0x2400_01bf);
        assert_eq!(calc(0x9c28),0xe0e7_0bd0);
        assert_eq!(calc(0xa9a0),0x5881_c986);
        assert_eq!(calc(0x7e50),0xe790_a041);
        let os = std::fs::read(disc.join("dc1/particles.bin"))?;
        let bank = Bank::parse(&os)?;
        assert_eq!(bank.groups.len(), 496);
        assert_eq!(bank.groups.values().map(|g| g.emitters.len()).sum::<usize>(), 848);
        for (group, expected) in [
            ("group-temple-god-ray", &[("part-temple-god-ray", 0xa1)][..]),
            ("group-temple-god-ray-big", &[("part-temple-god-ray-big", 0xa1),
                ("part-temple-god-ray-big-dust", 0)]),
            ("group-temple-god-ray-huge", &[("part-temple-god-ray-huge", 0xa1)]),
            ("group-temple-falls-mist1", &[("part-temple-falls-mist1", 4)]),
        ] {
            let g = bank.group(group).context("retail temple group")?;
            assert_eq!(g.emitters.iter().map(|e| (e.name.as_str(), e.variant)).collect::<Vec<_>>(), expected);
        }
        assert!(bank.group("group-temple-falls-mist").is_none());
        for (suffix, lanes) in [("",[10.,14.,70.,80.]),("-big",[10.,16.,50.,60.]),("-huge",[10.,16.,50.,60.])] {
            let profile=bank.group(&format!("group-temple-god-ray{suffix}")).unwrap()
                .emitters[0].shaft_distance.unwrap();
            assert_eq!(profile.lanes(),lanes);
        }
        assert!(bank.group("group-temple-falls-mist1").unwrap().emitters[0].shaft_distance.is_none());
        let shaft=&bank.group("group-temple-god-ray").unwrap().emitters[0].dispatch;
        assert_eq!(shaft[0].iter().map(|row|row.opcode).collect::<Vec<_>>(),
            [4,4,4,4,4,4,4,4,4,4,0x2b,0x2b,0x16]);
        assert_eq!(shaft[0][0].arguments,[0x64,0x1b0,0,0,0,0,0]);
        assert_eq!(shaft[1],[LegacyDispatch{opcode:0x19,arguments:[0x10,0x10,0x40,0x180,0,0,0]}]);
        for (name, initial_size, alpha) in [
            ("group-temple-god-ray",[3.,20.],0.6f32),
            ("group-temple-god-ray-big",[10.,30.],0.3),
            ("group-temple-god-ray-huge",[10.,30.],0.3),
        ] {
            let g=bank.group(name).unwrap();
            let mut particle=[0;32];
            let mut resolved_group=[0;32];
            resolved_group[3]=1f32.to_bits();
            resolved_group[4..7].copy_from_slice(&[10f32,20.,30.].map(f32::to_bits));
            let mut frame=DispatchFrame{particle:&mut particle,group:&resolved_group,constants:&g.constants};
            frame.execute(&g.emitters[0].dispatch[0])?;
            assert_eq!(frame.vec3(0x10)?,[10.,20.,30.]);
            assert_eq!(frame.read(0x64,0)?,0x4e3e_bc20);
            assert_eq!(frame.read(0x3c,0)?,alpha.to_bits());
            for (lane,f) in initial_size.into_iter().enumerate() {
                assert_eq!(f32::from_bits(frame.read(0x20,lane)?),f);
            }
            frame.execute(&g.emitters[0].dispatch[1])?;
            assert_eq!(frame.vec3(0x10)?,[10.,20.,30.]);
        }
        for (name, material) in [
            ("group-temple-god-ray", "General/Particles/lightshaft/Default"),
            ("group-temple-god-ray-big", "General/Particles/monastery_godray/Default"),
            ("group-temple-god-ray-huge", "General/Particles/monastery_godray/Default"),
            ("group-temple-falls-mist1", "General/Particles/mist/Default"),
        ] {
            let emitter = &bank.group(name).unwrap().emitters[0];
            let expected_pivot = if name == "group-temple-falls-mist1" { 0. } else { 0.5 };
            assert_eq!(emitter.pivot_factors, [0., expected_pivot, 0.]);
            assert_eq!(emitter.materials, [sid(material)]);
        }
        let end = u32::from_be_bytes(os[8..12].try_into().unwrap()) as usize;
        assert!(Bank::parse(&os[..end - 1]).is_err());
        Ok(())
    }
}
