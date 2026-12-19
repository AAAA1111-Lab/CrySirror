// SPDX-License-Identifier: MPL-2.0
//! Per-area render settings, `dc1.psarc/render-settings.bin`.
//!
//! The module holds 238 `render-settings-2` records named
//! `*AREA-render-settings-NN*` (`*%s-render-settings-%02i*`, `sub_1271E4`).
//! Trigger regions select them with a `render-settings` entry (`StringId`
//! value, `menu-temple-ingame10`'s region names
//! `*menu-temple-render-settings-01*`); cutscenes call
//! `set-render-settings`. Field names and offsets come from the module's
//! `render-settings-menu-entries` (records `{":name", offset, type, step,
//! step, min, max}` per group) and the group bases from the EBOOT's
//! settings writer (`sub_123C1C`): lighting at 0 (`:ambient-scale` +0xcc),
//! particles at 0x440 (tint, ambient, light-scale and shadow-colour RGBI), the
//! tonemap at 0x4b0, `:fog` at 0x1b0 and `:sky-fog` at 0x3d0 (the writer
//! prints both groups from these offsets). The fog writer (`sub_7587F8`)
//! turns the group into the shader terms of a Gaussian fog: opacity
//! `density·(1 − exp(−(max((w − start)/range, 0)·max(1 − (y −
//! height-start)/height-range, 0))²))` at view depth `w` and height `y`,
//! `density` applying only with a multiplier of at least 1. Other groups
//! (shadow, sky-fog, wind, sky, skydome, rain, environment) are
//! not mapped.
use crate::dc::Dc;
use anyhow::Result;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tonemap {
    /// Native method at +0x4b0. None denotes an unresolved cross-method blend.
    pub exposure_method: Option<u32>,
    pub light_range: [f32; 2],
    pub manual_exposure: f32,
    pub adaption_time: f32,
    pub set_point: f32,
    pub white: f32,
    pub shoulder: f32,
    pub linear: f32,
    pub angle: f32,
    pub toe: f32,
    pub toe_numerator: f32,
    pub toe_denominator: f32,
    pub exposure_bias: f32,
}

/// Authored input levels, adjustments, and output controls, kept separate
/// until interpolation (these are not the particle tint or sun).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostTint { fields: [[f32; 3]; 7] }
impl PostTint {
    /// Retail PPU 0x7833f8..0x7834c4 writes RGB scale and offset for the
    /// final post program, which consumes them after combining sharp/blur
    /// and bloom and before its filmic curve. The final multiply is not
    /// folded into the offset term.
    pub fn affine(self) -> Option<([f32; 3], [f32; 3])> {
        let [max, min, max_adj, min_adj, base, final_mul, final_add] = self.fields;
        let mut gain = [0.;3]; let mut offset = [0.;3];
        for i in 0..3 {
            let lo = min[i] + min_adj[i];
            let input_scale = base[i] / ((max[i] + max_adj[i]) - lo);
            gain[i] = input_scale * final_mul[i];
            offset[i] = final_add[i] - input_scale * (lo * base[i]);
            if !gain[i].is_finite() || !offset[i].is_finite() { return None; }
        }
        Some((gain,offset))
    }
}

/// The `:fog` group (record +0x1b0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    pub colour: [f32; 3],
    pub multiplier: f32,
    pub distance_start: f32,
    pub distance_range: f32,
    pub height_start: f32,
    pub height_range: f32,
    pub density: f32,
    pub noise_strength: f32,
    pub noise_far_range: [f32;3],
    pub noise_near_range: [f32;3],
    pub noise_far_speed: [f32;3],
    pub noise_near_speed: [f32;3],
    pub noise_near_fade: f32,
    pub noise_floor_start:f32,
    pub noise_floor_range:f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderSettings {
    pub particle_layer_distances:[f32;2],
    pub particle_edge_fixing_amount:f32,
    /// First light-info in the lighting group (the sun), before normalization.
    pub sun_direction: [f32; 3],
    pub sun_colour: [f32; 3],
    pub sun_intensity: f32,
    pub sun_shadow_distance: f32,
    /// Authored final cascade. Explicit split arrays override the nominal shadow range.
    pub sun_shadow_end: f32,
    pub ambient_scale: f32,
    /// Misc group +0, material vertex uniform g_basis3InGameScalar.
    pub baked_vertex_scale: f32,
    /// PPU 0x75915c: RGB multiplied by intensity, followed by signed angular endpoints.
    /// Keep raw intensities during area blends; multiply when installing the environment.
    pub snow_rim_irgb: [f32; 4],
    pub snow_scatter_irgb: [f32; 4],
    pub snow_angles: [f32; 4],
    /// Values authored for the particle system, **not** a screen grade or a
    /// material multiplier for the world sun. RGB × intensity.
    pub particle_tint: [f32; 3],
    pub particle_ambient: [f32; 3],
    pub particle_light_scale: [f32; 3],
    pub particle_shadow_colour: [f32; 3],
    pub fog: Fog,
    /// +0x218 floor density relative to regular density; independent sky +0x3d0..3f0.
    pub floor_density_scale:f32,
    pub sky_fog:[f32;9],
    pub tonemap: Tonemap,
    pub post_tint: PostTint,
    /// Retail BrightPass bank source, for the exact unblended menu region only.
    pub title_glow: Option<crate::title_glow::Author>,
    /// Authored fraction of scene luminance mixed in before per-channel levels (native +0x598).
    pub post_desaturation: f32,
    pub dof: crysirror_scene::view::DepthOfField,
}

const LIGHTING_AMBIENT_SCALE: u32 = 0xcc;
const PARTICLES: u32 = 0x440;
const TONEMAP: u32 = 0x4b0;
const FOG: u32 = 0x1b0;

/// BCUS98103 stores this group at offset 0 of the legacy record.
/// `*render-setting-menu-entries*` describes the fields; 0x16d550 and
/// 0x16df50 submit them at the same offsets. This is not RenderSettings2.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Uc1Lighting {
    pub shadow_distance: f32,
    pub ambient_scale: f32,
}
impl Uc1Lighting {
    /// 0x16e070..0x16e080: round B*t, then fuse A*(1-t) plus that term.
    pub fn blend(self, other: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a.mul_add(1. - t, b * t);
        Self {
            shadow_distance: mix(self.shadow_distance, other.shadow_distance),
            ambient_scale: mix(self.ambient_scale, other.ambient_scale),
        }
    }
}

/// Camera interval is timed from the last stable application (0x501684,
/// 0x501764), not from the first frame after entering the new region.
pub(crate) type Uc1RenderChoice = (u32, Option<(u32, f32)>);

#[derive(Debug, Default)]
pub(crate) struct Uc1RenderCamera {
    pub stable: Option<u32>,
    applied_at: f64,
    pub choice: Option<Uc1RenderChoice>,
}
impl Uc1RenderCamera {
    pub fn advance(&mut self, target: Option<u32>, seconds: f64, duration: f32) {
        let Some(b) = target else { return; };
        let elapsed = (seconds - self.applied_at) as f32;
        if let Some(a) = self.stable
            && a != b && duration.is_finite() && elapsed >= 0. && elapsed < duration
        {
            self.choice = Some((a, Some((b, elapsed / duration))));
        } else {
            self.choice = Some((b, None));
            self.stable = Some(b);
            self.applied_at = seconds;
        }
    }
}

/// Retail lookup uses the current DC export table (0x53308), including
/// cutscene records when loaded. Require both the UC1 export and class
/// to avoid accepting UI metadata/other assets or the sequel layout.
pub(crate) fn read_uc1_lighting(dc: &Dc, name: u32) -> Result<Option<Uc1Lighting>> {
    if !dc.uc1 { return Ok(None); }
    let Some(&at) = dc.symbols.get(&name) else { return Ok(None); };
    let m = &dc.mem;
    if m.type_of(at).ok() != Some(0x65ca_bc1c) ||
        at.checked_sub(4).and_then(|tag| m.u32(tag).ok()) != Some(0xbeee_60d8)
    {
        return Ok(None);
    }
    let (shadow_distance, ambient_scale) = (m.f32(at + 0xc0)?, m.f32(at + 0xcc)?);
    Ok((shadow_distance.is_finite() && ambient_scale.is_finite())
        .then_some(Uc1Lighting { shadow_distance, ambient_scale }))
}

/// Ordinary UC1 renderer settings read by the native cascade camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Uc1SunAtlasSettings {
    pub(crate) direction: [f32; 3],
    pub(crate) shadow_distance: f32,
    pub(crate) region_cap: f32,
    pub(crate) sampling_scale: f32,
    pub(crate) compare_bias: [f32; 2],
    pub(crate) uses_region_bias: bool,
}

impl Uc1SunAtlasSettings {
    pub(crate) fn blend(self, other: Self, t: f32) -> Option<Self> {
        if self.uses_region_bias != other.uses_region_bias || !(0. ..=1.).contains(&t) {
            return None;
        }
        let mix = |a: f32, b: f32| a.mul_add(1. - t, b * t);
        Some(Self {
            direction: std::array::from_fn(|i| mix(self.direction[i], other.direction[i])),
            shadow_distance: mix(self.shadow_distance, other.shadow_distance),
            region_cap: mix(self.region_cap, other.region_cap),
            sampling_scale: mix(self.sampling_scale, other.sampling_scale),
            compare_bias: std::array::from_fn(|i| mix(self.compare_bias[i], other.compare_bias[i])),
            uses_region_bias: self.uses_region_bias,
        })
    }
}

/// Original runtime record: 0x8e70c..0x8e7a4 selects RGB-independent sun
/// direction at +0x20..28; 0x8e63c..0x8e650 reads +0xc0 and +0x404
/// together. The +0x400 authored group is loaded by 0x16da3c..0x16da8c.
/// The +0xf8 receiver scale is multiplied by 61 at publication.
pub(crate) fn read_uc1_sun_atlas(dc: &Dc, name: u32) -> Result<Option<Uc1SunAtlasSettings>> {
    let Some(lighting) = read_uc1_lighting(dc, name)? else { return Ok(None); };
    let at = dc.symbols[&name];
    let m = &dc.mem;
    let out = Uc1SunAtlasSettings {
        direction: [m.f32(at + 0x20)?,m.f32(at + 0x24)?,m.f32(at + 0x28)?],
        shadow_distance: lighting.shadow_distance,
        region_cap: m.f32(at + 0x404)?,
        sampling_scale: m.f32(at + 0xf8)?,
        compare_bias: [m.f32(at + 0x108)?,m.f32(at + 0x10c)?],
        uses_region_bias: m.u32(at + 0x140)? == 0,
    };
    Ok(out.direction.iter().chain(&out.compare_bias).chain([out.region_cap,out.sampling_scale].iter())
        .all(|v| v.is_finite()).then_some(out))
}

/// UC1 group 5: 0x16d8c4..0x16d938 copies the authored particle
/// controls from +0x220 into the active bank. RGBI is distinct from
/// ambient/fog and from the sequel's +0x440 particle bank.
pub(crate) fn read_uc1_shaft_tint(dc: &Dc, name: u32) -> Result<Option<[f32; 4]>> {
    if read_uc1_lighting(dc,name)?.is_none() { return Ok(None); }
    let p = dc.symbols[&name] + 0x220;
    let [r,g,b,i] = [dc.mem.f32(p)?,dc.mem.f32(p+4)?,dc.mem.f32(p+8)?,dc.mem.f32(p+12)?];
    let tint=[r*i,g*i,b*i,0.];
    Ok(tint.into_iter().all(f32::is_finite).then_some(tint))
}

/// Legacy group +0x150, confirmed by the BCUS98103 setting copy at
/// 0x16d6f4 and the 0x9b670 fog panel; the sky group is separate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Uc1Fog([f32;10]);
impl Uc1Fog {
    pub(crate) fn blend(self,other:Self,t:f32)->Self {
        Self(std::array::from_fn(|i|self.0[i].mul_add(1.-t,other.0[i]*t)))
    }

    /// Direct UC1 material packet at 48b620 -> 48b398. The material
    /// requests sun coordinates (flag 0x200000), selecting ordinary
    /// fog range/density even though the sky has its own fog RGB.
    pub(crate) fn sky_material_uniforms(self)->Option<([f32;4],[f32;2])> {
        let [_,_,_,on,start,span,low,height,density,_]=self.0;
        if height==0. {return None;}
        let published=if on<1.{0.}else{density};
        Some(([start,span*f32::from_bits(0x3f55_224d),1./height,-low/height],[published,1.-published]))
    }

    /// Legacy forward fog constants consumed by the original water
    /// program: distance, reciprocal height and retained transmittance.
    pub(crate) fn forward(self)->Option<([f32;4],[f32;3],[f32;2])> {
        let [r,g,b,on,start,span,low,height,density,_distance_scale]=self.0;
        if span==0. || height==0. { return None; }
        let a=f32::from_bits(0x3f99_be61)/span;
        let d=if on<1.{0.}else{density};
        Some(([a,-start*a,-1./height,low/height+1.],[r,g,b],[d,1.-d]))
    }
}

pub(crate) fn read_uc1_fog(dc:&Dc,name:u32)->Result<Option<Uc1Fog>> {
    if read_uc1_lighting(dc,name)?.is_none(){return Ok(None)}
    let at=dc.symbols[&name]+0x150;
    let f=(0..10).map(|i|dc.mem.f32(at+4*i)).collect::<Result<Vec<_>>>()?;
    Ok(f.iter().all(|v|v.is_finite()).then(||Uc1Fog(f.try_into().unwrap())))
}

/// Legacy Sky and SkyFog fields copied by the original regional
/// renderer at 0x16d7e4 / 0x16d85c. The exported menu schema names
/// each relative offset. Rotation and sun direction remain in authored
/// degrees here (not the VP/FP's eventual published coordinate units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Uc1Sky {
    pub intensity:f32,
    pub rotation_degrees:f32,
    pub scale:f32,
    pub height:f32,
    pub reflection_intensity:[f32;4],
    pub sun_longitude_degrees:f32,
    pub sun_altitude_degrees:f32,
    pub sky_fog_color:[f32;3],
}

impl Uc1Sky {
    pub(crate) fn blend(self,other:Self,t:f32)->Self {
        let mix=|a:f32,b:f32|a.mul_add(1.-t,b*t);
        Self{
            intensity:mix(self.intensity,other.intensity),
            rotation_degrees:mix(self.rotation_degrees,other.rotation_degrees),
            scale:mix(self.scale,other.scale),height:mix(self.height,other.height),
            reflection_intensity:std::array::from_fn(|i|mix(self.reflection_intensity[i],other.reflection_intensity[i])),
            sun_longitude_degrees:mix(self.sun_longitude_degrees,other.sun_longitude_degrees),
            sun_altitude_degrees:mix(self.sun_altitude_degrees,other.sun_altitude_degrees),
            sky_fog_color:std::array::from_fn(|i|mix(self.sky_fog_color[i],other.sky_fog_color[i])),
        }
    }
}

pub(crate) fn read_uc1_sky(dc:&Dc,name:u32)->Result<Option<Uc1Sky>> {
    if read_uc1_lighting(dc,name)?.is_none(){return Ok(None);}
    let a=dc.symbols[&name];
    let f=|o|dc.mem.f32(a+o);
    let mut fields=[0.;13];
    for (i,value) in fields.iter_mut().enumerate(){
        *value=f(if i<10{0x1b0+4*i as u32}else{0x1f0+4*(i-10) as u32})?;
    }
    let [intensity,rotation_degrees,scale,height,r,g,b,a,sun_longitude_degrees,sun_altitude_degrees,sr,sg,sb]=fields;
    Ok(fields.iter().all(|x|x.is_finite()).then_some(Uc1Sky{
        intensity,rotation_degrees,scale,height,reflection_intensity:[r,g,b,a],
        sun_longitude_degrees,sun_altitude_degrees,sky_fog_color:[sr,sg,sb],
    }))
}

/// The record named `name` (a `StringId`) of the loaded `render-settings`
/// module.
pub fn read(dc: &Dc, name: u32) -> Result<Option<RenderSettings>> {
    // UC1 serializes the same export TypeId with a different class and
    // a much shorter body. Without the family check these reads can spill
    // into the next export and silently produce unrelated field values.
    if dc.uc1 { return Ok(None); }
    let Some(module) = dc.module(crate::dc::sid("render-settings")) else { return Ok(None) };
    let Some(at) = module.entries.iter().find(|(n, _)| *n == name).map(|(_, a)| *a) else { return Ok(None) };
    let m = &dc.mem;
    if m.type_of(at).ok() != Some(crate::dc::sid("render-settings-2")) {
        return Ok(None);
    }
    let f = |o: u32| m.f32(at + o);
    let rgbi = |o: u32| -> Result<[f32; 3]> {
        let i = f(o + 12)?;
        Ok([f(o)? * i, f(o + 4)? * i, f(o + 8)? * i])
    };
    let t = |o: u32| f(TONEMAP + o);
    // PPU 0x783594: the authored override factor is shared with streak DOF.
    // The radius (+0x5d8) is not read by the retail spatial post job.
    let override_factor = f(0x5a8)?;
    let mix = |a: u32, b: u32| -> Result<f32> { Ok(f(a)?*(1.-override_factor)+f(b)?*override_factor) };
    let dof_strength=f(0x5dc)?;
    let profile = [f(0x5e0)?,f(0x5e4)?,f(0x5e8)?,f(0x5ec)?];
    let g1=[1.,0.96545446,0.86881495,0.72876328,0.56978279,0.41523677,0.28206292,0.17859112,0.10539921];
    let g2=[1.,0.93210244,0.75483954,0.53109598,0.32465246,0.17242162,0.079559513,0.031894792,0.011108996];
    let dof=crysirror_scene::view::DepthOfField{
        distances:[mix(0x600,0x624)?,mix(0x604,0x628)?,mix(0x608,0x62c)?,mix(0x60c,0x630)?],
        strengths:[mix(0x5f0,0x614)?*dof_strength,mix(0x5fc,0x620)?*dof_strength].map(|v|v.max(0.)),
        kernel:std::array::from_fn(|i|(profile[0]*g1[i]+profile[1]*g2[i]+profile[2]*(9-i) as f32/9.+profile[3]).max(0.)),
    };
    Ok(Some(RenderSettings {
        particle_layer_distances:[f(0x49c)?,f(0x4a0)?],
        particle_edge_fixing_amount:f(0x828)?,
        dof,
        sun_direction: [f(0x20)?, f(0x24)?, f(0x28)?],
        sun_colour: [f(0)?, f(4)?, f(8)?],
        sun_intensity: f(0xc)?,
        sun_shadow_distance: f(0xc0)?,
        // PPU 0x7a48a0: boundaries[0] is the near clip; entries 1..=count
        // come from authored distances or from weights normalised to range.
        sun_shadow_end: match (m.u32(at + 0x164)?, m.u32(at + 0x168)?) {
            (n @ 1..=4, 1) => f(0x16c + 4*(n-1))?,
            _ => f(0xc0)?.min(f(0x7e4)?).min(1000.),
        },
        ambient_scale: f(LIGHTING_AMBIENT_SCALE)?,
        baked_vertex_scale: f(0x7e0)?,
        snow_rim_irgb: [f(0x7a8)?,f(0x7ac)?,f(0x7b0)?,f(0x7b4)?],
        snow_scatter_irgb:[f(0x7b8)?,f(0x7bc)?,f(0x7c0)?,f(0x7c4)?],
        snow_angles:[f(0x7c8)?,f(0x7cc)?,f(0x7d0)?,f(0x7d4)?],
        particle_tint: rgbi(PARTICLES)?,
        particle_ambient: rgbi(PARTICLES + 0x20)?,
        particle_light_scale: rgbi(PARTICLES + 0x30)?,
        particle_shadow_colour: rgbi(PARTICLES + 0x40)?,
        floor_density_scale:f(0x218)?,
        sky_fog:[f(0x3d0)?,f(0x3d4)?,f(0x3d8)?,f(0x3dc)?,f(0x3e0)?,f(0x3e4)?,f(0x3e8)?,f(0x3ec)?,f(0x3f0)?],
        fog: Fog {
            colour: [f(FOG)?, f(FOG + 4)?, f(FOG + 8)?],
            multiplier: f(FOG + 0xc)?,
            distance_start: f(FOG + 0x10)?,
            distance_range: f(FOG + 0x14)?,
            height_start: f(FOG + 0x18)?,
            height_range: f(FOG + 0x1c)?,
            density: f(FOG + 0x20)?,
            noise_strength: f(0x1d8)?,
            noise_far_range: [f(0x1dc)?,f(0x1e0)?,f(0x1e4)?],
            noise_far_speed: [f(0x1e8)?,f(0x1ec)?,f(0x1f0)?],
            noise_near_fade:f(0x1fc)?,
            noise_floor_start:f(0x1f4)?,
            noise_floor_range:f(0x1f8)?,
            noise_near_range: [f(0x200)?,f(0x204)?,f(0x208)?],
            noise_near_speed: [f(0x20c)?,f(0x210)?,f(0x214)?],
        },
        title_glow: crate::title_glow::read_record(m, at, name)?,
        post_desaturation: f(0x598)?,
        post_tint: {
            let rgb = |o| -> Result<[f32;3]> { Ok([f(o)?, f(o+4)?, f(o+8)?]) };
            PostTint { fields: [rgb(0x520)?, rgb(0x530)?, rgb(0x540)?, rgb(0x550)?,
                                rgb(0x560)?, rgb(0x580)?, rgb(0x58c)?] }
        },
        tonemap: Tonemap {
            exposure_method: Some(m.u32(at + TONEMAP)?),
            light_range: [t(4)?, t(8)?],
            manual_exposure: t(0xc)?,
            adaption_time: t(0x14)?,
            set_point: t(0x18)?,
            white: t(0x20)?,
            shoulder: t(0x24)?,
            linear: t(0x28)?,
            angle: t(0x2c)?,
            toe: t(0x30)?,
            toe_numerator: t(0x34)?,
            toe_denominator: t(0x38)?,
            exposure_bias: t(0x3c)?,
        },
    }))
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

impl RenderSettings {
    /// Group-2 forward shader bank, PPU 7588d0..758980, plus independent
    /// particle tint and ambient. FP73 reads only floor.zw, density.xy and
    /// fog.rgb. Do not substitute generic Gaussian/post fog or clamp a
    /// negative start distance. Degenerate ranges remain unclassified.
    pub fn particle_field_lighting(&self)->Option<crysirror_scene::view::ParticleFieldLighting>{
        let f=self.fog;
        if [f.distance_range,f.height_range,f.noise_floor_range].iter().any(|v|!v.is_finite() || *v==0.){return None}
        let a=f32::from_bits(0x3f99be61)/f.distance_range;
        let density=if f.multiplier<1.{0.}else{f.density};
        let v=crysirror_scene::view::ParticleFieldLighting{tint:self.particle_tint,ambient:self.particle_ambient,fog_scatter_add:f.noise_strength*0.5,
            range:[a,-f.distance_start*a,-1./f.height_range,f.height_start/f.height_range+1.],
            floor_height:[-1./f.noise_floor_range,f.noise_floor_start/f.noise_floor_range+1.],
            density:[density,1.-density],fog_color:f.colour};
        v.finite().then_some(v)
    }

    /// Separate group-6 post bank (77C374), not the group-2 forward/particle
    /// bank. The normal preset gates regular density on *exactly* one at
    /// +0x1bc; remote density uses >=1 at +0x3dc and its own debug veto.
    pub fn post_fog(&self)->Option<crysirror_scene::view::PostFogLayers>{
        let f = self.fog;
        post_fog_layers(
            [f.colour[0], f.colour[1], f.colour[2], f.multiplier, f.distance_start,
             f.distance_range, f.height_start, f.height_range, f.density],
            [f.noise_floor_start, f.noise_floor_range, self.floor_density_scale],
            self.sky_fog,
        )
    }

    /// Field-wise blend toward `other` (`set-render-settings a b t`,
    /// `sub_127BA4`).
    pub fn blend(&self, other: &Self, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        let (a, b) = (&self.tonemap, &other.tonemap);
        let (fa, fb) = (&self.fog, &other.fog);
        Self {
            sun_direction: mix3(self.sun_direction, other.sun_direction, t),
            sun_colour: mix3(self.sun_colour, other.sun_colour, t),
            sun_intensity: m(self.sun_intensity, other.sun_intensity),
            sun_shadow_distance: m(self.sun_shadow_distance, other.sun_shadow_distance),
            sun_shadow_end: m(self.sun_shadow_end, other.sun_shadow_end),
            ambient_scale: m(self.ambient_scale, other.ambient_scale),
            baked_vertex_scale: m(self.baked_vertex_scale, other.baked_vertex_scale),
            snow_rim_irgb: std::array::from_fn(|i|m(self.snow_rim_irgb[i],other.snow_rim_irgb[i])),
            snow_scatter_irgb: std::array::from_fn(|i|m(self.snow_scatter_irgb[i],other.snow_scatter_irgb[i])),
            snow_angles: std::array::from_fn(|i|m(self.snow_angles[i],other.snow_angles[i])),
            // We know the ordinary fixed title owner; do not imply coverage
            // of arbitrary scripted interpolation of the nine parameters.
            title_glow: if t <= 0. { self.title_glow } else if t >= 1. { other.title_glow } else { None },
            post_desaturation: self.post_desaturation+(other.post_desaturation-self.post_desaturation)*t,
            post_tint: PostTint { fields: std::array::from_fn(|i|
                mix3(self.post_tint.fields[i],other.post_tint.fields[i],t)) },
            particle_tint: mix3(self.particle_tint, other.particle_tint, t),
            particle_layer_distances:std::array::from_fn(|i|m(self.particle_layer_distances[i],other.particle_layer_distances[i])),
            particle_edge_fixing_amount:m(self.particle_edge_fixing_amount,other.particle_edge_fixing_amount),
            particle_ambient: mix3(self.particle_ambient, other.particle_ambient, t),
            particle_light_scale: mix3(self.particle_light_scale, other.particle_light_scale, t),
            particle_shadow_colour: mix3(self.particle_shadow_colour, other.particle_shadow_colour, t),
            floor_density_scale:m(self.floor_density_scale,other.floor_density_scale),
            sky_fog:std::array::from_fn(|i|m(self.sky_fog[i],other.sky_fog[i])),
            fog: Fog {
                colour: mix3(fa.colour, fb.colour, t),
                multiplier: m(fa.multiplier, fb.multiplier),
                distance_start: m(fa.distance_start, fb.distance_start),
                distance_range: m(fa.distance_range, fb.distance_range),
                height_start: m(fa.height_start, fb.height_start),
                height_range: m(fa.height_range, fb.height_range),
                density: m(fa.density, fb.density),
                noise_strength:m(fa.noise_strength,fb.noise_strength),
                noise_near_fade:m(fa.noise_near_fade,fb.noise_near_fade),
                noise_floor_start:m(fa.noise_floor_start,fb.noise_floor_start),
                noise_floor_range:m(fa.noise_floor_range,fb.noise_floor_range),
                noise_far_range:mix3(fa.noise_far_range,fb.noise_far_range,t),
                noise_near_range:mix3(fa.noise_near_range,fb.noise_near_range,t),
                noise_far_speed:mix3(fa.noise_far_speed,fb.noise_far_speed,t),
                noise_near_speed:mix3(fa.noise_near_speed,fb.noise_near_speed,t),
            },
            dof: crysirror_scene::view::DepthOfField{
                distances:std::array::from_fn(|i|m(self.dof.distances[i],other.dof.distances[i])),
                strengths:std::array::from_fn(|i|m(self.dof.strengths[i],other.dof.strengths[i])),
                kernel:std::array::from_fn(|i|m(self.dof.kernel[i],other.dof.kernel[i])),
            },
            tonemap: Tonemap {
                // Do not assume which disparate method the original chooses
                // partway through a scripted transition.
                exposure_method: if a.exposure_method == b.exposure_method || t <= 0. { a.exposure_method }
                    else if t >= 1. { b.exposure_method } else { None },
                light_range: [m(a.light_range[0], b.light_range[0]), m(a.light_range[1], b.light_range[1])],
                manual_exposure: m(a.manual_exposure, b.manual_exposure),
                adaption_time: m(a.adaption_time, b.adaption_time),
                set_point: m(a.set_point, b.set_point),
                white: m(a.white, b.white),
                shoulder: m(a.shoulder, b.shoulder),
                linear: m(a.linear, b.linear),
                angle: m(a.angle, b.angle),
                toe: m(a.toe, b.toe),
                toe_numerator: m(a.toe_numerator, b.toe_numerator),
                toe_denominator: m(a.toe_denominator, b.toe_denominator),
                exposure_bias: m(a.exposure_bias, b.exposure_bias),
            },
        }
    }
}


// UC2 0x77c374 and UC3 0x730500..0x730958 pack the same resolve bank.
// The remote distance start is signed. Its density is a shader coefficient
// (it can exceed 1), not the final opacity.
fn post_fog_layers(
    near: [f32; 9], floor: [f32; 3], remote: [f32; 9],
) -> Option<crysirror_scene::view::PostFogLayers> {
    let [r, g, b, multiplier, start, range, height, height_range, density] = near;
    let [floor_start, floor_range, floor_scale] = floor;
    let [sr, sg, sb, enabled, ss, sd, sh, shr, sky_density] = remote;
    if [range, height_range, floor_range, sd, shr].iter().any(|x| !x.is_finite() || *x == 0.) {
        return None;
    }
    let scale = f32::from_bits(0x3f99be61);
    let a = scale / range;
    let s = scale / sd;
    let d = if multiplier == 1. { density } else { 0. };
    let floor = (d * floor_scale).min(1.);
    let data = crysirror_scene::view::PostFogLayers {
        range: [a, -start * a, -1. / height_range, 1. + height / height_range],
        floor_height: [-1. / floor_range, 1. + floor_start / floor_range],
        density: [d, 1. - d, floor, 1. - floor],
        color: [r, g, b],
        remote_range: [s, -ss * s, -1. / shr, 1. + sh / shr],
        remote_density: if enabled >= 1. { sky_density } else { 0. },
        remote_color: [sr, sg, sb],
    };
    data.finite().then_some(data)
}

/// UC3's per-level `render-settings` uses a different layout from
/// `render-settings-2`. The installed render-settings menu describes
/// lighting at +0, sky at +0x2e0 and tone mapping at +0x6f0.
#[derive(Clone, Copy)]
pub(crate) struct LevelLighting {
    metering: Option<[f32; 4]>,
    pub baked_vertex_scale: f32,
    pub fog_resolve: Option<(crysirror_scene::view::PostFogLayers, f32)>,
    pub filmic: Option<crysirror_scene::view::FilmicCurve>,
    pub sky_radiance: [f32; 3],
    pub sky_rotation_degrees: f32,
    pub direction: [f32; 3],
    pub colour: [f32; 3],
    pub intensity: f32,
    pub ambient: f32,
    character_directionality: f32,
    character_scale: f32,
    pub shadow_distance: f32,
}

// The adaptation pass recovers six stops from the scene buffer.
pub(crate) const METER_OFFSET_EV: f32 = 6.;

impl LevelLighting {
    /// Lighting group +cc/+d0/+d4: ambient-scale, ambient-character-directionality,
    /// ambient-character-scale. Approximate directionality by interpolating the
    /// convolved field toward its spherical mean, preserving total diffuse energy.
    pub(crate) fn character_probe(self, mut sh: [[f32; 3]; 9]) -> [[f32; 3]; 9] {
        let gain = self.ambient * self.character_scale;
        for (band, rgb) in sh.iter_mut().enumerate() {
            let weight = if band == 0 { gain } else { gain * self.character_directionality };
            *rgb = rgb.map(|v| v * weight);
        }
        sh
    }

    /// PPU 0x77af1c measures log2(luminance) + 6. Mode 1 (0x77aff8)
    /// approaches set_point minus that value, clamps in EV and takes
    /// 2^EV (0x77b0c0). The host clamps the meter instead of the gain
    /// and includes 0.18 in its multiplier. Invert both conventions.
    /// Shared adaptation uses an exponential step, not the PPU Euler step.
    pub(crate) fn auto_exposure(self) -> Option<crysirror_scene::view::AutoExposure> {
        let [low, high, seconds, set_point] = self.metering?;
        let target = set_point - METER_OFFSET_EV;
        let speed = 1. / seconds.max(0.0001);
        let meter = crysirror_scene::view::AutoExposure {
            min_log2: target - high, max_log2: target - low,
            compensation: target - 0.18_f32.log2(),
            speed_up: speed, speed_down: speed,
        };
        meter.validate().ok().map(|_| meter)
    }
}

pub(crate) fn level_lighting(dc: &Dc, level: &str, symbols: &[String]) -> Option<LevelLighting> {
    use crate::dc::sid;
    if !dc.uc3 { return None; }
    let module = dc.module(sid(level))?;
    let (_, at) = module.entries.iter().find(|(name, at)| {
        dc.mem.type_of(*at).ok() == Some(sid("render-settings"))
            && symbols.iter().any(|s| sid(s) == *name)
    })?;
    read_lighting(dc, *at)
}

pub(crate) fn region_lighting(dc: &Dc, symbol: u32) -> Option<LevelLighting> {
    if !dc.uc3 { return None; }
    let at = *dc.symbols.get(&symbol)?;
    if dc.mem.type_of(at).ok()? != crate::dc::sid("render-settings") { return None; }
    read_lighting(dc, at)
}

fn read_lighting(dc: &Dc, at: u32) -> Option<LevelLighting> {
    let f = |offset: u32| dc.mem.f32(at.checked_add(offset)?).ok().filter(|x| x.is_finite());
    // Curve type 1, standard rational curve. The improved variant has
    // separate black/white points and cannot use these coefficients.
    let filmic = if dc.mem.u32(at.checked_add(0x70c)?).ok()? == 1
        && dc.mem.u32(at.checked_add(0x730)?).ok()? == 0 {
        Some(crysirror_scene::view::FilmicCurve {
            white: f(0x710)?, shoulder: f(0x714)?, linear: f(0x718)?, angle: f(0x71c)?,
            toe: f(0x720)?, toe_numerator: f(0x724)?, toe_denominator: f(0x728)?,
            exposure_bias: f(0x72c)?,
        })
    } else { None };
    let intensity = f(0x2ec)?;
    // UC3 0x73049c aliases the same settings record for both groups.
    // 0x730788 selects +0x4a0, 0x7307e0 reads the particle edge scalar.
    let bank = |i| Some([f(i)?, f(i+4)?, f(i+8)?, f(i+12)?, f(i+16)?,
                         f(i+20)?, f(i+24)?, f(i+28)?, f(i+32)?]);
    let surface_fog = bank(0x230)?;
    let fog_resolve = (|| {
        let fog = post_fog_layers(surface_fog, [f(0x274)?, f(0x278)?, f(0x298)?], bank(0x4a0)?)?;
        let edge = f(0xbd8)?;
        (edge >= 0.).then_some((fog, edge))
    })();
    Some(LevelLighting {
        // Misc +4, published alongside the three light intensities and
        // ambient scale by 0x26c2f0..0x26c30c (g_basis3InGameScalar).
        baked_vertex_scale: f(0xb64)?,
        fog_resolve,
        metering: if dc.mem.u32(at.checked_add(0x6f0)?).ok()? == 1 {
            Some([f(0x6f4)?, f(0x6f8)?, f(0x704)?, f(0x708)?])
        } else { None },
        filmic,
        sky_radiance: [f(0x2e0)?, f(0x2e4)?, f(0x2e8)?].map(|x| x * intensity),
        sky_rotation_degrees: f(0x2f0)?,
        direction: [f(0x20)?, f(0x24)?, f(0x28)?],
        colour: [f(0)?, f(4)?, f(8)?],
        intensity: f(0xc)?,
        ambient: f(0xcc)?,
        character_directionality: f(0xd0)?,
        character_scale: f(0xd4)?,
        shadow_distance: f(0xc0)?,
    })
}

/// Retail particle controls copied by 0x16d8c4 and scaled per RGBI
/// vector into shader globals by 0x48b630..0x48b76c.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct Uc1MistRegisters {
    pub(crate) tint:[f32;4],
    pub(crate) ambient:[f32;4],
    pub(crate) light_scale:[f32;4],
    pub(crate) fog_range:[f32;4],
    pub(crate) fog_color:[f32;4],
    pub(crate) fog_density:[f32;4],
    pub(crate) direction:[f32;4],
}
impl Uc1MistRegisters {
    pub(crate) fn blend(self,next:Self,t:f32)->Option<Self>{
        if !(0. ..=1.).contains(&t){return None;}
        let mix=|a:[f32;4],b:[f32;4]|std::array::from_fn(|i|a[i].mul_add(1.-t,b[i]*t));
        Some(Self{
            tint:mix(self.tint,next.tint),ambient:mix(self.ambient,next.ambient),
            light_scale:mix(self.light_scale,next.light_scale),fog_range:mix(self.fog_range,next.fog_range),
            fog_color:mix(self.fog_color,next.fog_color),fog_density:mix(self.fog_density,next.fog_density),
            direction:mix(self.direction,next.direction),
        })
    }
}

pub(crate) fn read_uc1_mist(dc:&Dc,name:u32)->Result<Option<Uc1MistRegisters>>{
    let Some(fog)=read_uc1_fog(dc,name)? else {return Ok(None);};
    let Some((range,[density,retained]))=fog.sky_material_uniforms() else{return Ok(None);};
    let m=&dc.mem;
    let a=dc.symbols[&name];
    let color=|p|->Result<[f32;4]>{
        let i=m.f32(a+p+12)?;
        Ok([m.f32(a+p)?*i,m.f32(a+p+4)?*i,m.f32(a+p+8)?*i,0.])
    };
    let reg=Uc1MistRegisters{
        tint:color(0x220)?,ambient:color(0x230)?,light_scale:color(0x240)?,
        fog_range:range,fog_color:[fog.0[0],fog.0[1],fog.0[2],0.],fog_density:[density,retained,0.,0.],
        direction:[m.f32(a+0x20)?,m.f32(a+0x24)?,m.f32(a+0x28)?,0.],
    };
    Ok([reg.tint,reg.ambient,reg.light_scale,reg.fog_range,reg.fog_color,reg.fog_density,reg.direction]
        .into_iter().flatten().all(f32::is_finite).then_some(reg))
}
