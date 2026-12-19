// SPDX-License-Identifier: MPL-2.0
//! Literal pieces of the original BCUS98103 WaterBump job, independent of
//! the WaterDisp surface-deformation kernel and of actor wake requests.
use glam::Vec3;

/// WaterBumpPpu +0x124. The moving origin and span are copied together by
/// 0x394e10. Fixed-origin mode uses -0.5 * span on both horizontal axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SamplingRegion {
    Moving { origin: Vec3, span: f32 },
    Centered { span: f32 },
    Disabled,
}

impl SamplingRegion {
    pub(crate) fn published(self) -> [f32; 4] {
        match self {
            Self::Moving { origin, span } => origin.extend(span).to_array(),
            Self::Centered { span } => [-0.5 * span, 0., -0.5 * span, span],
            // 0x394ea8 returns a zero vector for mode 2, distinct from
            // WaterMgr's external disabled value (0,0,0,1) at 0x397528.
            Self::Disabled => [0.; 4],
        }
    }
}

// In the mounted SPU job at 0x10156b40, 0x0ec0..0x0f10 groups
// horizontal neighbors and vertical neighbors, then performs FM, FNMS.
// 0x0f14..0x0f50 clamps the result to [-2,2].
#[inline]
pub(crate) fn next_height(older: f32, left: f32, right: f32, above: f32, below: f32) -> f32 {
    let neighbor_gain = f32::from_bits(0x3efa_e147);
    let previous_gain = f32::from_bits(0x3f7a_e147);
    let sum = (left + right) + (above + below);
    (-older).mul_add(previous_gain, sum * neighbor_gain).clamp(-2., 2.)
}

/// The source job packs the two central differences and height into the
/// first three bytes of the GPU source word. The fourth byte is zero.
/// This is the pre-remap byte order, not a guessed RGBA channel mapping.
#[inline]
pub(crate) fn packed_texel(height: f32, left: f32, right: f32, above: f32, below: f32) -> [u8; 4] {
    // 0x1188/0x11d0 form gradient*254+127; 0x11ec encodes
    // height*127+127. CFLTU 173 truncates at scale 0. The SHUFBs
    // retain the low byte of each converted unsigned word.
    let low = |value: f32| (value.max(0.).trunc() as u32 & 0xff) as u8;
    [
        low((right - left).mul_add(254., 127.)),
        low((below - above).mul_add(254., 127.)),
        low(height.mul_add(127., 127.)),
        0,
    ]
}

/// Default PPU initialization at 0x3977b4..0x3977cc.
pub(crate) const WAKE_EDGE:usize=128;
pub(crate) const WAKE_SPAN:f32=15.;

/// Original wake-opacity history is the low byte of the published texture
/// word, distinct from the three coefficients produced by the float stencil.
pub(crate) struct MaskHistory {
    previous: Box<[u8]>,
    next: Box<[u8]>,
}

impl Default for MaskHistory {
    fn default() -> Self {
        let zeroed = || vec![0; WAKE_EDGE * WAKE_EDGE].into_boxed_slice();
        Self { previous: zeroed(), next: zeroed() }
    }
}

impl MaskHistory {
    /// An admitted linear-texel stamp (PPU 0x3948d0..0x394b64).
    /// The original adds a weighted pulse to both source buffers. Only
    /// the selected source participates in this next published frame;
    /// the other is overwritten by the update.
    pub(crate) fn stamp(&mut self, x: i32, z: i32, strength: f32) -> bool {
        if !strength.is_finite() || strength <= 0. { return false; }
        if !(0..WAKE_EDGE as i32).contains(&x) || !(0..WAKE_EDGE as i32).contains(&z) {
            return false;
        }
        // These nine floats are loaded from original VA 0x10046648.
        const WEIGHTS:[f32;9] = [0.15,0.375,0.15,0.375,0.5,0.375,0.15,0.375,0.15];
        let intensity = 255. * f64::from(strength);
        for (i, weight) in WEIGHTS.into_iter().enumerate() {
            let (dx,dz) = ((i / 3) as i32 - 1, (i % 3) as i32 - 1);
            let (u,v) = (x+dx,z+dz);
            if !(0..WAKE_EDGE as i32).contains(&u) || !(0..WAKE_EDGE as i32).contains(&v) { continue; }
            let amount = (f64::from(weight) * intensity).trunc().rem_euclid(256.) as u8;
            let sample = &mut self.previous[v as usize * WAKE_EDGE + u as usize];
            *sample = sample.saturating_add(amount);
        }
        true
    }

    /// Packet +20 is X in four-texel groups; +24 is the Z row delta.
    /// SPU 0x1810..0x1958 clips the prior patch rather than wrapping it.
    /// The original 256-word LUT at +0x1fd0 is saturating decrement.
    pub(crate) fn advance(&mut self, x_groups: i32, z_rows: i32) {
        let dx = i64::from(x_groups)*4;
        let dz = i64::from(z_rows);
        for z in 0..WAKE_EDGE {
            for x in 0..WAKE_EDGE {
                let (u,v) = (x as i64-dx,z as i64-dz);
                self.next[z*WAKE_EDGE+x] = if (0..WAKE_EDGE as i64).contains(&u)
                    && (0..WAKE_EDGE as i64).contains(&v) {
                    self.previous[v as usize*WAKE_EDGE+u as usize].saturating_sub(1)
                } else { 0 };
            }
        }
        std::mem::swap(&mut self.previous,&mut self.next);
    }

    pub(crate) fn alpha(&self) -> &[u8] { &self.previous }
}

#[test]
fn uc1_wake_mask_advects_and_decays_like_the_mounted_spu() {
    let mut field = MaskHistory::default();
    for z in 0..WAKE_EDGE {
        for x in 0..WAKE_EDGE { field.previous[z*WAKE_EDGE+x] = (71*z+29*x) as u8; }
    }
    field.advance(1,-3);
    // Independent original SPU execution at 0x1790..0x1958 tested all
    // 16,384 values against this advection/decay, including clipped rows.
    for (x,z,want) in [(0,0,0),(1,1,0),(4,0,212),(5,0,241),(127,124,39),(127,125,0),(40,113,63)] {
        assert_eq!(field.alpha()[z*WAKE_EDGE+x],want);
    }
    field.advance(i32::MAX,i32::MIN);
    assert!(field.alpha().iter().all(|a|*a==0));
    assert!(!field.stamp(-1,1,0.5));
    assert!(!field.stamp(20,20,0.));
    assert!(field.stamp(20,20,1.));
    assert_eq!(field.alpha()[20*WAKE_EDGE+20],127);
    assert_eq!(field.alpha()[20*WAKE_EDGE+21],95);
    assert_eq!(field.alpha()[19*WAKE_EDGE+19],38);
    for _ in 0..3 { assert!(field.stamp(20,20,1.)); }
    assert_eq!(field.alpha()[20*WAKE_EDGE+20],255);
    field.advance(0,1);
    assert_eq!(field.alpha()[21*WAKE_EDGE+20],254);
    assert!(field.stamp(0,0,1.));
    assert_eq!(field.alpha()[WAKE_EDGE-1],0,"stamp never wraps at a row edge");
}

pub(crate) const CENTERED_EDGE: usize = 256;
pub(crate) const CENTERED_SPAN: f32 = 150.;

/// WaterBump mode 1 uses a 256x256 linear one-byte mask, not the mode 0
/// 128x128 four-channel surface. The +0x10 texture word is 0xaaff, so the
/// original B8 resource's one storage channel also reaches T11 alpha.
pub(crate) struct CenteredMask {
    value: Box<[u8]>,
    scratch: Box<[u8]>,
    populated: bool,
}

impl Default for CenteredMask {
    fn default() -> Self {
        let zero = || vec![0; CENTERED_EDGE * CENTERED_EDGE].into_boxed_slice();
        Self { value:zero(), scratch:zero(), populated:false }
    }
}

impl CenteredMask {
    /// Native 0x394ba8..0x394c58 centered, direct one-byte producer. World
    /// X addresses the inner coordinate; Z is the row. The native FCTIWZ
    /// truncates before adding the +128 center, not after.
    pub(crate) fn stamp(&mut self, world: Vec3, strength: f32) -> bool {
        if !world.is_finite() || !strength.is_finite() { return false; }
        let cell=CENTERED_SPAN / CENTERED_EDGE as f32;
        let coord=|v:f32| (v / cell - 0.5).trunc() as i32;
        let (x,z)=(coord(world.x).saturating_add(128),coord(world.z).saturating_add(128));
        if !(0..CENTERED_EDGE as i32).contains(&x) || !(0..CENTERED_EDGE as i32).contains(&z) { return false; }
        let i=z as usize*CENTERED_EDGE+x as usize;
        let value=(strength*255.).trunc() as i32 as u8;
        self.value[i]=value;
        self.populated |= value!=0;
        true
    }

    pub(crate) fn advance(&mut self) -> bool {
        if !self.populated { return false; }
        let mut nonzero=false;
        self.scratch[..2*CENTERED_EDGE].fill(0);
        self.scratch[(CENTERED_EDGE-2)*CENTERED_EDGE..].fill(0);
        // The 0x898 job computes on packed groups of four byte cells,
        // then zeroes 512 bytes at both ends (0xb10..0xb60).
        for i in 2*CENTERED_EDGE..(CENTERED_EDGE-2)*CENTERED_EDGE {
            let center=u16::from(self.value[i])*4/5;
            let shoulder=|o:usize|u16::from(self.value[o].saturating_sub(1))/19;
            let value=(center+shoulder(i-1)+shoulder(i+1)+shoulder(i-CENTERED_EDGE)+shoulder(i+CENTERED_EDGE)) as u8;
            self.scratch[i]=value;
            nonzero |= value != 0;
        }
        self.populated=nonzero;
        std::mem::swap(&mut self.value,&mut self.scratch);
        true
    }

    pub(crate) fn alpha(&self)->&[u8] { &self.value }

    /// Host RGBA8 transfer equivalent to the original all-lanes-from-B
    /// component selection; the ocean shader only reads .a.
    pub(crate) fn texture(&self) -> anyhow::Result<Vec<u8>> {
        let rgba=self.alpha().iter().flat_map(|&b|[b;4]).collect::<Vec<_>>();
        crysirror_scene::program::encode_rgba_base_level(CENTERED_EDGE as u32,CENTERED_EDGE as u32,&rgba)
    }
}

#[test]
fn uc1_centered_wake_matches_mounted_spu_and_stamp() {
    let mut field=CenteredMask::default();
    assert!(!field.advance());
    assert!(field.stamp(Vec3::ZERO,1.));
    assert_eq!(field.alpha()[128*256+128],255);
    assert!(!field.stamp(Vec3::new(100.,0.,0.),1.));
    assert!(field.advance());
    assert_eq!(field.alpha()[128*256+128],204);
    assert_eq!(field.alpha()[127*256+128],13);
    assert_eq!(field.alpha()[128*256+129],13);
    let texture=field.texture().unwrap();
    let (decoded, generate)=crysirror_scene::program::decode_texture_with_mips(&texture).unwrap();
    assert!(!generate,"single-level original centered descriptor");
    assert_eq!((decoded.width,decoded.height),(256,256));
    assert_eq!(&decoded.rgba[(128*256+128)*4..(128*256+129)*4],&[204;4]);

    // Independent mounted SPU execution at 0x898 on a mixed scalar grid.
    for (i,v) in field.value.iter_mut().enumerate() {
        *v=(71*(i/512)+29*((i/4)%128)+77*(i%4)) as u8;
    }
    assert!(field.advance());
    for (i,expected) in [(511,0),(512,76),(516,103),(8192,118),(41914,132),
        (55357,220),(65023,78),(65024,0)] {
        assert_eq!(field.alpha()[i],expected,"original native mask index {i}");
    }
}

/// StateObject floating-boat wake producer, 0x1b0b8c..0x1b0f24.
pub(crate) const BOAT_WAKE_JOINTS: [u32;7] = [
    0x5387_4e00, 0xe5a0_540f, 0xbe23_0568, 0x75e0_2986, 0xc6b8_029d, 0x2399_2b06, 0x1668_a5e1,
];
const BOAT_STAMPS: [(usize,usize,f32,f32,f32);12] = [
    (0,0,0.503,0.8,0.1), (1,1,0.503,0.8,0.1),
    (0,2,0.33,0.4,0.2), (0,2,0.65,0.4,0.2),
    (1,3,0.33,0.4,0.2), (1,3,0.66,0.4,0.2),
    (2,2,0.5,0.6,0.3), (3,3,0.7,0.6,0.3),
    (4,2,0.5,0.2,0.5), (4,3,0.5,0.2,0.5),
    (5,5,0.5,1.,0.), (6,6,0.5,1.,0.),
];

pub(crate) struct BoatWake(super::uc1_spectrum::NativeRandom);
impl Default for BoatWake {
    // Original shared RNG state outside this producer is not reconstructed.
    // Start at the attested native reset words, not an external random seed.
    fn default()->Self { Self(super::uc1_spectrum::NativeRandom::RESET) }
}

impl BoatWake {
    pub(crate) fn submit(&mut self,mask:&mut CenteredMask,joints:[Vec3;7])->usize {
        BOAT_STAMPS.iter().filter(|&&(a,b,w,strength,jitter)| {
            let from=joints[a]; let to=joints[b];
            let baseline=(from*(1.-w)).to_array();
            let point=to.to_array();
            let noise=std::array::from_fn::<_,3,_>(|_|self.0.unit()-0.5);
            let out=Vec3::from_array(std::array::from_fn(|i|
                jitter.mul_add(noise[i],point[i].mul_add(w,baseline[i]))));
            mask.stamp(out,strength)
        }).count()
    }
}

#[test]
#[ignore = "attests the floating boat emitter rows against the retail PPU ELF"]
fn uc1_boat_wake_stock_producer_rows() -> anyhow::Result<()> {
    use anyhow::Context;
    use std::os::unix::fs::FileExt;
    let dir = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let elf=std::fs::File::open(dir.join("../../EBOOT.elf"))?;
    let mut bytes=[0u8;240];
    elf.read_exact_at(&mut bytes,0x100a_4328-0x100a_0000+0x86_0000)?;
    for (row,(a,b,w,s,j)) in BOAT_STAMPS.into_iter().enumerate() {
        let f=|i:usize|u32::from_be_bytes(bytes[row*20+i*4..row*20+i*4+4].try_into().unwrap());
        assert_eq!([a as u32,b as u32,w.to_bits(),s.to_bits(),j.to_bits()],std::array::from_fn(f));
    }
    let mut stream=BoatWake::default();
    let mut mask=CenteredMask::default();
    let joints=std::array::from_fn(|i|Vec3::new(i as f32*3.,-1.15,i as f32*2.));
    assert_eq!(stream.submit(&mut mask,joints),12);
    assert!(mask.alpha().contains(&255),"both original propeller strength values are 1.0");
    assert!(mask.advance() && mask.alpha().contains(&204));
    assert_eq!(stream.submit(&mut mask,[Vec3::splat(5000.);7]),0,"outside stock wake bounds");
    Ok(())
}

/// Typed boundary for the stock SPU kernel. The owner publishes a patch
/// and its shifts. This implements the original moving mode stencil,
/// not the separate centered-mode bank selection.
pub(crate) struct History {
    older:Box<[f32]>,
    active:Box<[f32]>,
    scratch:Box<[f32]>,
}

impl Default for History {
    fn default()->Self {
        let zero=||vec![0.;WAKE_EDGE*WAKE_EDGE].into_boxed_slice();
        Self {older:zero(),active:zero(),scratch:zero()}
    }
}

impl History {
    /// An already-produced WaterBump impulse, not a synthetic emitter.
    /// Filtering scene contacts and rasterizing original input particles
    /// are the caller's responsibility.
    pub(crate) fn impulse(&mut self, x:usize,z:usize, value:f32)->Option<()> {
        if x==0 || z==0 || x>=WAKE_EDGE-1 || z>=WAKE_EDGE-1 || !value.is_finite(){return None}
        self.active[z*WAKE_EDGE+x]+=value;
        Some(())
    }

    pub(crate) fn step(&mut self) {
        for z in 1..WAKE_EDGE-1 {
            for x in 0..WAKE_EDGE {
                let i=z*WAKE_EDGE+x;
                self.scratch[i]=next_height(self.older[i],self.active[i-1],self.active[i+1],
                    self.active[i-WAKE_EDGE],self.active[i+WAKE_EDGE]);
            }
        }
        std::mem::swap(&mut self.older,&mut self.active);
        std::mem::swap(&mut self.active,&mut self.scratch);
    }

    pub(crate) fn raw_texel(&self,x:usize,z:usize)->Option<[u8;4]> {
        if x >= WAKE_EDGE || z >= WAKE_EDGE { return None; }
        // The packed iterator advances through contiguous vector groups
        // (0x1158); the horizontal neighbors continue across each row's
        // endpoint. The publisher overwrites its first/last texture row
        // with 0x7f7f7fff (0x1278..0x12f4).
        if z == 0 || z == WAKE_EDGE-1 { return Some([127, 127, 127, 255]); }
        let i=z*WAKE_EDGE+x;
        Some(packed_texel(self.active[i],self.active[i-1],self.active[i+1],
            self.active[i-WAKE_EDGE],self.active[i+WAKE_EDGE]))
    }
}

#[test]
fn uc1_wake_history_maintains_independent_frames() {
    let mut field=History::default();
    let (x,z)=(64,7);
    assert!(field.impulse(0,z,1.).is_none());
    field.impulse(x,z,1.).unwrap();
    assert_eq!(field.raw_texel(x,z),Some([127,127,254,0]));
    assert_eq!(field.raw_texel(x-1,z),Some([125,127,127,0]));
    field.step();
    assert_eq!(field.raw_texel(x,z),Some([127,127,127,0]));
    for (u,v) in [(x-1,z),(x+1,z),(x,z-1),(x,z+1)] {
        assert_eq!(field.active[v*WAKE_EDGE+u],f32::from_bits(0x3efa_e147));
    }
    field.step();
    let stock_gain = f32::from_bits(0x3efa_e147);
    assert_eq!(field.active[z*WAKE_EDGE+x],
        next_height(1.,stock_gain,stock_gain,stock_gain,stock_gain));
    assert_eq!(field.raw_texel(0,z),Some([127,127,127,0]));
    assert_eq!(field.raw_texel(0,0),Some([127,127,127,255]));
    assert_eq!(field.raw_texel(WAKE_EDGE,z),None);
    assert_eq!(SamplingRegion::Centered{span:WAKE_SPAN}.published(),[-7.5,0.,-7.5,15.]);
}

// The values below come from executing the mounted original SPU's 0xde0
// stencil and 0x10a8 encoder on separate, sparse older/active histories.
#[test]
fn uc1_wake_moving_mode_matches_mounted_spu_steps_and_texels() {
    let mut field = History::default();
    for (x,z,older,active) in [
        (64,7,0.,1.), (65,8,0.25,-0.75), (63,6,-0.4,0.25), (64,6,-0.7,0.),
    ] {
        field.older[z*WAKE_EDGE+x] = older;
        field.impulse(x,z,active).unwrap();
    }
    field.step();
    for (x,z,expected) in [
        (63,6,[169,251,176,0]), (64,6,[27,127,35,0]), (65,6,[0,158,127,0]),
        (63,7,[127,27,204,0]), (64,7,[2,0,127,0]), (65,7,[127,64,142,0]),
        (63,8,[158,0,127,0]), (64,8,[64,127,142,0]), (65,8,[2,2,95,0]),
        (0,0,[127,127,127,255]), (127,0,[127,127,127,255]), (127,127,[127,127,127,255]),
        (127,7,[127,127,127,0]), (0,7,[127,127,127,0]), (1,7,[127,127,127,0]),
    ] {
        assert_eq!(field.raw_texel(x,z), Some(expected), "original moving-mode texel {x},{z}");
    }
}

#[test]
fn uc1_wake_stock_inner_stencil_and_raw_pixel_encoding() {
    assert_eq!(next_height(0., 0., 0., 0., 0.), 0.);
    assert_eq!(next_height(0., 0.25, 0.25, 0.25, 0.25), f32::from_bits(0x3efa_e147));
    assert_eq!(next_height(1., 0., 0., 0., 0.), -f32::from_bits(0x3f7a_e147));
    assert_eq!(next_height(-2., 2., 2., 2., 2.), 2.);
    assert_eq!(next_height(2., -2., -2., -2., -2.), -2.);
    assert_eq!(packed_texel(0., 0., 0., 0., 0.), [127,127,127,0]);
    assert_eq!(packed_texel(0.5, -0.25, 0.25, 0.125, 0.), [254,95,190,0]);
    assert_eq!(SamplingRegion::Centered { span: 16. }.published(), [-8.,0.,-8.,16.]);
    assert_eq!(SamplingRegion::Moving { origin: Vec3::new(3.,2.,1.), span: 16. }.published(), [3.,2.,1.,16.]);
    assert_eq!(SamplingRegion::Disabled.published(), [0.; 4]);
}

#[test]
#[ignore = "attests coefficients, entry points, and byte shuffles from the retail WaterBump job"]
fn uc1_wake_embedded_spu_stencil_and_upload_writes_are_original() -> anyhow::Result<()> {
    use anyhow::Context;
    use std::os::unix::fs::FileExt;
    let dir = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let elf = std::fs::File::open(dir.join("../../EBOOT.elf"))?;
    let at = 0x1015_6b40u64 - 0x100a_0000 + 0x86_0000;
    let mut raw = [0u8; 0x2c30];
    elf.read_exact_at(&mut raw, at)?;
    let w = |o| u32::from_be_bytes(raw[o..o + 4].try_into().unwrap());
    assert_eq!((w(0x10),w(0x14),w(0x20)), (0x1e38,0x2c30,0xc0dec0de));
    // ILHU+IOHL pairs for the exact f32 literals, FNMS with the older
    // sample, and the clamp limits loaded with ILHU.
    for (o, expected) in [
        (0xdf0,0x411f7d1b), (0xe08,0x60f0a39b), (0xdf8,0x411fbd1a), (0xe10,0x60f0a39a),
        (0xe1c,0x41200017), (0xe20,0x41600016), (0xec8,0x5891a2bd), (0xee8,0x588f9eb7),
        (0xef8,0x58c6dbb2), (0xf08,0xd56698b2), (0xf54,0x24000aa0),
        (0x1118,0x4121bf17), (0x1120,0x41217f16), (0x1168,0x58a28649), (0x1180,0x58a10405),
        (0x1188,0xe7c5e496), (0x11ec,0xe6c5a796), (0x11fc,0x766b5f31), (0x124c,0x24000c22),
    ] { assert_eq!(w(o), expected, "original wake SPU +{o:#06x}"); }
    assert_eq!(&raw[0x1fb0..0x1fc0], &[3,19,0,0,7,23,0,0,11,27,0,0,15,31,0,0]);
    assert_eq!(&raw[0x1fc0..0x1fd0], &[0,1,19,3,4,5,23,7,8,9,27,11,12,13,31,15]);
    for i in 0usize..256 {
        assert_eq!(w(0x1fd0+4*i),i.saturating_sub(1) as u32);
        assert_eq!(w(0x23d0+4*i),(i*4/5) as u32);
        assert_eq!(w(0x27d0+4*i),(i.saturating_sub(1)/19) as u32);
    }
    for (o,expected) in [(0x17e0,0x14c02647),(0x17e4,0x143fe4c8),(0x184c,0x0f608257),
        (0x1904,0x0f60972d),(0x1914,0x850aab0c),(0x191c,0x24000426)] {
        assert_eq!(w(o),expected,"original mask SPU +{o:#06x}");
    }
    let mut weights=[0u8;36];
    elf.read_exact_at(&mut weights,0x1004_6648-0x1000_0000+0x7c_0000)?;
    for (word,value) in weights.chunks_exact(4).zip([0.15f32,0.375,0.15,0.375,0.5,0.375,0.15,0.375,0.15]) {
        assert_eq!(u32::from_be_bytes(word.try_into().unwrap()),value.to_bits());
    }
    Ok(())
}
