// SPDX-License-Identifier: MPL-2.0
//! The original WaterDisp spectrum-grid consumer. This does not invent a
//! spectrum: samples must come from the 0x3912c4 source and its transform job.
use anyhow::{Result, ensure};
use glam::Vec3;

const EDGE: usize = 64;
const SAMPLE_BYTES: usize = 12;

pub(super) struct Grid<'a>(&'a [u8]);

impl<'a> Grid<'a> {
    /// WaterDisp 0x1e20's handoff at local-store 0x2a40 points to the
    /// storage described at PPU 0x398a78..0x398aa8: 12 bytes per entry.
    pub(super) fn read(bytes: &'a [u8]) -> Result<Self> {
        ensure!(bytes.len() == EDGE * EDGE * SAMPLE_BYTES, "UC1 spectrum grid extent");
        Ok(Self(bytes))
    }

    fn cell(&self, x: usize, z: usize) -> Vec3 {
        let at = (x * EDGE + z) * SAMPLE_BYTES;
        Vec3::from_array(std::array::from_fn(|i| {
            f32::from_be_bytes(self.0[at + i*4..at + i*4 + 4].try_into().unwrap())
        }))
    }

    /// Inputs are already divided by the two original spectrum period
    /// parameters. Wrap before scaling, retaining the correct interval for
    /// negative positions (CFLTS truncates; original backs up if needed).
    /// 0x2140..0x227c puts U on the outer dimension, V on the inner one;
    /// interpolation invokes 0x12d8, including its two tangent differences.
    pub(super) fn sample(&self, phase: [f32; 2]) -> Option<Sample> {
        self.sample_with_weights(phase, phase.map(unit_phase))
    }

    fn sample_with_weights(&self, phase: [f32;2], weight: [f32;2]) -> Option<Sample> {
        if !phase.into_iter().chain(weight).all(f32::is_finite) { return None; }
        let locate = |v: f32| {
            let i = (unit_phase(v) * EDGE as f32) as usize & (EDGE-1);
            (i, (i+1) & (EDGE-1))
        };
        let (x0,x1) = locate(phase[0]);
        let (z0,z1) = locate(phase[1]);
        let (a,b,c,d) = (self.cell(x0,z0), self.cell(x0,z1),
            self.cell(x1,z0), self.cell(x1,z1));
        if ![a,b,c,d].into_iter().all(Vec3::is_finite) { return None; }
        Some(interpolate(weight[0],weight[1],a,b,c,d))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sample {
    pub value: Vec3,
    /// Differences from lower to upper sample, not world-space derivatives
    /// normalized by the cell width.
    pub u_difference: Vec3,
    pub v_difference: Vec3,
}

fn interpolate(u:f32,v:f32,a:Vec3,b:Vec3,c:Vec3,d:Vec3) -> Sample {
    let mul_add = |x: f32, a: Vec3, b: Vec3| Vec3::new(
        x.mul_add(a.x,b.x), x.mul_add(a.y,b.y), x.mul_add(a.z,b.z));
    // The caller passes wrapped global phase to 0x12d8 (r80/r82 at
    // 0x2134/0x213c), not the fractional part of the sample index.
    let v0 = mul_add(1.-u,a,u*c);
    let v1 = mul_add(1.-u,b,u*d);
    let u0 = mul_add(1.-v,a,v*b);
    let u1 = mul_add(1.-v,c,v*d);
    Sample { value: mul_add(1.-v,v0,v*v1),
        u_difference: u1-u0, v_difference: v1-v0 }
}

fn unit_phase(v:f32) -> f32 { v - v.floor() }

/// WaterDisp kind 4, job flag 4, from 0x0ce8 to 0x10a8.
/// All 68 bytes of non-position render attributes come from the
/// 0x1e20 basis/flow packet and the 0x1b50 interleave, not the far decoder.
/// The second grid lookup switches axes but deliberately inherits the
/// first lookup's interpolation weights (0x2290..0x248c).
pub(super) fn near_vertex(bytes:&[u8;40], origin:Vec3, uv:f32, grid:&Grid<'_>,
    [mix, short_period, short_amplitude, long_z, long_x]:[f32;5]) -> Option<super::SurfaceVertex>
{
    if ![uv,mix,short_period,short_amplitude,long_z,long_x].into_iter().all(f32::is_finite)
        || short_period <= 0. || long_z <= 0. || long_x <= 0. { return None; }
    let src = super::SurfaceVertex::unpack(bytes,origin.to_array(),uv);
    let s = |at| i16::from_be_bytes([bytes[at],bytes[at+1]]) as f32;
    let displacement = u16::from_be_bytes([bytes[18],bytes[19]]) as f32 / 16384.;
    let [x, y, z] = src.position;
    let first = [x * (1./long_x), z * (1./long_z)];
    let second = [z * (1./short_period), -x * (1./short_period)];
    let weights = first.map(unit_phase);
    let a = grid.sample_with_weights(first,weights)?.value;
    let b = grid.sample_with_weights(second,weights)?.value;
    let m1 = displacement*mix;
    let m2 = displacement*(1.-mix);
    let b = (b*short_amplitude)*m2;
    let dx = m1.mul_add(a.x,b.x);
    let dy = m1.mul_add(a.y,b.y);
    let dz = m1.mul_add(a.z,b.z);
    let basis = m2.mul_add(1.,m1.mul_add(1.,1.-displacement));
    let magnitude = u16::from_be_bytes([bytes[16],bytes[17]]) as f32 / 4096.;
    Some(super::SurfaceVertex {
        position:[x+dx,y+dy,z+dz],
        normal:[0.,basis,0.],
        tangent:[basis,0.,0.],
        bitangent:[0.,0.,basis],
        flow_mask:[s(12)/16384.*magnitude,s(14)/16384.*magnitude,0.,bytes[28] as f32/128.],
        primary_uv:src.primary_uv,
        detail_uv:src.detail_uv,
    })
}

#[test]
fn uc1_spectrum_near_vertices_match_original_kind4_flag4() -> Result<()> {
    let mut bytes = Vec::new();
    for x in 0..EDGE { for z in 0..EDGE {
        for v in [x as f32/64.,z as f32/32.,(x+3*z) as f32/256.] {
            bytes.extend(v.to_be_bytes());
        }
    }}
    let grid=Grid::read(&bytes)?;
    // Retail dive-ocean packed inputs are paired with outputs independently
    // interpreted from the original 0xc40 entry, with this external grid.
    for (source,xyz,detail) in [
        ("c09f7236ad98ed304193a9af0000c000100040003ad03ad03a8c008080cc000062aa000040000000",
            [-4.413567,1.096301,19.011248],[0.,6.166504]),
        ("c19ef0ab39d61a75422a7f580000c0001000400034713471342e008080cc1000700000043fff0004",
            [-19.355062,1.37542,43.2681],[1.,7.]),
        ("3ef69fb8b8f4b07ac199fc030000c0001000400041ac41ce4187008080cc10004000000040000000",
            [0.85758334,1.8375806,-18.464943],[1.,4.]),
        ("bf18e191bac6cf5e425029970000c0001000400031f631f631b2008080cc10008000ffe43fff0000",
            [-0.35977876,0.95454687,52.458492],[1.,-8.]),
    ] {
        let raw = std::array::from_fn(|i| u8::from_str_radix(&source[i*2..i*2+2],16).unwrap());
        let got = near_vertex(&raw,Vec3::ZERO,0.05,&grid,[0.5,3.,1.3,75.37,75.37]).unwrap();
        assert!(Vec3::from(got.position).abs_diff_eq(Vec3::from(xyz),8e-6), "{got:?} vs {xyz:?}");
        assert_eq!([got.normal,got.tangent,got.bitangent],[[0.,1.,0.],[1.,0.,0.],[0.,0.,1.]]);
        assert_eq!(got.flow_mask,[0.,-1.,0.,1.]);
        assert!(glam::Vec2::from(got.detail_uv).abs_diff_eq(glam::Vec2::from(detail),1e-6));
    }
    Ok(())
}

#[test]
fn uc1_spectrum_grid_wrap_and_native_weights() {
    let mut bytes=vec![0; EDGE*EDGE*SAMPLE_BYTES];
    for x in 0..EDGE {
        for z in 0..EDGE {
            let at=(x*EDGE+z)*SAMPLE_BYTES;
            let cell=[x as f32, z as f32, (x+2*z) as f32];
            for (i,lane) in cell.into_iter().enumerate() { bytes[at+i*4..at+i*4+4].copy_from_slice(&lane.to_be_bytes()); }
        }
    }
    let grid=Grid::read(&bytes).unwrap();
    assert!(Grid::read(&bytes[..bytes.len()-1]).is_err());
    let x = 2.25/64.;
    let z = 9.5/64.;
    let got = grid.sample([x,z]).unwrap();
    assert!(got.value.abs_diff_eq(Vec3::new(2.+x,9.+z,20.+x+2.*z), 1e-6));
    assert_eq!((got.u_difference,got.v_difference),(Vec3::new(1.,0.,1.),Vec3::new(0.,1.,2.)));
    assert_eq!(grid.sample([-1.+x,1.+z]).unwrap(), got);
    let seam=grid.sample([-0.5/64.,0.]).unwrap();
    assert_eq!(seam.value,Vec3::new(63./128.,0.,63./128.));
    assert!(grid.sample([f32::NAN,0.]).is_none());
}

/// CPU translation of the original fftdisp SPU 0x0214..0x0530.
/// The three inverse-FFT source banks have 64 rows of 64 complex pairs;
/// the output has 63 filled rows/columns and the first row/column copied
/// into the far edges. Do not use the original bank's last row/column:
/// the native job deliberately replaces those samples to close the seam.
pub(super) fn pack_fft_displacements(
    height: &[[f32; 2]], horizontal_x: &[[f32; 2]], horizontal_z: &[[f32; 2]],
    choppiness: f32, elevation: f32,
) -> Result<Vec<u8>> {
    ensure!([height.len(),horizontal_x.len(),horizontal_z.len()]
        .into_iter().all(|n| n == EDGE * EDGE), "UC1 inverse FFT plane extent");
    ensure!(choppiness.is_finite() && elevation.is_finite(), "UC1 fftdisp controls");
    let mut bytes = Vec::with_capacity(EDGE * EDGE * SAMPLE_BYTES);
    for u in 0..EDGE {
        let x = if u == EDGE-1 { 0 } else { u };
        for v in 0..EDGE {
            let z = if v == EDGE-1 { 0 } else { v };
            let index = x * EDGE + z;
            let sign = if (x+z)&1 == 0 { 1. } else { -1. };
            let s = sign*choppiness;
            let [dx,dy,dz] = [horizontal_x[index][1]*s, height[index][0]*(sign*elevation),
                horizontal_z[index][1]*s];
            ensure!([dx,dy,dz].into_iter().all(f32::is_finite), "UC1 fftdisp nonfinite sample");
            for lane in [dx,dy,dz] { bytes.extend(lane.to_be_bytes()); }
        }
    }
    Ok(bytes)
}

#[test]
fn uc1_spectrum_fft_package_matches_independent_spu_execution() -> Result<()> {
    let banks = [1,2,3].map(|n| (0..EDGE).flat_map(|x| (0..EDGE).map(move |z| {
        let v=(10000*n + 100*x + z) as f32;
        [v,-v]
    })).collect::<Vec<_>>());
    let bytes = pack_fft_displacements(&banks[0], &banks[1], &banks[2], 2., 3.)?;
    let grid = Grid::read(&bytes)?;
    // Literal outputs from interpreting the mounted fftdisp SPU instruction
    // range with all three input banks independently labelled.
    for (x,z,expected) in [
        (0,0,[-40000.,30000.,-60000.]), (0,1,[40002.,-30003.,60002.]),
        (1,0,[40200.,-30300.,60200.]), (1,1,[-40202.,30303.,-60202.]),
        (62,62,[-52524.,48786.,-72524.]), (0,63,[-40000.,30000.,-60000.]),
        (1,63,[40200.,-30300.,60200.]), (62,63,[-52400.,48600.,-72400.]),
        (63,0,[-40000.,30000.,-60000.]), (63,1,[40002.,-30003.,60002.]),
        (63,62,[-40124.,30186.,-60124.]), (63,63,[-40000.,30000.,-60000.]),
    ] { assert_eq!(grid.cell(x,z).to_array(),expected, "fftdisp ({x},{z})"); }
    Ok(())
}

/// RNG state entering the native spectrum initialization. PS3 shares this
/// state with other consumers; the default seed is a reset entry, not a
/// statement that every scene starts with those words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NativeRandom {
    high: u32,
    low: u32,
    mixer: u64,
}
impl NativeRandom {
    pub(super) const RESET: Self = Self { high: 0x159a55e5, low: 0x1f123bb5, mixer: 1 };
    fn step(&mut self) -> u32 {
        self.high = (self.high & 0xffff)*36969 + (self.high >> 16);
        self.low = (self.low & 0xffff)*18000 + (self.low >> 16);
        let w = (self.high << 16) | (self.low & 0xffff);
        self.mixer = self.mixer.wrapping_add(u64::from(w)).wrapping_mul(0x2e91_daf6_598a_c4a5) % 0xffff_ffff_ffff_fc01;
        self.mixer as u32
    }

    fn signed(&mut self) -> f32 {
        (self.step() as f32).mul_add(f32::from_bits(0x3000_0000),-1.)
    }

    /// Unbiased unit stream at original 0x6adca0, with the same native
    /// recurrence as the signed spectrum draw but a different scale.
    pub(super) fn unit(&mut self) -> f32 {
        (self.step() as f32)*f32::from_bits(0x2f80_0000)
    }

    /// 0x6ae1e8: polar Gaussian pair; failed pairs consume both words.
    fn gaussian(&mut self) -> [f32;2] {
        loop {
            let a = self.signed();
            let b = self.signed();
            let radius = a.mul_add(a,b*b);
            if radius < 1. && radius > 0. {
                let s = ((-2. * radius.ln()) / radius).sqrt();
                return [a*s,b*s];
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct FrequencyCell {
    k: [f32; 2],
    length_squared: f32,
    h0: [f32; 2],
}

/// The initial 64x64 frequency inputs generated by WaterOceanSimulation
/// 0x390890 from its current stock profile (native offsets +4 amplitude,
//  +20..+28 wind and +32 gravity, relative to the option at +724).
fn seeded_frequencies(amplitude: f32, wind: Vec3, gravity: f32,
    random: &mut NativeRandom) -> Result<Vec<FrequencyCell>> {
    ensure!(amplitude.is_finite() && amplitude >= 0. && wind.is_finite()
        && gravity.is_finite() && gravity > 0., "UC1 spectrum initialization controls");
    let wind_squared = wind.z.mul_add(wind.z, wind.x.mul_add(wind.x,wind.y*wind.y));
    let l = wind_squared / gravity;
    let l_squared = l*l;
    let tau = f32::from_bits(0x40c9_0fdb);
    let step = tau/EDGE as f32;
    let rsqrt2 = f32::from_bits(0x3f35_04f3);
    Ok((0..EDGE*EDGE).map(|i| {
        // Inner loop iterates X, outer iterates Z. The FFT source layout is
        // transposed relative to the caller's sampled world coordinates.
        let kx = (i%EDGE) as f32 - 32.;
        let kz = (i/EDGE) as f32 - 32.;
        let (x,z) = (step*kx,step*kz);
        let k2 = x.mul_add(x,z*z);
        let mut h0 = [0.;2];
        if k2 != 0. {
            let amp = (f64::from(amplitude) * (-1. / f64::from(l_squared*k2)).exp()
                / f64::from(k2*k2) * f64::from((-k2.sqrt()).exp())).sqrt() as f32;
            h0 = random.gaussian().map(|v| v*rsqrt2*amp);
        }
        FrequencyCell { k:[x,z], length_squared:k2, h0 }
    }).collect())
}

#[test]
fn uc1_spectrum_seed_steps_and_center() -> Result<()> {
    let mut rng = NativeRandom::RESET;
    let a = rng.gaussian();
    assert_eq!((rng.high,rng.low,rng.mixer), (0x1259_77d3,0x1320_1f06,0x58a6_1aef_446f_4289));
    assert!((a[0]-0.91133744).abs() < 1e-6 && (a[1]+0.8845415).abs() < 1e-6);
    let mut rng = NativeRandom::RESET;
    let cells = seeded_frequencies(1., Vec3::new(4.,0.,2.), 9.8, &mut rng)?;
    assert_eq!(cells.len(),4096);
    let center = cells[32*64+32];
    assert_eq!((center.k,center.length_squared,center.h0),([0.;2],0.,[0.;2]));
    assert_eq!(cells[32*64+33].k, [f32::from_bits(0x40c9_0fdb)/64.,0.]);
    assert_eq!(cells[33*64+32].k, [0.,f32::from_bits(0x40c9_0fdb)/64.]);
    assert!(cells.iter().any(|c| c.h0[0].abs() > 0.));
    Ok(())
}

fn phase_pair(angle: f32) -> [f32;2] {
    // Original PPU sin/cos reduction (0x391488..0x391528).
    let f = f32::from_bits;
    let scaled = angle * f(0x3f22_f983);
    let quadrant = (scaled + 0.5f32.copysign(scaled)) as i32;
    let n = quadrant as f32;
    let t = (-n).mul_add(f(0x33a2_2169),(-n).mul_add(f(0x3fc9_0fda),angle));
    let t2 = t*t;
    let c = t2.mul_add(f(0xbab2_4993),f(0x3d2a_a036))
        .mul_add(t2,f(0xbeff_ffdf)).mul_add(t2,1.);
    let s = t2.mul_add(f(0xb94c_8c6e),f(0x3c08_8342))
        .mul_add(t2,f(0xbe2a_aaa1)).mul_add(t2*t,t);
    let (c,s) = if quadrant&1 == 0 { (c,s) } else { (s,c) };
    [if quadrant.wrapping_add(1)&2 != 0 { -c } else { c },
     if quadrant&2 != 0 { -s } else { s }]
}

/// Three complex source planes, before the jobs at 0x391674..0x39169c.
/// The stock loop pairs rows with 63-z (not standard modular -z),
/// keeps the same column, and explicitly clears the final duplicate row.
fn frequency_banks(cells: &[FrequencyCell], elapsed:f32, gravity:f32,
    speed:f32, direction_gain:f32) -> Result<[Vec<[f32;2]>;3]> {
    ensure!(cells.len()==EDGE*EDGE && [elapsed,gravity,speed,direction_gain].into_iter().all(f32::is_finite)
        && gravity>0., "UC1 timed spectrum controls");
    let mut out = [0;3].map(|_| vec![[0.;2];EDGE*EDGE]);
    let t = elapsed*speed;
    for row in 0..=(EDGE/2) {
        let duplicate = if row == EDGE/2 { 0. } else { 1. };
        for col in 0..EDGE {
            let i = row*EDGE+col;
            let j = (EDGE-1-row)*EDGE+col;
            let a = cells[i];
            let b = cells[j];
            let [cos,sin] = phase_pair(t*(a.length_squared.sqrt()*gravity).sqrt());
            let re = cos.mul_add(a.h0[0],sin*a.h0[1]) + cos.mul_add(b.h0[0],sin*b.h0[1]);
            let im = cos.mul_add(a.h0[1],sin*a.h0[0]) + cos.mul_add(b.h0[1],sin*b.h0[0]);
            let norm = if a.length_squared == 0. { 0. } else { direction_gain / a.length_squared.sqrt() };
            let [gx,gz] = a.k.map(|k| -k*norm);
            out[0][i] = [re,im];
            out[1][i] = [0.,gx*im];
            out[2][i] = [0.,gz*im];
            let duplicate_im = duplicate*im;
            out[0][j] = [duplicate*re,duplicate_im];
            out[1][j] = [0.,gx*duplicate_im];
            out[2][j] = [0.,gz*duplicate_im];
        }
    }
    Ok(out)
}

#[test]
fn uc1_spectrum_phase_and_three_input_banks() -> Result<()> {
    for angle in [-26.,-std::f32::consts::FRAC_PI_2,-0.3,0.,0.9,14.6] {
        let [c,s]=phase_pair(angle);
        assert!((angle.cos()-c).abs()<4e-6 && (angle.sin()-s).abs()<4e-6);
    }
    let mut rng=NativeRandom::RESET;
    let seed=seeded_frequencies(1.,Vec3::new(4.,0.,2.),9.8,&mut rng)?;
    let banks=frequency_banks(&seed,0.,9.8,1.,1.)?;
    let index=42;
    let twin=63*64+index;
    assert_eq!(banks[0][index][0],seed[index].h0[0]+seed[twin].h0[0]);
    assert_eq!(banks[0][index],banks[0][twin]);
    assert!(banks.iter().all(|b| b[31*64..32*64].iter().all(|v| *v==[0.;2])));
    let later=frequency_banks(&seed,0.75,9.8,1.,1.)?;
    assert!(banks[0].iter().zip(&later[0]).any(|(a,b)| a!=b));
    Ok(())
}

/// Native 0x1450 performs rows then columns. The flag-zero job first
/// conjugates the input, transforms with positive phase, then conjugates
/// the result and swaps its two half-bands; apply the equivalent
/// unnormalised forward transform and post-shift each dimension.
fn fft_stock(values:&mut [[f32;2]]) -> Result<()> {
    ensure!(values.len()==EDGE*EDGE, "UC1 FFT bank extent");
    let twiddle = std::array::from_fn::<_,{EDGE/2},_>(|i| {
        let angle = -(std::f64::consts::TAU*i as f64/EDGE as f64);
        [angle.cos() as f32,angle.sin() as f32]
    });
    let line = |row:&mut [[f32;2]]| {
        for i in 0..EDGE {
            let j=i.reverse_bits()>>(usize::BITS-EDGE.ilog2());
            if j>i { row.swap(i,j); }
        }
        for stage in 1..=EDGE.ilog2() {
            let n=1<<stage;
            for block in row.chunks_exact_mut(n) {
                let (a,b)=block.split_at_mut(n/2);
                for (i,(a,b)) in a.iter_mut().zip(b).enumerate() {
                    let [c,s]=twiddle[i*EDGE/n];
                    let re=c.mul_add(b[0],-s*b[1]);
                    let im=s.mul_add(b[0],c*b[1]);
                    *b=[a[0]-re,a[1]-im];
                    *a=[a[0]+re,a[1]+im];
                }
            }
        }
        row.rotate_left(EDGE/2);
    };
    for row in values.chunks_exact_mut(EDGE) { line(row); }
    let mut column=[[0.;2];EDGE];
    for j in 0..EDGE {
        for (i,row) in values.chunks_exact(EDGE).enumerate() { column[i]=row[j]; }
        line(&mut column);
        for (i,row) in values.chunks_exact_mut(EDGE).enumerate() { row[j]=column[i]; }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Controls {
    pub amplitude:f32,
    pub elevation:f32,
    pub direction:f32,
    pub chop:f32,
    pub wind:[f32;3],
    pub gravity:f32,
    pub speed:f32,
}

pub(super) struct Simulation {
    spectrum:Vec<FrequencyCell>,
    controls:Controls,
}

impl Simulation {
    /// Reset-relative stream until the guest owns the full shared native
    /// RNG. This preserves the stock seed/recurrence rather than taking
    /// random values from the host's process or a per-frame seed.
    pub(super) fn new(controls:Controls) -> Result<Self> {
        let spectrum=seeded_frequencies(controls.amplitude,
            Vec3::from(controls.wind),controls.gravity,&mut NativeRandom::RESET.clone())?;
        Ok(Self { spectrum,controls })
    }

    pub(super) fn update(&self, elapsed:f32) -> Result<Vec<u8>> {
        let p=self.controls;
        let mut banks=frequency_banks(&self.spectrum,elapsed,p.gravity,p.speed,p.direction)?;
        for b in &mut banks { fft_stock(b)?; }
        pack_fft_displacements(&banks[0],&banks[1],&banks[2],p.chop,p.elevation)
    }
}

#[test]
fn uc1_spectrum_fft64_matches_native_off_axis_complex_bank() -> Result<()> {
    let mut bank=[[0.;2];EDGE*EDGE];
    let inputs=[(0,0,[0.25,-0.75]),(1,2,[1.,0.]),(5,11,[0.4,-0.3]),(63,45,[-2.,0.5])];
    for (x,y,v) in inputs { bank[x*EDGE+y]=v; }
    fft_stock(&mut bank)?;
    for (x,y,v) in [(0,0,[-2.35,-0.55]),(0,1,[-0.7047039,-3.1081202]),
        (1,2,[0.7371087,0.6796957]),(4,3,[-1.621173,1.3518591])] {
        assert!(glam::Vec2::from(bank[x*EDGE+y]).abs_diff_eq(glam::Vec2::from(v),3e-6));
    }
    // The independently interpreted native 64x64 bank agreed with this
    // analytic oracle across all 4096 complex samples (max error 1.3e-6).
    for x in 0..EDGE { for y in 0..EDGE {
        let expected=inputs.into_iter().fold(glam::DVec2::ZERO,|acc,(a,b,[re,im])| {
            let t=-std::f64::consts::TAU*((a*(x+32)+b*(y+32))%EDGE) as f64/EDGE as f64;
            let (s,c)=t.sin_cos();
            acc+glam::DVec2::new(c*re as f64-s*im as f64,s*re as f64+c*im as f64)
        });
        assert!(glam::Vec2::from(bank[x*EDGE+y]).abs_diff_eq(expected.as_vec2(),3e-6));
    }}
    Ok(())
}
