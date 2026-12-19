// SPDX-License-Identifier: MPL-2.0
//! Narrow retail temple-amazon-intro source admission. Rows remain on
//! their original player/main/Sullivan tracks; the six-row child is an
//! independent IGC and is not a substitute for the parent completing.
use crate::{
    dc::{Dc, sid},
    uc1_encounter::{IgcDefinition, IgcRowKind},
};
use anyhow::Result;

pub(crate) const INTRO: u32 = sid("temple-amazon-intro");
pub(crate) const CHILD: u32 = sid("temple-vo-are-you-even-listening");
pub(crate) const PLAYER: u32 = sid("player");
pub(crate) const SULLIVAN: u32 = sid("sullivan");
pub(crate) const CAMERA: u32 = sid("camera-amazon-intro-igc-1");
pub(crate) const HERO_CLIP: u32 = sid("hero-temple-0a-level-intro");
pub(crate) const SULLY_CLIP: u32 = sid("sullivan-temple-0a-level-intro");
pub(crate) const HEAD_NOD: u32 = sid("head-nod-a1");
pub(crate) const LOCATOR: u32 = sid("igc-amazon-intro-ap-1");

/// Mounted Temple 1 uses the same authored archetype and Amazon outfit,
/// but three different continuation objects, not the old live 0B actor.
pub(crate) fn sullivan_checkpoint(level:&str,name:&str)->bool{
    matches!((level,name),
        ("temple-0b","continue-sullivan-temple-found-1")
        |("temple-1","continue-sullivan-temple-entrance-1"
            |"continue-sullivan-temple-entrance-post-1"
            |"continue-sullivan-temple-pre-door-1"
            |"continue-sullivan-temple-burn-scaffold-1"
            |"continue-sullivan-temple-calendar-top-1"))
}


#[derive(Clone, Copy)]
enum Operand {
    Text(&'static str),
    Bits(u32),
    Symbol(&'static str),
}
use Operand::{Bits, Symbol, Text};

const ONE_TEXT: u64 = 0x2f01084d66287823;
const ZERO: u64 = 0x9467054b4ca84c40;
const FLOAT: u64 = 0x4ea6ccb092ec89c6;
const ATOM: u64 = 0x464db01d1f734b65;
const VOICE: u64 = 0x30cf7b5d332b024a;
const LOOK: u64 = 0xd0972bce0a5acbbd;
const OPEN: u64 = 0x4f374683808bb1bc;

struct Row(&'static str, u64, &'static str, &'static [Operand]);
impl Row {
    fn validate(&self, dc: &Dc, row: &crate::uc1_encounter::IgcRow) -> Result<Option<u32>> {
        let Row(track, hash, op, operands) = *self;
        if row.track.id != sid(track) || !row.declared_locally {
            return Ok(None);
        }
        let IgcRowKind::Script(address) = row.kind else {
            return Ok(None);
        };
        let (at, code) = crate::script::lambda_code(dc, address)?;
        let got = code
            .into_iter()
            .flat_map(|v| v.to_be_bytes())
            .fold(0xcbf29ce484222325u64, |x, b| {
                (x ^ u64::from(b)).wrapping_mul(0x100000001b3)
            });
        if got != hash || dc.mem.u32(at)? != sid(op) {
            return Ok(None);
        }
        for (i, o) in operands.iter().enumerate() {
            let value = dc.mem.u32(at + 4 + 4 * i as u32)?;
            let matches = match o {
                Text(s) => value != 0 && dc.mem.cstr(value)? == *s,
                Symbol(s) => value == sid(s),
                Bits(w) => value == *w,
            };
            if !matches {
                return Ok(None);
            }
        }
        Ok(Some(address))
    }
}

const P: &str = "player";
const S: &str = "sullivan";
const M: &str = "main";
const A: &str = "audio";
const OPEN_AP: &str = "igc-amazon-intro-ap-1";
const CAM: &str = "camera-amazon-intro-igc-1";
const MAIN_LINES: [(&str, &str); 4] = [
    (S, "vox-amz01-sul-01"),
    (P, "vox-amz01-drk-02"),
    (S, "vox-amz01-sul-03"),
    (P, "vox-amz01-drk-04"),
];
const CHILD_LINES: [(&str, &str); 6] = [
    (S, "vox-AMZ13_SUL_01_ea"),
    (S, "vox-AMZ13_SUL_01_eb"),
    (S, "vox-AMZ13_SUL_01_ec"),
    (S, "vox-AMZ13_SUL_01_ed"),
    (P, "vox-AMZ13_DRK_01"),
    (S, "vox-AMZ13_SUL_02"),
];

pub(crate) fn sullivan_voice(id: u32) -> bool {
    id==sid(CALENDAR_VOICE) || BRAZIER_HINT_VOICES.map(sid).contains(&id)
        || CALENDAR_LADDER_HINT_LINES.map(sid).contains(&id) ||
    [FIRST_DOOR_WANTS_VOICE,SULLIVAN_CART_LINE,SULLIVAN_CART_POST_LINES[0],
        SULLIVAN_CART_POST_LINES[1],SULLIVAN_JOURNAL_READING_LINE].map(sid).contains(&id) || matches!(id,GOOD_WORK_LINE|RUBBLE_WALK_LINE) || id==sid(LOOKOUT_LINE) || id==sid(FLASHLIGHT_LINE) || RUBBLE_DIALOGUE.iter().any(|(actor,line)| *actor==S && sid(line)==id) || MAIN_LINES
        .iter()
        .chain(&CHILD_LINES)
        .any(|(actor, line)| *actor == S && sid(line) == id)
}

const ROWS: [Row; 37] = [
    Row(P, ONE_TEXT, "igc-bind", &[Text(P)]),
    Row(P, 0xdb14c41f8c52529f, "igc-enable-camera", &[]), // immediate -1
    Row(
        P,
        FLOAT,
        "igc-set-camera-fade-out-time",
        &[Bits(3f32.to_bits())],
    ),
    Row(P, 0x2c52bcf55a7ff567, "set-water-state", &[]), // 109 -> true
    Row(P, 0x22c282862f6e11b0, "set-water-state", &[]), // 110 -> true
    Row(P, 0x0b9b9490dd6fed85, "set-water-state", &[]), // 111 -> true
    Row(P, ATOM, "set-walk-mode", &[Symbol("walk")]),
    Row(S, ONE_TEXT, "igc-bind", &[Text(S)]),
    Row(
        S,
        OPEN,
        "igc-play-animation",
        &[
            Text(S),
            Text("sullivan-temple-0a-level-intro"),
            Bits(1f32.to_bits()),
            Bits(0),
            Symbol("get-spawner-locator"),
            Text(OPEN_AP),
        ],
    ),
    Row(
        P,
        OPEN,
        "igc-play-animation",
        &[
            Text(P),
            Text("hero-temple-0a-level-intro"),
            Bits(1f32.to_bits()),
            Bits(0),
            Symbol("get-spawner-locator"),
            Text(OPEN_AP),
        ],
    ),
    Row(S, ZERO, "igc-unbind", &[]),
    Row(M, 0xbfda9a450f7c3753, "igc-wait-frames", &[]), // 210 frames
    Row(
        S,
        LOOK,
        "look-at-object",
        &[Text(S), Text(P), Text("targHead")],
    ),
    Row(
        M,
        VOICE,
        "igc-say",
        &[Text(MAIN_LINES[0].0), Text(MAIN_LINES[0].1)],
    ),
    Row(M, FLOAT, "igc-wait", &[Bits(0)]),
    Row(
        P,
        0x4841b0aba4a25f2a,
        "camera-enable",
        &[Text(CAM), Text("fixed")],
    ), // blend 0, priority 7
    Row(P, FLOAT, "igc-wait", &[Bits(2f32.to_bits())]),
    Row(
        P,
        0x374d933e3c30a9cf,
        "camera-fade-out",
        &[Text(CAM), Bits(3f32.to_bits())],
    ),
    Row(
        P,
        LOOK,
        "look-at-object",
        &[Text(P), Text(S), Text("headb")],
    ),
    Row(M, ONE_TEXT, "clear-look-at", &[Text(S)]),
    Row(
        M,
        LOOK,
        "look-at-object",
        &[Text(P), Text(S), Text("targHead")],
    ),
    Row(
        M,
        0x81604f2d4b0ee62b,
        "layer-animation",
        &[Text(S), Text("head-nod-a1")],
    ),
    Row(
        M,
        VOICE,
        "igc-say",
        &[Text(MAIN_LINES[1].0), Text(MAIN_LINES[1].1)],
    ),
    Row(M, FLOAT, "igc-wait", &[Bits(0)]),
    Row(M, ONE_TEXT, "clear-look-at", &[Text(P)]),
    Row(
        M,
        LOOK,
        "look-at-object",
        &[Text(S), Text(P), Text("targHead")],
    ),
    Row(
        M,
        VOICE,
        "igc-say",
        &[Text(MAIN_LINES[2].0), Text(MAIN_LINES[2].1)],
    ),
    Row(M, FLOAT, "igc-wait", &[Bits(0)]),
    Row(M, ONE_TEXT, "clear-look-at", &[Text(S)]),
    Row(
        M,
        LOOK,
        "look-at-object",
        &[Text(P), Text(S), Text("targHead")],
    ),
    Row(
        M,
        VOICE,
        "igc-say",
        &[Text(MAIN_LINES[3].0), Text(MAIN_LINES[3].1)],
    ),
    Row(M, ONE_TEXT, "clear-look-at", &[Text(S)]),
    Row(M, ONE_TEXT, "clear-look-at", &[Text(P)]),
    Row(M, ONE_TEXT, "igc-signal", &[Text("done")]),
    Row(P, ONE_TEXT, "igc-wait-for", &[Text("done")]),
    Row(
        P,
        ATOM,
        "igc-activate",
        &[Symbol("temple-vo-are-you-even-listening")],
    ),
    Row(P, ATOM, "set-walk-mode", &[Symbol("run")]),
];

pub(crate) struct Script {
    pub(crate) rows: [u32; 37],
    pub(crate) main_voices: [(u32, u32); 4],
    pub(crate) child_voices: [(u32, u32); 6],
}
impl Script {
    pub(crate) fn read(
        dc: &Dc,
        intro: &IgcDefinition,
        child: &IgcDefinition,
    ) -> Result<Option<Self>> {
        fn exact(d: &IgcDefinition, id: u32, flags: u32, tracks: &[&str], n: usize) -> bool {
            d.id == id
                && sid(&d.name) == id
                && d.scene == "temple"
                && d.flags == flags
                && d.gate_update.is_none()
                && d.rows.len() == n
                && d.tracks
                    .iter()
                    .map(|t| t.id)
                    .eq(tracks.iter().map(|s| sid(s)))
        }
        if !dc.uc1 || !exact(intro, INTRO, 1, &[M, P, S], 37) || !exact(child, CHILD, 3, &[A], 6) {
            return Ok(None);
        }
        let mut addresses = [0; 37];
        for ((spec, row), address) in ROWS.iter().zip(&intro.rows).zip(&mut addresses) {
            let Some(found) = spec.validate(dc, row)? else {
                return Ok(None);
            };
            *address = found;
        }
        for (i, row) in child.rows.iter().enumerate() {
            let (a, b) = CHILD_LINES[i];
            // The child retains voice actor and sequence; same lambda
            // structure and bytewise strings as the parent.
            let IgcRowKind::Script(lambda) = row.kind else {
                return Ok(None);
            };
            let (at, code) = crate::script::lambda_code(dc, lambda)?;
            let hash = code
                .into_iter()
                .flat_map(|v| v.to_be_bytes())
                .fold(0xcbf29ce484222325u64, |x, b| {
                    (x ^ u64::from(b)).wrapping_mul(0x100000001b3)
                });
            if row.track.id != sid(A)
                || !row.declared_locally
                || hash != VOICE
                || dc.mem.u32(at)? != sid("igc-say")
                || dc.mem.cstr(dc.mem.u32(at + 4)?)? != a
                || dc.mem.cstr(dc.mem.u32(at + 8)?)? != b
            {
                return Ok(None);
            }
        }
        Ok(Some(Self {
            rows: addresses,
            main_voices: MAIN_LINES.map(|(a, b)| (sid(a), sid(b))),
            child_voices: CHILD_LINES.map(|(a, b)| (sid(a), sid(b))),
        }))
    }
}

#[test]
#[ignore = "requires mounted original UC1 IGC assets"]
fn uc1_amazon_intro_attests_every_mounted_row() -> Result<()> {
    use anyhow::Context;
    let p = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc = Dc::default();
    let d = std::fs::read(p.join("dc1/igc-temple.bin"))?;
    let module = dc.load(sid("igc-temple"), &d)?.clone();
    let catalog = crate::uc1_encounter::IgcCatalog::read(&module, &dc)?;
    let intro = catalog.get(INTRO).context("retail temple intro")?;
    let child = catalog.get(CHILD).context("independent retail child")?;
    let read = Script::read(&dc, intro, child)?.context("retail Amazon director receipt")?;
    assert_eq!(read.rows.len(), 37);
    assert_eq!(read.main_voices[0], (SULLIVAN, sid("vox-amz01-sul-01")));
    assert_eq!(read.child_voices[5], (SULLIVAN, sid("vox-AMZ13_SUL_02")));
    assert_eq!(read.main_voices[3].0, PLAYER);
    let mut shuffled = intro.clone();
    shuffled.rows.swap(33, 34); // a signal is not a wait receipt.
    assert!(Script::read(&dc, &shuffled, child)?.is_none());
    assert_eq!(CAMERA, sid("camera-amazon-intro-igc-1"));
    assert_eq!(LOCATOR, sid("igc-amazon-intro-ap-1"));
    Ok(())
}

/// The Temple 0B statue is a second, independently admitted IGC.
pub(crate) const STATUE_CUE:u32=sid("temple-entrance-expose");
const STATUE_NAME:&str="temple-entrance-expose-2";
pub(crate) const STATUE_ACTOR:u32=sid(STATUE_NAME);
pub(crate) const STATUE_CLIP:u32=sid("push-chunk");
pub(crate) const STATUE_HERO_CLIP:u32=sid("hero-push-chunk");

const PUSH_POS:&str="temple-entrance-expose-push-pos-1";
const BTN:&str="button-pressed";
const STATUE_TRACKS:[&str;6]=["player","statue","noise","camera","rumble","audio"];
const STATUE_ROWS:[Row;26]=[
    Row("rumble",ONE_TEXT,"igc-wait-for",&[Text(BTN)]),
    Row("rumble",FLOAT,"igc-wait",&[Bits(0.5f32.to_bits())]),
    Row("rumble",0x08d4ff39e19d0154,"start-rumble",&[Symbol("*temple-stone-push-igc*")]),
    Row("rumble",FLOAT,"igc-wait",&[Bits(2f32.to_bits())]),
    Row("rumble",FLOAT,"igc-wait",&[Bits(0.4f32.to_bits())]),
    Row("rumble",0x08d4ff39e19d0154,"start-rumble",&[Symbol("*temple-stone-entrance-igc*")]),
    Row("statue",ONE_TEXT,"igc-wait-for",&[Text(BTN)]),
    Row("statue",VOICE,"send-event",&[Text("disable-all-controls"),Text(P)]),
    Row("statue",0xdae00fae3263589a,"igc-play-animation",&[
        Text(STATUE_NAME),Text("push-chunk"),Bits(1f32.to_bits()),Bits(0),Symbol("get-ap-ref-locator")]),
    Row("statue",VOICE,"send-event",&[Text("go-done"),Text(STATUE_NAME)]),
    Row("statue",0xc0370373d9ec7635,"task-complete!",&[Symbol("temple-0"),Symbol("break-entrance")]),
    Row("statue",VOICE,"send-event",&[Text("enable-all-controls"),Text(P)]),
    Row("statue",ATOM,"igc-disable",&[Symbol("temple-entrance-expose")]),
    Row(A,ONE_TEXT,"igc-wait-for",&[Text(BTN)]),
    Row(A,ONE_TEXT,"play-music-stinger",&[Text("*music-playlist-rock-push*")]),
    Row(P,ONE_TEXT,"igc-wait-for",&[Text(BTN)]),
    Row(P,ATOM,"kill-message-id",&[Symbol("hint-push-statue")]),
    Row(P,0xe98e5c9f3fa0dcb8,"igc-play-animation",&[
        Text(P),Text("hero-push-chunk"),Bits(1f32.to_bits()),Bits(0.2f32.to_bits()),Symbol("get-ap-ref-locator"),
        Text(STATUE_NAME),Text("push-chunk")]),
    Row("noise",ONE_TEXT,"igc-wait-for",&[Text(BTN)]),
    Row("noise",FLOAT,"igc-wait",&[Bits(0.075f32.to_bits())]),
    Row("camera",0xa410d7413b50174d,"igc-enable-camera",&[]),
    Row("camera",FLOAT,"igc-set-camera-fade-in-time",&[Bits(2f32.to_bits())]),
    Row("camera",ONE_TEXT,"igc-wait-for",&[Text(BTN)]),
    Row("camera",FLOAT,"igc-wait",&[Bits(1.2f32.to_bits())]),
    Row("camera",0xdb14c41f8c52529f,"igc-enable-camera",&[]),
    Row("statue",ATOM,"igc-activate",&[Symbol("temple-sullivan-good-work")]),
];

pub(crate) struct StatueSource{
    pub(crate) rows:[u32;26],
    pub(crate) gate:u32,
    pub(crate) push_position:u32,
    pub(crate) heading_degrees:f32,
    pub(crate) hud:u32,
}

impl StatueSource{
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1) else{return Ok(None)};
        let Some((_,origin))=module.entries.iter().find(|(id,_)|*id==STATUE_CUE) else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let Some(stock)=catalog.get(STATUE_CUE) else{return Ok(None)};
        if stock.name!="temple-entrance-expose" || stock.scene!="temple" || stock.flags!=1
            || stock.rows.len()!=STATUE_ROWS.len()
            || !stock.tracks.iter().map(|t|t.id).eq(STATUE_TRACKS.map(sid))
            || dc.mem.u32(origin+0x20)?!=1
        {return Ok(None);}
        let table=dc.mem.u32(origin+0x24)?;
        let gate=dc.mem.u32(table)?;
        if dc.mem.type_of(gate)?!=crate::dc::TYPE_SCRIPT_LAMBDA || dc.mem.u32(table+4)?!=sid("Array"){
            return Ok(None);
        }
        let (at,words)=crate::script::lambda_code(dc,gate)?;
        if words.len()!=73 || words.iter().flat_map(|v|v.to_be_bytes()).fold(0xcbf29ce484222325u64,|h,v|
            (h^u64::from(v)).wrapping_mul(0x100000001b3))!=0xfd359113ca7d0a41
        {return Ok(None);}
        for (index,id) in [(0,"task-active?"),(1,"temple-0"),(2,"break-entrance"),(3,"igc-signal-raised?"),
            (5,"get-spawner-position"),(7,"player-facing-position?"),(9,"display-button-hud"),(10,"*hud-triangle*"),
            (11,"pad-button-pressed?"),(12,"igc-lock-region-exit"),(13,"igc-signal")]
        {
            if dc.mem.u32(at+4*index)?!=sid(id){return Ok(None);}
        }
        if dc.mem.cstr(dc.mem.u32(at+16)?)?!=BTN
            || dc.mem.cstr(dc.mem.u32(at+24)?)?!=PUSH_POS || dc.mem.f32(at+32)?!=179.
        {return Ok(None);}
        let mut rows=[0;26];
        for ((spec,row),out) in STATUE_ROWS.iter().zip(&stock.rows).zip(&mut rows){
            let Some(found)=spec.validate(dc,row)? else{return Ok(None)};
            *out=found;
        }
        Ok(Some(Self{rows,gate,push_position:sid(PUSH_POS),heading_degrees:179.,hud:sid("*hud-triangle*")}))
    }
}

pub(crate) const CRUMBLE_CAMERA_NAME:&str="cam_crumble-block-1";
const CRUMBLE_CUE:u32=sid("crumble-block");
const CRUMBLE_CAMERA_ROWS:[Row;7]=[
    Row("camera",0x198d8ea3dfe96ca3,"camera-enable",&[Text(CRUMBLE_CAMERA_NAME),Text("fixed"),Bits(2f32.to_bits())]),
    Row("camera",ONE_TEXT,"igc-wait-for",&[Text("exited-region")]),
    Row("camera",ONE_TEXT,"camera-disable",&[Text(CRUMBLE_CAMERA_NAME)]),
    Row("camera",ATOM,"igc-deactivate",&[Symbol("crumble-block")]),
    Row("camera2",ONE_TEXT,"igc-wait-for",&[Text("block-in-place")]),
    Row("camera2",ONE_TEXT,"camera-disable",&[Text(CRUMBLE_CAMERA_NAME)]),
    Row("camera2",ATOM,"igc-deactivate",&[Symbol("crumble-block")]),
];

pub(crate) struct CrumbleCameraSource{
    pub(crate) enable:u32,
    pub(crate) exit:u32,
    pub(crate) overflow:u32,
}

impl CrumbleCameraSource{
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple-2")).filter(|_|dc.uc1) else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let Some(stock)=catalog.get(CRUMBLE_CUE) else{return Ok(None)};
        if stock.name!="crumble-block" || stock.scene!="temple-0" || stock.flags!=2
            || !stock.tracks.iter().map(|t|t.id).eq(["camera","camera2"].map(sid))
            || stock.rows.len()!=CRUMBLE_CAMERA_ROWS.len()
        {return Ok(None);}
        let mut rows=[0;7];
        for ((spec,row),out) in CRUMBLE_CAMERA_ROWS.iter().zip(&stock.rows).zip(&mut rows){
            let Some(found)=spec.validate(dc,row)? else{return Ok(None)};
            *out=found;
        }
        Ok(Some(Self{enable:rows[0],exit:rows[2],overflow:rows[5]}))
    }
}

pub(crate) const RUBBLE_WALK_CUE:&str="temple-0-rubble-inspect-1";
const RUBBLE_WALK_LINE:u32=sid("vox-AMZ02_SUL_01");
const RUBBLE_WALK_PREFIX:[Row;7]=[
    Row(S,0xf7b1fe914dd922a6,"task-active?",&[Symbol("temple-0"),Symbol("break-entrance"),
        Symbol("igc-deactivate"),Symbol(RUBBLE_WALK_CUE)]),
    Row(S,ONE_TEXT,"igc-bind",&[Text(S)]),
    Row(A,VOICE,"igc-say",&[Text(S),Text("vox-AMZ02_SUL_01")]),
    Row(S,0x55d49cb6393ccf90,"look-at",&[Text(S),Symbol("get-spawner-locator"),Text("position-21")]),
    Row(S,0x8278503d0c97cb3b,"igc-npc-move-to",&[Symbol("get-spawner-locator"),Text("igc-sullivan-pos-4")]),
    Row(S,ONE_TEXT,"igc-signal",&[Text("done-walking")]),
    Row(S,FLOAT,"igc-wait",&[Bits(2f32.to_bits())]),
];

const RUBBLE_DIALOGUE: [(&str, &str); 3] = [
    (S, "vox-AMZ03_SUL_01"),
    (P, "vox-AMZ03_DRK_01"),
    (S, "vox-AMZ03_SUL_02"),
];

const RUBBLE_AUDIO: [Row; 7] = [
    Row(A, ONE_TEXT, "igc-wait-for", &[Text("done-walking")]),
    Row(A, FLOAT, "igc-wait", &[Bits(5f32.to_bits())]),
    Row(A, VOICE, "igc-say", &[Text(S), Text(RUBBLE_DIALOGUE[0].1)]),
    Row(A, FLOAT, "igc-wait", &[Bits(0.2f32.to_bits())]),
    Row(A, VOICE, "igc-say", &[Text(P), Text(RUBBLE_DIALOGUE[1].1)]),
    Row(A, VOICE, "igc-say", &[Text(S), Text(RUBBLE_DIALOGUE[2].1)]),
    Row(A, ONE_TEXT, "igc-signal", &[Text("audio-done")]),
];

#[derive(Clone, Copy)]
pub(crate) struct RubbleAudio {
    pub(crate) delay: [f32; 3],
    pub(crate) lines: [(u32, u32); 3],
}

pub(crate) struct RubbleWalkSource {
    pub(crate) look:u32,
    pub(crate) goal:u32,
    pub(crate) line:u32,
    pub(crate) audio: Option<RubbleAudio>,
    pub(crate) patrol: Option<RubblePatrol>,
}

const RUBBLE_PATROL: [Row;11]=[
    Row(S,ONE_TEXT,"igc-signal",&[Text("start-partrol-1")]),
    Row(S,ATOM,"igc-npc-patrol",&[Symbol("sully-inspect-patrol-1")]),
    Row(S,FLOAT,"igc-wait",&[Bits(0x40800000)]),
    Row(S,ATOM,"igc-npc-patrol",&[Symbol("sully-inspect-patrol-1")]),
    Row(S,FLOAT,"igc-wait",&[Bits(2f32.to_bits())]),
    Row(S,0x55d49cb6393ccf90,"look-at",&[Text(S),Symbol("get-spawner-locator"),Text("igc-sullivan-look-pos-2")]),
    Row(S,FLOAT,"igc-wait",&[Bits(3f32.to_bits())]),
    Row(S,0x55d49cb6393ccf90,"look-at",&[Text(S),Symbol("get-spawner-locator"),Text("igc-sullivan-look-pos-3")]),
    Row(S,ATOM,"igc-npc-patrol",&[Symbol("sully-inspect-patrol-3")]),
    Row(S,FLOAT,"igc-wait",&[Bits(3f32.to_bits())]),
    Row(S,ONE_TEXT,"igc-jump",&[Text("init-inspect")]),
];

pub(crate) struct RubblePatrol {
    pub(crate) routes:[crate::uc1_amazon_patrol::Route;2],
    pub(crate) look:[u32;2],
    pub(crate) sleep:[f32;5],
}

impl RubblePatrol {
    fn read(dc:&Dc,stock:&IgcDefinition,pre_wait:u32)->Result<Option<Self>>{
        let init=&stock.rows[7];
        if init.track.id!=sid(S) || !init.declared_locally
            || !matches!(&init.kind,IgcRowKind::Label(label) if label.text=="init-inspect")
            || Row("ctrl",ONE_TEXT,"igc-wait-for",&[Text("start-patrol-1")])
                .validate(dc,&stock.rows[27])?.is_none()
        {return Ok(None)}
        let mut rows=[0;11];
        for ((spec,row),out) in RUBBLE_PATROL.iter().zip(&stock.rows[8..19]).zip(&mut rows) {
            let Some(found)=spec.validate(dc,row)? else{return Ok(None)};
            *out=found;
        }
        let Some(routes)=crate::uc1_amazon_patrol::routes(dc)? else{return Ok(None)};
        let mut sleep=[0.;5];
        for (out,row) in sleep.iter_mut().zip([pre_wait,rows[2],rows[4],rows[6],rows[9]]) {
            let (at,_)=crate::script::lambda_code(dc,row)?;
            *out=dc.mem.f32(at+4)?;
        }
        Ok(Some(Self{routes,look:[rows[5],rows[7]],sleep}))
    }
}

impl RubbleWalkSource {
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1) else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let Some(stock)=catalog.get(sid(RUBBLE_WALK_CUE)) else{return Ok(None)};
        if stock.scene!="temple" || stock.flags!=2 || stock.rows.len()!=31
            || !stock.tracks.iter().map(|t|t.id).eq([S,A,"ctrl"].map(sid))
        {return Ok(None);}
        let mut rows=[0;RUBBLE_WALK_PREFIX.len()];
        for ((reference,row),receiver) in RUBBLE_WALK_PREFIX.iter().zip(&stock.rows).zip(&mut rows){
            let Some(source)=reference.validate(dc,row)? else{return Ok(None)};
            *receiver=source;
        }
        let mut audio = Some(RubbleAudio {
            delay: [0.; 3],
            lines: RUBBLE_DIALOGUE.map(|(actor,line)| (sid(actor),sid(line))),
        });
        for (i, (reference, row)) in RUBBLE_AUDIO.iter().zip(&stock.rows[19..26]).enumerate() {
            let Some(source) = reference.validate(dc,row)? else { audio=None; break };
            if let Some(line) = [1,3].iter().position(|&index| index==i) {
                let (at,_) = crate::script::lambda_code(dc,source)?;
                audio.as_mut().unwrap().delay[line]=dc.mem.f32(at+4)?;
            }
        }
        Ok(Some(Self{look:rows[3],goal:sid("igc-sullivan-pos-4"),line:RUBBLE_WALK_LINE,audio,patrol:RubblePatrol::read(dc,stock,rows[6])?}))
    }
}

pub(crate) const RUBBLE_LOOKOUT:&str="temple-0-rubble-lookout";
const LOOKOUT_LINE:&str="vox-AMZ06_SUL_02";
const LOOKOUT_REPLY:&str="vox-AMZ06_DRK_01";

pub(crate) struct RubbleLookout {
    pub(crate) look:u32,
    pub(crate) destination:u32,
    pub(crate) sullivan:u32,
    pub(crate) drake:u32,
}

impl RubbleLookout {
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        const ROWS:[Row;8]=[
            Row(S,0xf7b1fe914dd922a6,"task-active?",&[Symbol("temple-0"),Symbol("break-entrance"),
                Symbol("igc-deactivate"),Symbol(RUBBLE_LOOKOUT)]),
            Row(S,ONE_TEXT,"igc-bind",&[Text(S)]),
            Row(S,LOOK,"look-at-object",&[Text(S),Text(P),Text("targHead")]),
            Row(S,0x8278503d0c97cb3b,"igc-npc-move-to",&[Symbol("get-spawner-locator"),Text("igc-sullivan-pos-1")]),
            Row(S,VOICE,"igc-say",&[Text(S),Text(LOOKOUT_LINE)]),
            Row(S,ONE_TEXT,"igc-signal",&[Text("done-line")]),
            Row(A,ONE_TEXT,"igc-wait-for",&[Text("done-line")]),
            Row(A,VOICE,"igc-say",&[Text(P),Text(LOOKOUT_REPLY)]),
        ];
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1) else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let Some(stock)=catalog.get(sid(RUBBLE_LOOKOUT)) else{return Ok(None)};
        if stock.scene!="temple" || stock.flags!=2 || stock.rows.len()!=14
            || !stock.tracks.iter().map(|t|t.id).eq([S,"control",A].map(sid))
        {return Ok(None);}
        for (row,name) in stock.rows[..3].iter().zip([RUBBLE_WALK_CUE,
            "temple-0-rubble-inspect-1-b","temple-0-rubble-inspect-2"])
        {
            if row.declared_locally || row.track.id!=sid("igc-deactivate"){return Ok(None)}
            let IgcRowKind::Script(lambda)=row.kind else{return Ok(None)};
            let (args,code)=crate::script::lambda_code(dc,lambda)?;
            if code.into_iter().flat_map(|v|v.to_be_bytes()).fold(0xcbf29ce484222325u64,|h,v|
                (h^u64::from(v)).wrapping_mul(0x100000001b3))!=0x82b4e0f96880b105
                || dc.mem.u32(args)?!=sid(name){return Ok(None)}
        }
        let mut rows=[0;8];
        for ((spec,row),out) in ROWS.iter().zip(&stock.rows[3..11]).zip(&mut rows){
            let Some(found)=spec.validate(dc,row)? else{return Ok(None)};
            *out=found;
        }
        Ok(Some(Self{look:rows[2],destination:sid("igc-sullivan-pos-1"),
            sullivan:sid(LOOKOUT_LINE),drake:sid(LOOKOUT_REPLY)}))
    }
}

pub(crate) const GOOD_WORK:u32=sid("temple-sullivan-good-work");
pub(crate) const GOOD_WORK_LINE:u32=sid("vox-AMZ10_SUL_01");
const GOOD_WORK_ROWS:[Row;7]=[
    Row(S,ONE_TEXT,"igc-bind",&[Text(S)]),
    Row(S,0x8278503d0c97cb3b,"igc-npc-move-to",&[
        Symbol("get-spawner-locator"),Text("position-18")]),
    Row(S,ONE_TEXT,"igc-signal",&[Text("done-walking")]),
    Row(S,ONE_TEXT,"igc-wait-for",&[Text("audio-done")]),
    Row(A,FLOAT,"igc-wait",&[Bits(2f32.to_bits())]),
    Row(A,VOICE,"igc-say",&[Text(S),Text("vox-AMZ10_SUL_01")]),
    Row(A,ONE_TEXT,"igc-signal",&[Text("audio-done")]),
];

pub(crate) struct GoodWorkSource{
    pub(crate) rows:[u32;7],
    pub(crate) destination:u32,
    pub(crate) audio:(f32,u32),
}

impl GoodWorkSource {
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1) else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let Some(stock)=catalog.get(GOOD_WORK) else{return Ok(None)};
        if stock.name!="temple-sullivan-good-work" || stock.scene!="temple" || stock.flags!=2
            || !stock.tracks.iter().map(|t|t.id).eq([A,S].map(sid))
            || stock.rows.len()!=GOOD_WORK_ROWS.len()
        {return Ok(None);}
        let mut rows=[0;7];
        for ((spec,row),out) in GOOD_WORK_ROWS.iter().zip(&stock.rows).zip(&mut rows){
            let Some(found)=spec.validate(dc,row)? else{return Ok(None)};
            *out=found;
        }
        let (wait,_)=crate::script::lambda_code(dc,rows[4])?;
        let (voice,_)=crate::script::lambda_code(dc,rows[5])?;
        let line=sid(&dc.mem.cstr(dc.mem.u32(voice+8)?)?);
        Ok(Some(Self{rows,destination:sid("position-18"),audio:(dc.mem.f32(wait+4)?,line)}))
    }
}

#[test]
#[ignore="reads the original Temple 0B statue IGC and gate"]
fn uc1_amazon_statue_attests_stock_contact_action_and_six_tracks()->Result<()>{
    use anyhow::Context;
    let root=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc=Dc::default();
    dc.load(sid("igc-temple"),&std::fs::read(root.join("dc1/igc-temple.bin"))?)?;
    let source=StatueSource::read(&dc)?.context("stock statue rows and cue-update gate")?;
    assert_ne!(source.rows[10],source.gate);
    assert_eq!(source.push_position,sid("temple-entrance-expose-push-pos-1"));
    let child=GoodWorkSource::read(&dc)?.context("stock independent Sullivan cue")?;
    assert_eq!(child.destination,sid("position-18"));
    assert_eq!(child.rows.len(),7);
    assert_eq!(GOOD_WORK_LINE,sid("vox-AMZ10_SUL_01"));
    assert_eq!(source.heading_degrees,179.);
    assert_eq!(source.hud,sid("*hud-triangle*"));
    Ok(())
}

use crate::ss::{Animate, Runtime, TaskIncarnation, World};
use crate::vox::SpeechReceipt;

const TRACKS: [&[usize]; 3] = [
    &[
        11, 13, 14, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33,
    ],
    &[0, 1, 2, 3, 4, 5, 6, 9, 15, 16, 17, 18, 34, 35, 36],
    &[7, 8, 10, 12],
];

enum Wait {
    Motion(u32, u64),
    Clock(f64, f32),
    Voice(SpeechReceipt),
}
impl Wait {
    fn ready(&self, world: &dyn World) -> bool {
        match self {
            Self::Motion(owner, token) => world.uc1_amazon_motion_finished(*owner, *token),
            Self::Voice(voice) => voice.done(world.now(), world.now()),
            Self::Clock(at, 0.) => world.now() > *at,
            Self::Clock(at, dt) => crate::uc1_encounter::igc_wait_elapsed(*at, world.now(), *dt),
        }
    }
}
#[derive(Default)]
struct Track {
    next: usize,
    wait: Option<Wait>,
    last_done: Option<usize>,
}
pub(crate) struct Active {
    pub(crate) owner: TaskIncarnation,
    pub(crate) at: (usize, usize),
    script: Script,
    tracks: [Track; 3],
    actors: Option<[u64; 2]>,
    signaled: bool,
    start_child: bool,
    pub(crate) blocked: Option<usize>,
}
pub(crate) enum Poll {
    Running,
    Stale,
    Retired(Option<[(u32, u32); 6]>),
}
impl Active {
    pub(crate) fn new(owner: TaskIncarnation, at: (usize, usize), script: Script) -> Self {
        Self {
            owner,
            at,
            script,
            tracks: Default::default(),
            actors: None,
            signaled: false,
            start_child: false,
            blocked: None,
        }
    }

    pub(crate) fn rows(&self) -> [Option<usize>; 3] {
        self.tracks.each_ref().map(|t| t.last_done)
    }

    pub(crate) fn tick(&mut self, rt: &mut Runtime, world: &mut dyn World) -> Result<Poll> {
        let ready = world.level_spawn_player_ready() && world.object_spawned(SULLIVAN);
        let stamps = [
            world.binding_generation(PLAYER),
            world.binding_generation(SULLIVAN),
        ];
        if self
            .actors
            .is_some_and(|previous| previous != stamps || !ready)
        {
            return Ok(Poll::Stale);
        }
        if !ready || world.spawner_locator(LOCATOR).is_none() {
            return Ok(Poll::Running);
        }
        self.actors = Some(stamps);
        self.blocked = None;
        for (ti, indices) in TRACKS.iter().enumerate() {
            let track = &mut self.tracks[ti];
            if track.wait.as_ref().is_some_and(|w| !w.ready(world)) {
                continue;
            }
            track.wait = None;
            while let Some(&row) = indices.get(track.next) {
                let wait = match row {
                    // Exact scoped actor stamps carry the director-local
                    // binding. -1 does not activate a named spawner;
                    // the first actual camera request is row 15.
                    0 | 1 | 2 | 7 | 10 => None,
                    3 | 4 | 5 | 6 | 12 | 15 | 17 | 18 | 19 | 20 | 24 | 25 | 28 | 29 | 31 | 32
                    | 36 => {
                        rt.run_lambda(world, self.script.rows[row], &[])?;
                        None
                    }
                    8 | 9 => {
                        let (name, clip) = if row == 8 {
                            (SULLIVAN, sid("sullivan-temple-0a-level-intro"))
                        } else {
                            (PLAYER, sid("hero-temple-0a-level-intro"))
                        };
                        let Some((pose, _)) = world.spawner_locator(LOCATOR) else {
                            self.blocked = Some(row);
                            break;
                        };
                        if !world.animate(
                            name,
                            clip,
                            &Animate {
                                rate: Some(1.),
                                blend_in: Some(0.),
                                locator: Some(pose),
                                ..Default::default()
                            },
                        ) {
                            self.blocked = Some(row);
                            break;
                        }
                        let (actor, serial) = world.animation_wait_receipt(name);
                        if serial == 0 {
                            self.blocked = Some(row);
                            break;
                        }
                        Some(Wait::Motion(actor, serial))
                    }
                    // EBOOT 0x4e0800 uses constant 0x3d088889,
                    // enqueuing f32(210)*(1/30) on the local track.
                    11 => Some(Wait::Clock(world.now(), 210. * f32::from_bits(0x3d088889))),
                    14 | 23 | 27 => Some(Wait::Clock(world.now(), 0.)),
                    16 => Some(Wait::Clock(world.now(), 2.)),
                    13 | 22 | 26 | 30 => {
                        let i = match row {
                            13 => 0,
                            22 => 1,
                            26 => 2,
                            _ => 3,
                        };
                        let (speaker, id) = self.script.main_voices[i];
                        if !world.object_spawned(speaker) {
                            self.blocked = Some(row);
                            break;
                        }
                        // 0x4de450 binds @~done only when the original
                        // voice native returned a running audio process.
                        world.start_uc1_igc_speech(speaker, id).map(Wait::Voice)
                    }
                    21 => {
                        // This is a separate NPC layered animation, not
                        // a request to replace the main performance.
                        if !world.uc1_amazon_head_nod() {
                            self.blocked = Some(row);
                            break;
                        }
                        None
                    }
                    33 => {
                        self.signaled = true;
                        None
                    }
                    34 => {
                        if !self.signaled {
                            break;
                        }
                        None
                    }
                    35 => {
                        self.start_child = true;
                        None
                    }
                    _ => unreachable!("attested Amazon row"),
                };
                track.last_done = Some(row);
                track.next += 1;
                if let Some(wait) = wait {
                    track.wait = Some(wait);
                    break;
                }
            }
        }
        if self
            .tracks
            .iter()
            .zip(TRACKS)
            .all(|(t, source)| t.next == source.len() && t.wait.is_none())
        {
            return Ok(Poll::Retired(
                self.start_child.then_some(self.script.child_voices),
            ));
        }
        Ok(Poll::Running)
    }
}

pub(crate) const FLASHLIGHT_LINE_CUE:&str="temple-sullivan-flashlight";
pub(crate) const FLASHLIGHT_LINE:&str="vox-AMZ10_SUL_03";

/// A distinct two-row dialogue that self-deactivates unless Temple Found
/// is still Running. It does not turn either flashlight on or off.
pub(crate) fn flashlight_line(dc:&Dc)->Result<Option<u32>>{
    let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1) else{return Ok(None)};
    let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
    let Some(stock)=catalog.get(sid(FLASHLIGHT_LINE_CUE)) else{return Ok(None)};
    if stock.scene!="temple" || stock.flags!=2 || stock.rows.len()!=2
        || !stock.tracks.iter().map(|t|t.id).eq([sid(A)])
    {return Ok(None);}
    for (spec,row) in [
        Row(A,0xf7b1fe914dd922a6,"task-active?",&[Symbol("temple-0"),Symbol("temple-found"),
            Symbol("igc-deactivate"),Symbol(FLASHLIGHT_LINE_CUE)]),
        Row(A,VOICE,"igc-say",&[Text(S),Text(FLASHLIGHT_LINE)]),
    ].iter().zip(&stock.rows){
        if spec.validate(dc,row)?.is_none(){return Ok(None)}
    }
    Ok(Some(sid(FLASHLIGHT_LINE)))
}

pub(crate) const FIRST_DOOR_CUE:&str="temple-door-1";
pub(crate) const SULLIVAN_DOOR_CUE:&str="temple-door-sullivan-1";

/// The first door's two original cue owners do not share an 'open'
/// latch. In Sullivan's cue it is raised only by his completed movement
/// order, independently from the player-controlled action branch.
#[derive(Clone,Copy)]
pub(crate) struct FirstDoorSource {
    pub(crate) prepare_sullivan:u32,
    pub(crate) sullivan_start_mark:u32,
    pub(crate) sullivan_chain_goal:u32,
    pub(crate) physical_open:[u32;3],
    pub(crate) input_driver:u32,
    pub(crate) drop_driver:u32,
    pub(crate) physical_close:[u32;3],
    pub(crate) player_open_sound:u32,
    pub(crate) sullivan_look:u32,
    pub(crate) sullivan_open:u32,
    pub(crate) sullivan_motions:[u32;4],
    pub(crate) wants_chain_line:u32,
    pub(crate) choose_sullivan:u32,
}

pub(crate) const FIRST_DOOR_WANTS_VOICE:&str="vox-TMP10_SUL_01";
impl FirstDoorSource {
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1) else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let (Some(player),Some(sully))=(catalog.get(sid(FIRST_DOOR_CUE)),catalog.get(sid(SULLIVAN_DOOR_CUE)))
            else{return Ok(None)};
        let Some(drop)=catalog.get(sid("temple-door-1drop")) else{return Ok(None)};
        let (Some(input_driver),Some(drop_driver))=(player.gate_update,drop.gate_update) else{return Ok(None)};
        if player.scene!="temple" || sully.scene!="temple" || drop.scene!="temple"
            || player.flags!=1 || sully.flags!=1 || drop.flags!=1
            || player.rows.len()!=27 || sully.rows.len()!=90 || drop.rows.len()!=14
            || !player.tracks.iter().map(|t|t.id).eq([S,"door","chain",P,"drop","aud-door","rumble"].map(sid))
            || !sully.tracks.iter().map(|t|t.id).eq(["door","chain",S,"aud-chain","aud1-door","aud2-door","aud-ctrl","lamp-ctrl",P,A].map(sid))
        {return Ok(None)}
        for ((index,track),cue) in [(7,"door"),(8,"chain"),(9,P),(10,"aud-door"),(11,"rumble"),(23,"drop")]
            .into_iter().map(|r|(r,player)).chain([(0,"door"),(1,"chain"),(2,"aud1-door")].into_iter().map(|r|(r,sully))){
            if Row(track,ONE_TEXT,"igc-wait-for",&[Text("open")]).validate(dc,&cue.rows[index])?.is_none(){return Ok(None)}
        }
        const PREPARE: &[Operand] = &[
            Symbol("temple-1"),Symbol("temple-intro-post"),Symbol("task-complete!"),Symbol("igc-play-animation"),
            Text(S),Text("bindpose-anim"),Bits(1f32.to_bits()),Bits(0),Symbol("get-spawner-locator"),Text("igc-sullivan-pos-22"),
        ];
        let Some(prepare_sullivan)=Row(S,0x9c1819601d54c248,"task-complete?",PREPARE)
            .validate(dc,&player.rows[4])? else{return Ok(None)};
        let Some(wants)=catalog.get(sid("temple-sullivan-wants-chain"))
            .filter(|cue|cue.scene=="temple" && cue.rows.len()==1) else{return Ok(None)};
        if Row(A,VOICE,"igc-say",&[Text(S),Text(FIRST_DOOR_WANTS_VOICE)])
            .validate(dc,&wants.rows[0])?.is_none() {
            return Ok(None)
        }
        let Some(sullivan_look)=Row(S,0x55d49cb6393ccf90,"look-at",&[
            Text(S),Symbol("get-spawner-locator"),Text("pos-door-chain-1"),
        ]).validate(dc,&sully.rows[7])? else{return Ok(None)};
        let Some(sullivan_open)=Row(S,ONE_TEXT,"igc-signal",&[Text("open")])
            .validate(dc,&sully.rows[9])? else{return Ok(None)};
        for (i,spec) in [
            (5,Row(S,ONE_TEXT,"igc-wait-for",&[Text("sully-open-door")])),
            (8,Row(S,0x6e5bf5c6390b9948,"igc-npc-move-to",&[Symbol("get-spawner-locator"),Text("position-71")])),
        ] {
            if spec.validate(dc,&sully.rows[i])?.is_none(){return Ok(None)}
        }
        let mut sullivan_motions=[0;4];
        for (index,spec) in [
            (19,Row("door",FLOAT,"igc-wait",&[Bits(0x3f800000)])),
            (21,Row("chain",FLOAT,"igc-wait",&[Bits(0x3dcccccd)])),
        ]{
            if spec.validate(dc,&sully.rows[index])?.is_none(){return Ok(None)}
        }
        for ((index,spec),out) in [
            (20,Row("door",0x73817c33f1e7605d,"igc-play-animation",&[
                Text(FIRST_DOOR_CUE),Text("temple-door-open"),Bits(0x3f800000),Bits(0x3ecccccd)])),
            (22,Row("chain",0x73817c33f1e7605d,"igc-play-animation",&[
                Text("temple-door-chain-1"),Text("chain-temple-chain-open"),Bits(0x3f800000),Bits(0x3ecccccd)])),
            (23,Row(S,0xe98e5c9f3fa0dcb8,"igc-play-animation",&[
                Text(S),Text("sullivan-temple-chain-open"),Bits(0x3f800000),Bits(0x3f000000),
                Symbol("get-ap-ref-locator"),Text("temple-door-chain-1"),Text("chain-temple-chain-open")])),
            (27,Row(S,0x7fb896a934fc1221,"play-animation",&[
                Text(S),Text("sullivan-temple-chain-idlever02"),Bits(0x3f800000),Bits(0x3ecccccd),
                Symbol("get-ap-ref-locator"),Text("temple-door-chain-1")])),
        ].into_iter().zip(&mut sullivan_motions){
            let Some(row)=spec.validate(dc,&sully.rows[index])? else{return Ok(None)};
            *out=row;
        }
        for (index,track) in [S,"door","chain","aud-chain","aud2-door",P].into_iter().enumerate(){
            if Row(track,ONE_TEXT,"igc-wait-for",&[Text("cart-in-position")])
                .validate(dc,&sully.rows[30+index])?.is_none(){return Ok(None)}
        }
        const DOOR: &[Operand] = &[Text(FIRST_DOOR_CUE), Text("temple-door-open"), Bits(1f32.to_bits()), Bits(0)];
        const CHAIN: &[Operand] = &[Text("temple-door-chain-1"), Text("chain-temple-chain-open"), Bits(1f32.to_bits()), Bits(0)];
        const HERO: &[Operand] = &[Text(P), Text("hero-temple-chain-open"), Bits(1f32.to_bits()), Bits(0.3f32.to_bits()),
            Symbol("get-ap-ref-locator"), Text("temple-door-chain-1"), Text("chain-temple-chain-open")];
        let mut physical_open=[0;3];
        for ((i,spec),out) in [
            (17,Row("door",0x73817c33f1e7605d,"igc-play-animation",DOOR)),
            (19,Row("chain",0xc181d1937d167859,"igc-play-animation",CHAIN)),
            (20,Row(P,0x2ce12f64f0a5f124,"igc-play-animation",HERO)),
        ].into_iter().zip(&mut physical_open){
            let Some(row)=spec.validate(dc,&player.rows[i])? else{return Ok(None)};
            *out=row;
        }
        let Some(player_open_sound)=Row("aud-door",0xee653ce10e651479,"igc-play-sound-at-joint",&[
            Text("door-slide-open"),Text(FIRST_DOOR_CUE),Text("root"),Bits(0xc0000000),
        ]).validate(dc,&player.rows[21])? else{return Ok(None)};
        const CLOSE_DOOR: &[Operand]=&[Text(FIRST_DOOR_CUE),Text("temple-door-close"),Bits(6f32.to_bits()),Bits(0)];
        const CLOSE_CHAIN: &[Operand]=&[Text("temple-door-chain-1"),Text("chain-temple-chain-close"),Bits(6f32.to_bits()),Bits(0)];
        const CLOSE_PLAYER: &[Operand]=&[Text(P),Text("hero-temple-chain-close"),Bits(1f32.to_bits()),Bits(0.2f32.to_bits()),
            Symbol("get-ap-ref-locator"),Text("temple-door-chain-1"),Text("chain-temple-chain-close")];
        let mut physical_close=[0;3];
        for ((i,spec),out) in [
            (4,Row("door",0x98ff96bd4f257841,"igc-play-animation-from",CLOSE_DOOR)),
            (6,Row("chain",0x98ff96bd4f257841,"igc-play-animation-from",CLOSE_CHAIN)),
            (7,Row(P,0xe98e5c9f3fa0dcb8,"igc-play-animation",CLOSE_PLAYER)),
        ].into_iter().zip(&mut physical_close) {
            let Some(row)=spec.validate(dc,&drop.rows[i])? else{return Ok(None)};
            *out=row;
        }
        let Some(choose_sullivan)=Row(P,0x5db59d0d62ce97b3,"igc-signal-raised?",&[
            Text("ok-to-stop"),Symbol("igc-activate"),Symbol("temple-sullivan-wants-chain"),
            Symbol(SULLIVAN_DOOR_CUE),Symbol("player-in-region?"),Text("open-door-2"),Symbol(FIRST_DOOR_CUE),
        ]).validate(dc,&drop.rows[12])? else{return Ok(None)};
        Ok(Some(Self{prepare_sullivan,sullivan_start_mark:sid("igc-sullivan-pos-22"),
            sullivan_chain_goal:sid("position-71"),physical_open,physical_close,choose_sullivan,player_open_sound,
            sullivan_look,sullivan_open,sullivan_motions,wants_chain_line:sid(FIRST_DOOR_WANTS_VOICE),
            input_driver:input_driver.code,drop_driver:drop_driver.code}))
    }
}

pub(crate) const TEMPLE_BAT_CUE: &str = "temple-cower-from-bats";
pub(crate) const TEMPLE_BAT_HERO_MOTION: &str = "hero-gets-scared";
pub(crate) const TEMPLE_BAT_HERO_VOICE: &str = "vox-TMPdrk_whoa_l4";

/// 0x86d0 short circuits on the first *idle* bat. No model, no currently
/// loaded bat, or an already departed flock cannot start Drake's cower.
pub(crate) struct TempleBatCue {
    pub(crate) owners: [u32; 20],
    pub(crate) cower_row: u32,
}

impl TempleBatCue {
    pub(crate) fn read(dc: &Dc) -> Result<Option<Self>> {
        let Some(module) = dc.module(sid("igc-temple")).filter(|_| dc.uc1) else { return Ok(None) };
        let catalog = crate::uc1_encounter::IgcCatalog::read(module, dc)?;
        let Some(cue) = catalog.get(sid(TEMPLE_BAT_CUE)) else { return Ok(None) };
        if cue.scene != "temple" || cue.rows.len() != 32
            || !cue.tracks.iter().map(|t| t.id).eq([sid(P), sid(A)])
        {
            return Ok(None);
        }
        const TASK_GATE: &[Operand] = &[Symbol("temple-0"), Symbol("temple-found"),
            Symbol("igc-deactivate"), Symbol(TEMPLE_BAT_CUE)];
        const COWER_WAIT: &[Operand] = &[Bits(0.5f32.to_bits())];
        const COWER_MOTION: &[Operand] = &[Text(P), Text(TEMPLE_BAT_HERO_MOTION),
            Bits(0.8f32.to_bits()), Bits(0.2f32.to_bits())];
        for (i, spec) in [
            (0, Row(P, 0xf7b1fe914dd922a6, "task-active?", TASK_GATE)),
            (2, Row(P, ATOM, "set-walk-mode", &[Symbol("walk")])),
            (3, Row(P, ONE_TEXT, "igc-wait-for", &[Text("player-on-ground")])),
            (4, Row(P, VOICE, "send-event", &[Text("disable-all-controls"), Text(P)])),
            (5, Row(P, ATOM, "set-walk-mode", &[Symbol("run")])),
            (26, Row(P, FLOAT, "igc-wait", COWER_WAIT)),
            (27, Row(P, ONE_TEXT, "igc-signal", &[Text("cower")])),
            (29, Row(P, VOICE, "send-event", &[Text("enable-all-controls"), Text(P)])),
            (30, Row(A, ONE_TEXT, "igc-wait-for", &[Text("cower")])),
            (31, Row(A, VOICE, "igc-say", &[Text(P), Text(TEMPLE_BAT_HERO_VOICE)])),
        ] {
            if spec.validate(dc, &cue.rows[i])?.is_none() { return Ok(None); }
        }
        let Some(gate) = Row(P, 0x2eae651fe6eabdb9, "get-object-state", &[]).validate(dc, &cue.rows[1])?
            else { return Ok(None) };
        let (args, _) = crate::script::lambda_code(dc, gate)?;
        if dc.mem.u32(args + 8)? != sid("idle") || dc.mem.u32(args + 22 * 4)? != sid("igc-deactivate")
            || dc.mem.u32(args + 23 * 4)? != sid(TEMPLE_BAT_CUE)
        { return Ok(None); }
        let mut owners = [0; 20];
        for (i, owner) in owners.iter_mut().enumerate() {
            let Some(dispatch) = Row(P, VOICE, "send-event", &[Text("fly-away")]).validate(dc, &cue.rows[6 + i])?
                else { return Ok(None) };
            let (dispatch_args, _) = crate::script::lambda_code(dc, dispatch)?;
            let gate_at = args + 4 * (i as u32 + if i == 0 { 1 } else { 2 });
            let name = format!("bat-{}", i + 1);
            if dc.mem.cstr(dc.mem.u32(gate_at)?)? != name
                || dc.mem.cstr(dc.mem.u32(dispatch_args + 8)?)? != name
            { return Ok(None); }
            *owner = sid(&name);
        }
        let Some(cower_row) = Row(P, 0x73817c33f1e7605d, "igc-play-animation", COWER_MOTION)
            .validate(dc, &cue.rows[28])? else { return Ok(None) };
        Ok(Some(Self { owners, cower_row }))
    }
}

/// Following the first-door cue's physical cart receipt, the stock rows
/// fan out to separate actor, cart, door and audio tracks. Keeping a
/// separate proof makes an unsupported late cue unable to change the
/// verified opening/handoff portion.
#[derive(Clone,Copy)]
pub(crate) struct FirstDoorCartTail {
    pub(crate) clamp_input:u32,
    pub(crate) walk_mode:u32,
    pub(crate) tracks:[u32;3],
    pub(crate) sfx:[u32;2],
    pub(crate) start_crush:[u32;2],
    pub(crate) jump:u32,
    pub(crate) release_input:u32,
    pub(crate) run_mode:u32,
}

pub(crate) const SULLIVAN_CART_LINE:&str="vox-TMP01_SUL_01_A";
pub(crate) const DRAKE_CART_LET_GO_LINE:&str="vox-TMP11_DRK_03";
pub(crate) const DRAKE_CART_CRUSH_LINE:&str="vox-TMP11_DRK_04";
pub(crate) const CART_CRUSH_DELAY:f32=f32::from_bits(0x3f2a7efa);

impl FirstDoorCartTail {
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1)else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let Some(cue)=catalog.get(sid(SULLIVAN_DOOR_CUE))else{return Ok(None)};
        if cue.scene!="temple" || cue.rows.len()!=90 || cue.flags!=1{return Ok(None)}
        let check=|i, row:Row|row.validate(dc,&cue.rows[i]);
        for (idx,track) in [(30,S),(31,"door"),(32,"chain"),(33,"aud-chain"),(34,"aud2-door"),(35,P),(59,"aud-ctrl")]{
            if check(idx,Row(track,ONE_TEXT,"igc-wait-for",&[Text("cart-in-position")]))?.is_none(){return Ok(None)}
        }
        for (idx,track) in [(41,"door"),(42,"chain"),(43,S),(44,"aud-chain"),(45,"aud2-door"),(60,"aud-ctrl")]{
            if check(idx,Row(track,ONE_TEXT,"igc-wait-for",&[Text("let-go")]))?.is_none(){return Ok(None)}
        }
        for (idx,row) in [
            (28,Row(S,FLOAT,"igc-wait",&[Bits(0x3f800000)])),
            (29,Row(S,VOICE,"igc-say",&[Text(S),Text(SULLIVAN_CART_LINE)])),
            (36,Row(P,ONE_TEXT,"igc-abort-track",&[Text(A)])),
            (39,Row(P,VOICE,"igc-say",&[Text(P),Text(DRAKE_CART_LET_GO_LINE)])),
            (40,Row(P,ONE_TEXT,"igc-signal",&[Text("let-go")])),
            (49,Row(P,FLOAT,"igc-wait",&[Bits(0x40000000)])),
            (50,Row(P,VOICE,"igc-say",&[Text(P),Text(DRAKE_CART_CRUSH_LINE)])),
            (51,Row(P,ONE_TEXT,"igc-wait-for",&[Text("cart-crushed")])),
            (53,Row("door",ONE_TEXT,"igc-signal",&[Text("door-down")])),
            (54,Row(P,ONE_TEXT,"igc-wait-for",&[Text("door-down")])),
            (61,Row("aud-ctrl",FLOAT,"igc-wait",&[Bits(0x3f2a7efa)])),
            (64,Row("aud-ctrl",ONE_TEXT,"igc-abort-track",&[Text("aud-chain")])),
            (65,Row("aud-ctrl",ONE_TEXT,"igc-abort-track",&[Text("aud2-door")])),
        ] {
            if check(idx,row)?.is_none(){return Ok(None)}
        }
        let [mut clamp_input,mut walk_mode,mut door,mut chain,mut sullivan,mut sfx_chain,mut sfx_door,
            mut crush_cart,mut crush_actor,mut jump,mut release_input,mut run_mode]=[0;12];
        for ((i,row),out) in [
            (37,Row(P,VOICE,"send-event",&[Text("disable-left-stick"),Text(P)])),
            (38,Row(P,ATOM,"set-walk-mode",&[Symbol("walk")])),
            (46,Row("door",0xc181d1937d167859,"igc-play-animation",&[
                Text(FIRST_DOOR_CUE),Text("temple-door-close-part2"),Bits(0x3f800000),Bits(0)])),
            (47,Row("chain",0xc181d1937d167859,"igc-play-animation",&[
                Text("temple-door-chain-1"),Text("chain-temple-chain-close"),Bits(0x3f800000),Bits(0)])),
            (48,Row(S,0xe98e5c9f3fa0dcb8,"igc-play-animation",&[
                Text(S),Text("sullivan-temple-chain-close-part2"),Bits(0x3f800000),Bits(0x3e4ccccd),
                Symbol("get-ap-ref-locator"),Text("temple-door-chain-1"),Text("chain-temple-chain-open")])),
            (57,Row("aud-chain",0xee653ce10e651479,"igc-play-sound-at-joint",&[
                Text("t1-chain-door-d"),Text("temple-door-chain-1"),Text("root"),Bits(0xc0000000)])),
            (58,Row("aud2-door",0xee653ce10e651479,"igc-play-sound-at-joint",&[
                Text("door-slide-cls"),Text(FIRST_DOOR_CUE),Text("anim"),Bits(0xc0000000)])),
            (62,Row("aud-ctrl",0xa50a329f108c3a93,"send-event",&[
                Text("set-flag"),Text("temple-spanish-cart-2"),Text("on-crush"),Bits(0x1db7e10d)])),
            (63,Row("aud-ctrl",0xa50a329f108c3a93,"send-event",&[
                Text("set-flag"),Text("temple-spanish-cart-crushed-1"),Text("on-crush"),Bits(0x1db7e10d)])),
            (52,Row(P,0x73817c33f1e7605d,"igc-play-animation",&[
                Text(P),Text("hero-jump-off-cart"),Bits(0x3f800000),Bits(0x3e4ccccd)])),
            (55,Row(P,VOICE,"send-event",&[Text("enable-all-controls"),Text(P)])),
            (56,Row(P,ATOM,"set-walk-mode",&[Symbol("run")])),
        ].into_iter().zip([&mut clamp_input,&mut walk_mode,&mut door,&mut chain,&mut sullivan,
            &mut sfx_chain,&mut sfx_door,&mut crush_cart,&mut crush_actor,&mut jump,&mut release_input,&mut run_mode]){
            let Some(addr)=check(i,row)?else{return Ok(None)};
            *out=addr;
        }
        Ok(Some(Self {
            clamp_input,walk_mode,tracks:[door,chain,sullivan],sfx:[sfx_chain,sfx_door],
            start_crush:[crush_cart,crush_actor],jump,release_input,run_mode,
        }))
    }
}

pub(crate) const BRAZIER_JOURNAL_REGION:&str="brazier-journal-region-1";
pub(crate) const BRAZIER_JOURNAL_PROP:&str="drake-journal-brazier-1";
pub(crate) const BRAZIER_JOURNAL_HUD:u32=0xb2994803;
pub(crate) const SULLIVAN_CART_POST_LINES:[&str;2]=["vox-TMP11_SUL_03_alt1","vox-TMP11_SUL_04"];
pub(crate) const PLAYER_JOURNAL_LEAD_LINES:[&str;2]=["vox-TMP23_DRK_01","vox-TMP23_DRK_02"];
pub(crate) const PLAYER_JOURNAL_READING_LINE:&str="vox-TMP23_DRK_03";
pub(crate) const SULLIVAN_JOURNAL_READING_LINE:&str="vox-TMP02_SUL_01_A";

#[derive(Clone, Copy)]
pub(crate) struct TempleJournalSource {
    pub(crate) gates:[u32;2],
    pub(crate) offer:u32,
    pub(crate) companion_look:u32,
    pub(crate) activate:u32,
    pub(crate) locks:[u32;2],
    pub(crate) birth:u32,
    pub(crate) layers:[u32;3],
    pub(crate) camera:[u32;3],
    pub(crate) holster:u32,
    pub(crate) particle:[u32;3],
    pub(crate) retire:u32,
}

impl TempleJournalSource {
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1)else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let (Some(door),Some(book),Some(lead))=(catalog.get(sid(SULLIVAN_DOOR_CUE)),
            catalog.get(sid("journal-look-brazier")),catalog.get(sid("temple-looks-familiar")))else{return Ok(None)};
        let [Some(door_gate),Some(book_gate)]=[door.gate_update,book.gate_update]else{return Ok(None)};
        if door.rows.len()!=90||book.rows.len()!=42||lead.rows.len()!=3
            || door.scene!="temple"||lead.scene!="temple"||book.scene!="temple-1"{return Ok(None)}
        for (i,row) in [
            (67,Row(S,FLOAT,"igc-wait",&[Bits(0x40100000)])),
            (70,Row(S,FLOAT,"igc-wait",&[Bits(0x3f800000)])),
            (78,Row(S,FLOAT,"igc-wait",&[Bits(0x40000000)])),
            (80,Row(S,FLOAT,"igc-wait",&[Bits(0x40000000)])),
            (82,Row(S,FLOAT,"igc-wait",&[Bits(0x3f800000)])),
            (66,Row(S,ZERO,"igc-unbind",&[])),
            (68,Row(S,LOOK,"look-at-object",&[Text(S),Text(P),Text("targHead")])),
            (69,Row(S,VOICE,"igc-say",&[Text(S),Text(SULLIVAN_CART_POST_LINES[0])])),
            (71,Row(S,VOICE,"igc-say",&[Text(S),Text(SULLIVAN_CART_POST_LINES[1])])),
            (72,Row(S,FLOAT,"igc-wait",&[Bits(0x3f800000)])),
            (74,Row(S,ONE_TEXT,"igc-signal",&[Text("waiting-for-l2")])),
            (75,Row(S,ONE_TEXT,"igc-wait-for",&[Text("l2-pressed")])),
            (79,Row(S,ONE_TEXT,"igc-wait-for",&[Text("reading-journal")])),
            (81,Row(S,VOICE,"igc-say",&[Text(P),Text(PLAYER_JOURNAL_READING_LINE)])),
            (83,Row(S,VOICE,"say",&[Text(S),Text(SULLIVAN_JOURNAL_READING_LINE)])),
            (84,Row(S,ONE_TEXT,"igc-wait-for",&[Text("stopped-reading-journal")])),
            (86,Row(S,ONE_TEXT,"igc-signal",&[Text("sully-lights")])),
            (88,Row("lamp-ctrl",ATOM,"igc-activate",&[Symbol("temple-sullivan-light-brazier-upper")])),
        ] {
            if row.validate(dc,&door.rows[i])?.is_none(){return Ok(None)}
        }
        for (i,row) in [
            Row(A,VOICE,"igc-say",&[Text(P),Text(PLAYER_JOURNAL_LEAD_LINES[0])]),
            Row(A,VOICE,"igc-say",&[Text(P),Text(PLAYER_JOURNAL_LEAD_LINES[1])]),
            Row(A,0xa0f71fee511182b1,"igc-signal",&[Text("ready-for-journal"),Symbol(SULLIVAN_DOOR_CUE)]),
        ].into_iter().enumerate(){
            if row.validate(dc,&lead.rows[i])?.is_none(){return Ok(None)}
        }
        let Some(companion_look)=Row(S,LOOK,"look-at-object",&[Text(S),Text(P),Text("targHead")])
            .validate(dc,&door.rows[68])?else{return Ok(None)};
        let Some(offer)=Row(S,ATOM,"igc-offer-contextual-entity",&[Symbol("position-129")]).validate(dc,&door.rows[73])?
            else{return Ok(None)};
        let Some(activate)=Row(S,ATOM,"igc-activate",&[Symbol("temple-looks-familiar")]).validate(dc,&door.rows[77])?
            else{return Ok(None)};
        for (i,row) in [
            (0,Row(P,ONE_TEXT,"igc-wait-for",&[Text("look")])),
            (1,Row("journal",ONE_TEXT,"igc-wait-for",&[Text("look")])),
            (7,Row(P,ONE_TEXT,"igc-wait-for",&[Text("unpause")])),
            (16,Row(P,ONE_TEXT,"igc-wait-for",&[Text("end")])),
            (17,Row("journal",ONE_TEXT,"igc-wait-for",&[Text("end")])),
            (27,Row("particle",ONE_TEXT,"igc-wait-for",&[Text("start-particle")])),
            (32,Row("particle",ONE_TEXT,"igc-wait-for",&[Text("stop-particle")])),
        ]{
            if row.validate(dc,&book.rows[i])?.is_none(){return Ok(None)}
        }
        let [mut lock,mut unlock,mut birth,mut hero,mut prop,mut idle,mut look,mut fade,mut fov,mut holster,
            mut light,mut kill,mut unblur,mut retire]=[0;14];
        for ((i,row),out) in [
            (2,Row("journal",VOICE,"send-event",&[Text("disable-all-controls"),Text(P)])),
            (3,Row("journal",0xdb14c41f8c52529f,"igc-set-journal-look-active",&[])),
            (4,Row("journal",0xa410d7413b50174d,"igc-enable-camera-fade-out",&[])),
            (5,Row("journal",ONE_TEXT,"spawn-entity",&[Text(BRAZIER_JOURNAL_PROP)])),
            (9,Row(P,0xa410d7413b50174d,"holster-player-weapon",&[])),
            (10,Row(P,FLOAT,"igc-override-camera-fov",&[Bits(0x42340000)])),
            (12,Row(P,0x73817c33f1e7605d,"igc-play-animation",&[
                Text(P),Text("hero-read-journal"),Bits(0x3f800000),Bits(0x3e4ccccd)])),
            (13,Row("journal",0xe98e5c9f3fa0dcb8,"play-animation",&[
                Text(BRAZIER_JOURNAL_PROP),Text("journal-read-journal"),Bits(0x3f800000),Bits(0x3e4ccccd),
                Symbol("get-ap-ref-locator"),Text(P),Text("hero-read-journal")])),
            (15,Row(P,0x73817c33f1e7605d,"play-animation",&[
                Text(P),Text("hero-read-journal-idle"),Bits(0x3f800000),Bits(0)])),
            (23,Row("journal",ONE_TEXT,"kill-entity",&[Text(BRAZIER_JOURNAL_PROP)])),
            (25,Row("journal",VOICE,"send-event",&[Text("enable-all-controls"),Text(P)])),
            (31,Row("particle",0x9ff7c39118bfaa3f,"igc-spawn-particles-at-joint-in-slot",&[
                Text("group-read-journal-light"),Text(P),Text("l_indexc")])),
            (34,Row("particle",0xa410d7413b50174d,"igc-kill-particle-in-slot",&[])),
            (35,Row("particle",ZERO,"igc-unset-dof",&[])),
        ].into_iter().zip([&mut lock,&mut look,&mut fade,&mut birth,&mut holster,&mut fov,
            &mut hero,&mut prop,&mut idle,&mut retire,&mut unlock,&mut light,&mut kill,&mut unblur])
        {
            let Some(addr)=row.validate(dc,&book.rows[i])?else{return Ok(None)};
            *out=addr;
        }
        Ok(Some(Self{gates:[door_gate.code,book_gate.code],offer,companion_look,activate,locks:[lock,unlock],
            birth,layers:[hero,prop,idle],camera:[look,fade,fov],holster,particle:[light,kill,unblur],retire}))
    }
}

pub(crate) const BRAZIER_UPPER:&str="temple-sullivan-light-brazier-upper";
pub(crate) const BRAZIER_MATCHBOX:&str="temple-matchbox-1";
pub(crate) const BRAZIER:&str="brazier-2";
pub(crate) const BRAZIER_FLAME:&str="temple-fire-travel-upper-1";
pub(crate) const BRAZIERS_LAMPS:[&str;4]=["temple-hanging-lamp-2","temple-hanging-lamp-3",
    "temple-hanging-lamp-4","temple-hanging-lamp-5"];

#[derive(Clone, Copy)]
pub(crate) struct TempleBrazierSource {
    pub(crate) look:u32,
    pub(crate) move_rows:[u32;2],
    pub(crate) lights_from:u32,
    pub(crate) ignite:u32,
    pub(crate) motions:[u32;3],
    pub(crate) lamp_flags:[u32;4],
    pub(crate) doors_task:u32,
    pub(crate) camera:[u32;4],
    pub(crate) hints:u32,
}

impl TempleBrazierSource {
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1)else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let Some(cue)=catalog.get(sid(BRAZIER_UPPER))else{return Ok(None)};
        if cue.rows.len()!=35 || cue.gate_update.is_some() || cue.flags!=1 || cue.scene!="temple"
            || !cue.tracks.iter().map(|t|t.id).eq(["audio","sullivan","sullivan-2","lamp-ctrl","cam","matchbox"].map(sid))
        {return Ok(None)}
        for (i,row) in [
            (0,Row("matchbox",ONE_TEXT,"igc-wait-for",&[Text("lighting-now")])),
            (2,Row(S,ONE_TEXT,"igc-bind",&[Text(S)])),
            (6,Row(S,0xa410d7413b50174d,"igc-enable-camera",&[])),
            (7,Row(S,ONE_TEXT,"igc-signal",&[Text("done-moving")])),
            (8,Row(S,VOICE,"send-event",&[Text("disable-all-controls"),Text(P)])),
            (9,Row(S,ATOM,"set-walk-mode",&[Symbol("walk")])),
            (10,Row(S,FLOAT,"igc-wait",&[Bits(0x3f800000)])),
            (13,Row(S,FLOAT,"igc-wait",&[Bits(0x40400000)])),
            (14,Row("lamp-ctrl",ONE_TEXT,"igc-wait-for",&[Text("lighting-now")])),
            (15,Row("lamp-ctrl",FLOAT,"igc-wait",&[Bits(0x40400000)])),
            (17,Row("lamp-ctrl",FLOAT,"igc-wait",&[Bits(0x40000000)])),
            (23,Row(S,FLOAT,"igc-wait",&[Bits(0x40800000)])),
            (26,Row("cam",ONE_TEXT,"igc-wait-for",&[Text("done-moving")])),
            (28,Row("cam",FLOAT,"igc-wait",&[Bits(0x40400000)])),
            (31,Row("cam",FLOAT,"igc-wait",&[Bits(0x40a00000)])),
            (33,Row("cam",VOICE,"send-event",&[Text("enable-all-controls"),Text(P)])),
            (34,Row("cam",ATOM,"set-walk-mode",&[Symbol("run")])),
        ] {
            if row.validate(dc,&cue.rows[i])?.is_none(){return Ok(None)}
        }
        let [mut look,mut path1,mut path2,mut lights_from,mut ignite,mut sully,mut matches,mut flame,
            mut lamp2,mut lamp3,mut lamp4,mut lamp5,mut task,mut cam2,mut cam3,mut release2,
            mut release3,mut hints]=[0;18];
        for ((i,row),out) in [
            (3,Row(S,0x55d49cb6393ccf90,"look-at",&[Text(S),Symbol("get-spawner-locator"),Text("position-129")])),
            (4,Row(S,0x95649afbd1dc691a,"igc-npc-move-to",&[Symbol("get-spawner-locator"),Text("igc-sullivan-pos-21")])),
            (5,Row(S,0x95649afbd1dc691a,"igc-npc-move-to",&[Symbol("get-spawner-locator"),Text("position-131")])),
            (11,Row(S,ONE_TEXT,"igc-signal",&[Text("lighting-now")])),
            (16,Row("lamp-ctrl",VOICE,"send-event",&[Text("burn"),Text(BRAZIER)])),
            (12,Row(S,OPEN,"igc-play-animation",&[Text(S),Text("lighting-brazier"),Bits(0x3f800000),
                Bits(0x3e4ccccd),Symbol("get-spawner-locator"),Text("position-129")])),
            (1,Row("matchbox",OPEN,"igc-play-animation",&[Text(BRAZIER_MATCHBOX),Text("temple-matchbox"),Bits(0x3f800000),
                Bits(0),Symbol("get-spawner-locator"),Text("position-129")])),
            (18,Row("lamp-ctrl",0x73817c33f1e7605d,"igc-play-animation",&[
                Text(BRAZIER_FLAME),Text("travel"),Bits(0x3f800000),Bits(0x3e4ccccd)])),
            (19,Row("lamp-ctrl",0xa50a329f108c3a93,"send-event",&[
                Text("set-flag"),Text(BRAZIERS_LAMPS[0]),Text("on-fire"),Bits(0x1db7e10d)])),
            (20,Row("lamp-ctrl",0xa50a329f108c3a93,"send-event",&[
                Text("set-flag"),Text(BRAZIERS_LAMPS[1]),Text("on-fire"),Bits(0x1db7e10d)])),
            (21,Row("lamp-ctrl",0xa50a329f108c3a93,"send-event",&[
                Text("set-flag"),Text(BRAZIERS_LAMPS[2]),Text("on-fire"),Bits(0x1db7e10d)])),
            (22,Row("lamp-ctrl",0xa50a329f108c3a93,"send-event",&[
                Text("set-flag"),Text(BRAZIERS_LAMPS[3]),Text("on-fire"),Bits(0x1db7e10d)])),
            (24,Row(S,0xc0370373d9ec7635,"task-complete!",&[Symbol("temple-1"),Symbol("door-1")])),
            (27,Row("cam",0x6b9b27d92f1a70dd,"camera-enable",&[Text("cam-brazier-2"),Text("fixed")])),
            (29,Row("cam",0x44b3959cb892ce9e,"camera-enable",&[Text("cam-brazier-3"),Text("fixed"),Bits(0x40200000)])),
            (30,Row("cam",ONE_TEXT,"camera-disable",&[Text("cam-brazier-2")])),
            (32,Row("cam",ONE_TEXT,"camera-disable",&[Text("cam-brazier-3")])),
            (25,Row(S,ATOM,"igc-activate",&[Symbol("temple-sullivan-brazier-hints")])),
        ].into_iter().zip([&mut look,&mut path1,&mut path2,&mut lights_from,&mut ignite,&mut sully,
            &mut matches,&mut flame,&mut lamp2,&mut lamp3,&mut lamp4,&mut lamp5,&mut task,&mut cam2,
            &mut cam3,&mut release2,&mut release3,&mut hints]){
            let Some(addr)=row.validate(dc,&cue.rows[i])?else{return Ok(None)};
            *out=addr;
        }
        Ok(Some(Self{look,move_rows:[path1,path2],lights_from,ignite,motions:[sully,matches,flame],
            lamp_flags:[lamp2,lamp3,lamp4,lamp5],doors_task:task,camera:[cam2,cam3,release2,release3],hints}))
    }
}

pub(crate) const BRAZIER_HINTS:&str="temple-sullivan-brazier-hints";
pub(crate) const BRAZIER_HINT_MSG:u32=0x1832_07a2;
pub(crate) const BRAZIER_HINT_GOAL:&str="igc-sullivan-pos-3";
pub(crate) const BRAZIER_HINT_VOICES:[&str;3]=["vox-TMP12_SUL_01_alt2","vox-TMP12_SUL_02","vox-TMP12_SUL_03"];

/// Separate stock hint cue, not an extension of the camera or fire
/// tracks. Its speech waits on actual arrival at a new NAV target; the
/// two long audio waits do not keep the player's controls disabled.
#[derive(Clone,Copy)]
pub(crate) struct TempleBrazierHintsSource {
    pub(crate) message:u32,
    pub(crate) move_to:u32,
    pub(crate) voice:[u32;3],
}
impl TempleBrazierHintsSource {
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1)else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        let Some(cue)=catalog.get(sid(BRAZIER_HINTS))else{return Ok(None)};
        if cue.rows.len()!=13 || cue.gate_update.is_some() || cue.flags!=2 || cue.scene!="temple"
            || !cue.tracks.iter().map(|t|t.id).eq(["audio",S].map(sid)) {return Ok(None)}
        let rows=[
            Row(S,ONE_TEXT,"igc-bind",&[Text(S)]),
            Row(S,0x464db01d1f734b65,"display-message-id",&[Bits(BRAZIER_HINT_MSG)]),
            Row(S,0x6e5bf5c6390b9948,"igc-npc-move-to",&[
                Symbol("get-spawner-locator"),Text(BRAZIER_HINT_GOAL)]),
            Row(S,ONE_TEXT,"igc-signal",&[Text("done-walking")]),
            Row(S,ONE_TEXT,"igc-wait-for",&[Text("audio-done")]),
            Row("audio",ONE_TEXT,"igc-wait-for",&[Text("done-walking")]),
            Row("audio",VOICE,"igc-say",&[Text(S),Text(BRAZIER_HINT_VOICES[0])]),
            Row("audio",FLOAT,"igc-wait",&[Bits(0x41700000)]),
            Row("audio",VOICE,"igc-say",&[Text(S),Text(BRAZIER_HINT_VOICES[1])]),
            Row("audio",FLOAT,"igc-wait",&[Bits(0x41a00000)]),
            Row("audio",VOICE,"igc-say",&[Text(S),Text(BRAZIER_HINT_VOICES[2])]),
            Row("audio",FLOAT,"igc-wait",&[Bits(0x40800000)]),
            Row("audio",ONE_TEXT,"igc-signal",&[Text("audio-done")]),
        ];
        let mut lambda=[0u32;13];
        for ((row,original),out) in rows.into_iter().zip(&cue.rows).zip(&mut lambda) {
            let Some(addr)=row.validate(dc,original)?else{return Ok(None)};
            *out=addr;
        }
        Ok(Some(Self{message:lambda[1],move_to:lambda[2],voice:[lambda[6],lambda[8],lambda[10]]}))
    }
}

pub(crate) const CALENDAR_LADDER:&str="temple-sully-climbs-down-ladder";
pub(crate) const CALENDAR_LADDER_START:&str="position-99";
pub(crate) const CALENDAR_LADDER_AP:&str="ap-sullivan-ladder-1";
pub(crate) const CALENDAR_LADDER_CLIP:&str="climb-down-ladder";
pub(crate) const CALENDAR_LADDER_LOOK:&str="position-130";
pub(crate) const CALENDAR_LADDER_END:&str="position-133";
pub(crate) const CALENDAR_LADDER_LINES:[&str;2]=["vox-SUL_GEN_04b","vox-SUL_GEN_27b"];

pub(crate) const CALENDAR_LADDER_HINTS:&str="temple-sullivan-ladder-hints";
pub(crate) const CALENDAR_LADDER_HINT_LINES:[&str;2]=["vox-TMP13_SUL_02_alt5","vox-TMP13_SUL_03_alt3"];
pub(crate) const CALENDAR_BARRELS:[&str;3]=["barrel-spanish-explosive-41","barrel-spanish-explosive-48","barrel-spanish-explosive-59"];
pub(crate) const CALENDAR_PILLAR_PRODUCER:&str="temple-blow-up-needle";

/// Qualifies the actual foreground region. Forward arms three original
/// props; the return visit advances neither their state nor the pillar.
pub(crate) fn calendar_ladder_hints_contact(dc:&mut Dc,p:&crate::mesh::Loaded,row:&crate::uc1_region::RetailRegion)->Result<Option<bool>>{
    use crate::trigger::Shape::Uc1Planes;
    let r=&row.region;
    let [Some(at),None,None]=row.callbacks else{return Ok(None)};
    if r.name!="igc-temple-sullivan-ladder-hints-1" || r.id!=sid(&r.name) || r.flags!=0
        || !r.categories.is_empty() || !r.properties.is_empty()
        || !matches!(r.shapes.as_slice(),[Uc1Planes(f)] if f.len()==6) {return Ok(None);}
    let forward=match at{0x16a30=>true,0x19f10=>false,_=>return Ok(None)};
    let address=crate::uc1_region::lambda(dc,p,at)?;
    let (data,words)=crate::script::lambda_code(dc,address)?;
    const ACTIVATE:[u32;7]=[0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x16400100,0x1c000001];
    if !words.starts_with(&ACTIVATE) || dc.mem.u32(data)?!=sid("igc-activate")
        || dc.mem.u32(data+4)?!=sid(CALENDAR_LADDER_HINTS) {return Ok(None);}
    if forward{
        if words[7..]!=[0x0c000200,0x09000000,0x15000000,0x0c010300,0x0b010100,0x0c020400,0x0b020200,0x16400100,0x16410200,0x1c000002,
            0x0c000200,0x09000000,0x15000000,0x0c010300,0x0b010100,0x0c020500,0x0b020200,0x16400100,0x16410200,0x1c000002,
            0x0c000200,0x09000000,0x15000000,0x0c010300,0x0b010100,0x0c020600,0x0b020200,0x16400100,0x16410200,0x1c000002,0]
            || dc.mem.u32(data+8)?!=sid("send-event") || dc.mem.cstr(dc.mem.u32(data+12)?)?!="go-idle"
        {return Ok(None);}
        for (i,name) in CALENDAR_BARRELS.into_iter().enumerate(){
            if dc.mem.cstr(dc.mem.u32(data+16+i as u32*4)?)?!=name{return Ok(None);}
        }
    }else if words[7..]!=[0] {return Ok(None);}
    Ok(Some(forward))
}

pub(crate) fn calendar_ladder_hints_source(dc:&Dc)->Result<Option<[u32;8]>>{
    let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1)else{return Ok(None)};
    let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
    let Some(cue)=catalog.get(sid(CALENDAR_LADDER_HINTS)).filter(|cue|cue.flags==2
        && cue.rows.len()==8 && cue.gate_update.is_some() && cue.tracks.first().is_some_and(|t|t.id==sid(S)))
    else{return Ok(None)};
    const STOCK:[Row;8]=[
        Row(S,ATOM,"igc-deactivate",&[Symbol(CALENDAR_INTRO)]),
        Row(S,ZERO,"sullivan-flashlight-to-waist",&[]),
        Row(S,0x5bc2c03b46328aef,"igc-bind",&[Text(S)]),
        Row(S,FLOAT,"igc-wait",&[Bits(20f32.to_bits())]),
        Row(S,VOICE,"igc-say",&[Text(S),Text(CALENDAR_LADDER_HINT_LINES[0])]),
        Row(S,FLOAT,"igc-wait",&[Bits(20f32.to_bits())]),
        Row(S,VOICE,"igc-say",&[Text(S),Text(CALENDAR_LADDER_HINT_LINES[1])]),
        Row(S,FLOAT,"igc-wait",&[Bits(3f32.to_bits())]),
    ];
    let mut out=[0;8];
    for ((i,r),expected) in cue.rows.iter().enumerate().zip(STOCK){
        let Some(at)=expected.validate(dc,r)?else{return Ok(None)};
        out[i]=at;
    }
    Ok(Some(out))
}

pub(crate) const CALENDAR_PILLAR_REACTION:&str="temple-explosion-freeze-player";
pub(crate) const CALENDAR_PILLAR_REACTION_CLIP:&str="hero-gets-scared";
pub(crate) const CALENDAR_PILLAR_REACTION_VOICE:&str="TMP25_DRK_02";
pub(crate) fn calendar_pillar_reaction_source(dc:&Dc)->Result<Option<[u32;4]>>{
    let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1)else{return Ok(None)};
    let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
    let Some(cue)=catalog.get(sid(CALENDAR_PILLAR_REACTION)).filter(|cue|cue.name==CALENDAR_PILLAR_REACTION
        && cue.scene=="temple" && cue.flags==2 && cue.rows.len()==4 && cue.gate_update.is_none()
        && cue.tracks.iter().map(|t|t.id).eq([sid(P)]))else{return Ok(None)};
    const STOCK:[Row;4]=[
        Row(P,VOICE,"send-event",&[Text("disable-all-controls"),Text(P)]),
        Row(P,0x73817c33f1e7605d,"igc-play-animation",&[Text(P),Text(CALENDAR_PILLAR_REACTION_CLIP),
            Bits(0.8f32.to_bits()),Bits(0.2f32.to_bits())]),
        Row(P,VOICE,"send-event",&[Text("enable-all-controls"),Text(P)]),
        Row(P,VOICE,"igc-say",&[Text(P),Text(CALENDAR_PILLAR_REACTION_VOICE)]),
    ];
    let mut rows=[0;4];
    for ((i,row),expected) in cue.rows.iter().enumerate().zip(STOCK) {
        let Some(at)=expected.validate(dc,row)?else{return Ok(None)};
        rows[i]=at;
    }
    Ok(Some(rows))
}

pub(crate) fn calendar_pillar_producer_source(dc:&Dc)->Result<Option<[u32;4]>>{
    let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1)else{return Ok(None)};
    let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
    let Some(cue)=catalog.get(sid(CALENDAR_PILLAR_PRODUCER)).filter(|cue|cue.rows.len()==4 && cue.gate_update.is_none())
    else{return Ok(None)};
    let mut out=[0;4];
    for ((i,r),target) in cue.rows.iter().enumerate().zip(["temple-collapse-giant-pillar-1",CALENDAR_BARRELS[1],CALENDAR_BARRELS[0],CALENDAR_BARRELS[2]]){
        let spec=match target{
            "temple-collapse-giant-pillar-1"=>Row("ctrl",VOICE,"send-event",&[Text("explode"),Text("temple-collapse-giant-pillar-1")]),
            "barrel-spanish-explosive-41"=>Row("ctrl",VOICE,"send-event",&[Text("explode"),Text("barrel-spanish-explosive-41")]),
            "barrel-spanish-explosive-48"=>Row("ctrl",VOICE,"send-event",&[Text("explode"),Text("barrel-spanish-explosive-48")]),
            "barrel-spanish-explosive-59"=>Row("ctrl",VOICE,"send-event",&[Text("explode"),Text("barrel-spanish-explosive-59")]),
            _=>unreachable!(),
        };
        let Some(at)=spec.validate(dc,r)?else{return Ok(None)};
        out[i]=at;
    }
    Ok(Some(out))
}

/// Independently qualified native cue. Rows 7 and 8 are different
/// producers: Sullivan looks at the first locator, then walks to the
/// second. In particular row 7 must not be implemented as a teleport.
#[derive(Clone,Copy)]
pub(crate) struct CalendarLadderSource {
    pub(crate) rows:[u32;18],
    pub(crate) proximity_update:u32,
}
impl CalendarLadderSource {
    pub(crate) fn read(dc:&Dc)->Result<Option<Self>>{
        let Some(module)=dc.module(sid("igc-temple")).filter(|_|dc.uc1)else{return Ok(None)};
        let catalog=crate::uc1_encounter::IgcCatalog::read(module,dc)?;
        const LOOK_TRACK:&str="contextual-look";
        let Some(cue)=catalog.get(sid(CALENDAR_LADDER)).filter(|cue|cue.name==CALENDAR_LADDER
            && cue.scene=="temple" && cue.flags==2 && cue.rows.len()==18 && cue.gate_update.is_some()
            && cue.tracks.iter().map(|t|t.id).eq([S,"door",P,LOOK_TRACK].map(sid)))else{return Ok(None)};
        const STOCK:[Row;18]=[
            Row(LOOK_TRACK,ATOM,"igc-offer-contextual-process",&[Symbol(S)]),
            Row(S,VOICE,"igc-say",&[Text(S),Text(CALENDAR_LADDER_LINES[0])]),
            Row(S,ATOM,"igc-deactivate",&[Symbol(CALENDAR_LADDER_HINTS)]),
            Row(S,ONE_TEXT,"igc-bind",&[Text(S)]),
            Row(S,0x8278503d0c97cb3b,"igc-npc-move-to",&[Symbol("get-spawner-locator"),Text(CALENDAR_LADDER_START)]),
            Row(S,OPEN,"igc-play-animation",&[Text(S),Text(CALENDAR_LADDER_CLIP),Bits(1f32.to_bits()),Bits(0.2f32.to_bits()),
                Symbol("get-spawner-locator"),Text(CALENDAR_LADDER_AP)]),
            Row(S,VOICE,"send-event",&[Text("enable-spline"),Text("temple-collapse-giant-pillar-1")]),
            Row(S,0x55d49cb6393ccf90,"look-at",&[Text(S),Symbol("get-spawner-locator"),Text(CALENDAR_LADDER_LOOK)]),
            Row(S,0x8278503d0c97cb3b,"igc-npc-move-to",&[Symbol("get-spawner-locator"),Text(CALENDAR_LADDER_END)]),
            Row(S,0x3840646ef137cccb,"player-in-region?",&[Text("drake-near-brazier-3"),Symbol("igc-say"),Text(S),Text(CALENDAR_LADDER_LINES[1])]),
            Row(S,ONE_TEXT,"igc-wait-for",&[Text("drake-near-brazier")]),
            Row(S,0xa410d7413b50174d,"igc-enable-camera",&[]), // immediate 0, not unconditional early
            Row(S,ONE_TEXT,"igc-signal",&[Text("sully-done")]),
            Row(S,ATOM,"set-walk-mode",&[Symbol("walk")]),
            Row(S,0xae48ffc73e095a70,"igc-wait-frames",&[]), // immediate 1
            Row(S,VOICE,"send-event",&[Text("disable-all-controls"),Text(P)]),
            Row(S,0x586ff17a80148479,"npc-add-skill",&[Symbol(S)]), // skill 18
            Row(S,ATOM,"igc-activate",&[Symbol("temple-sullivan-light-brazier-lower")]),
        ];
        let mut rows=[0u32;18];
        for ((i,row),spec) in cue.rows.iter().enumerate().zip(STOCK){
            let Some(address)=spec.validate(dc,row)?else{return Ok(None)};
            rows[i]=address;
        }
        Ok(Some(Self{rows,proximity_update:cue.gate_update.expect("qualified per-frame Calendar gate").code}))
    }
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounts original Calendar ladder cue, split-level anchors and AP clip"]
fn uc1_calendar_ladder_source_distinguishes_look_from_nav()->Result<()>{
    use anyhow::Context as _;
    use crysirror_core::vfs::VfsProvider as _;
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc=Dc::default();
    dc.load(sid("igc-temple"),&std::fs::read(disc.join("dc1/igc-temple.bin"))?)?;
    let source=CalendarLadderSource::read(&dc)?.context("18 exact native Calendar ladder rows")?;
    assert!(calendar_ladder_hints_source(&dc)?.is_some());
    assert!(calendar_pillar_producer_source(&dc)?.is_some());
    assert!(calendar_pillar_reaction_source(&dc)?.is_some());
    assert!(source.rows.windows(2).all(|pair|pair[0]!=pair[1]));
    assert!(!source.rows.contains(&source.proximity_update));
    let levels=crate::adapter::tests::installed_archive_at(&disc,"uc1-calendar-ladder-levels","pak19.psarc")?;
    for (file,forward) in [("temple-1-ingame.pak",true),("temple-1-return-ingame.pak",false)]{
        let p=crate::mesh::Loaded::read(levels.open(file)?.as_ref(),128<<20)?;
        let mut receipts=Vec::new();
        for i in p.directory.items.iter().filter(|i|i.kind=="REGION_TREE"){
            for row in crate::uc1_region::regions(&p,i.payload_offset as usize)?{
                if let Some(mode)=calendar_ladder_hints_contact(&mut dc,&p,&row)?{receipts.push(mode);}
            }
        }
        assert_eq!(receipts,[forward]);
    }
    let mut points=Vec::new();
    for (packet,expected) in [("temple-1-ingame.pak",[CALENDAR_LADDER_START,CALENDAR_LADDER_AP]),
        ("temple-2-ingame.pak",[CALENDAR_LADDER_LOOK,CALENDAR_LADDER_END])]{
        let p=crate::mesh::Loaded::read(levels.open(packet)?.as_ref(),512<<20)?;
        let mut stores=Vec::new();
        for item in p.directory.items.iter().filter(|item|item.kind=="SPAWNER_GROUP"){
            stores.extend(crate::scene::spawner_records(&p,item.payload_offset as usize)?);
        }
        for name in expected {
            let matches=stores.iter().filter(|s|s.name==name).collect::<Vec<_>>();
            assert_eq!(matches.len(),1,"stock Ladder locator {name} in {packet}");
            points.push(matches[0].position);
        }
    }
    assert!(points[1][1]>3. && points[3][1] < -8.);
    assert_ne!(points[2],points[3]);
    let parts=crate::adapter::tests::installed_archive_at(&disc,"uc1-calendar-ladder-anim","actor20.psarc")?;
    let p=crate::mesh::Loaded::read(parts.open("anim-temple-1-new.pak")?.as_ref(),128<<20)?;
    let rig=crate::mesh::Loaded::read(parts.open("sullivan-amazon.pak")?.as_ref(),128<<20)?;
    let rig=crate::skeleton::of_package(&rig)?.context("original Calendar Sullivan rig")?;
    let (name,at)=crate::anim::items(&p).find(|(n,_)|*n==CALENDAR_LADDER_CLIP).context("original Sullivan ladder motion")?;
    assert!(crate::anim::controller_clip_binds(&p,at,&rig)?);
    let clip=crate::anim::decode(&p,at,name,rig.animated)?;
    assert!(clip.unsupported.is_empty() && !clip.additive && !clip.looping);
    assert_eq!(clip.fps,30.);
    assert!(!clip.ap_reference.is_empty());
    eprintln!("Original Calendar ladder: 18 literal receipts; source anchors {points:?}; AP clip {} frames at {}Hz",clip.frames,clip.fps);
    Ok(())
}

pub(crate) const CALENDAR_INTRO: &str = "temple-sullivan-calendar-intro";
pub(crate) const CALENDAR_VOICE: &str = "vox-TMP13_SUL_01_alt4";
pub(crate) const CALENDAR_WALK: &str = "sullivan-pos-15";
pub(crate) const CALENDAR_AP: &str = "sullivan-ap-flash-light-1";
pub(crate) const CALENDAR_GRAB: &str = "sullivan-flash-light-grab";
pub(crate) const CALENDAR_PUT_BACK: &str = "sullivan-flash-light-putback";
pub(crate) const CALENDAR_POINT: &str = "sullivan-flash-light-point";
pub(crate) const CALENDAR_POINT_IDLE: &str = "sullivan-flash-light-point-idle";
pub(crate) const CALENDAR_PUT_BACK_END: &str = "sullivan-flash-light-putback2";

/// Five original ordinary graph autos, separately from the IGC timers.
pub(crate) fn calendar_motion_autos(dc:&Dc)->Result<Option<f32>>{
    use crate::uc1_anim::{Graph,RootKind};
    let graph=Graph::read(dc,sid("anim-sullivan"))?;
    for (current,next) in [(CALENDAR_GRAB,CALENDAR_POINT),(CALENDAR_POINT,CALENDAR_POINT_IDLE),
        (CALENDAR_POINT_IDLE,CALENDAR_POINT_IDLE),(CALENDAR_PUT_BACK,CALENDAR_PUT_BACK_END),
        (CALENDAR_PUT_BACK_END,"s_idle")]
    {
        let mut states=graph.states_named(sid(current));
        let Some(state)=states.next().filter(|state|state.clip_hint.name==current
            && state.root==RootKind::Clip && state.flags==0x34) else{return Ok(None)};
        if states.next().is_some(){return Ok(None)}
        let mut edges=state.transitions.iter().filter(|edge|edge.request.id==sid("auto"));
        let Some(edge)=edges.next().filter(|e|e.target.id==sid(next) && e.flags==0x100
            && e.params==[0x3ecccccd,0xbf800000,0])else{return Ok(None)};
        if edges.next().is_some(){return Ok(None)}
        let Some(cond)=edge.condition else{return Ok(None)};
        let source=dc.mem.u32(cond)?;
        if [dc.mem.u32(source-4)?,dc.mem.u32(source)?,dc.mem.u32(source+4)?,dc.mem.u32(source+8)?]
            !=[0x5af739bd,2,1f32.to_bits(),0] || dc.mem.u32(cond+4)?!=1 {return Ok(None)}
    }
    Ok(Some(f32::from_bits(0x3ecccccd)))
}
const CALENDAR_CONTROL: &str = "ctrl";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CalendarContact { Enter, StopPointing }

impl CalendarContact {
    /// 152620 resolves the literal enter callback on each independent
    /// six-plane region. A crossing is not an animation timer or a
    /// prerequisite supplied by having the Calendar task loaded.
    pub(crate) fn read(dc: &mut Dc, p: &crate::mesh::Loaded, row: &crate::uc1_region::RetailRegion)
        -> Result<Option<Self>>
    {
        const ENTER: [u32; 8] = [0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x16400100,0x1c000001,0];
        const STOP: [u32; 12] = [0x0c000000,0x09000000,0x15000000,0x0c010100,0x0b010100,0x0c020100,
            0x0c030200,0x09030300,0x16400100,0x16410200,0x16420300,0x1c000003];
        let r = &row.region;
        if !dc.uc1 || r.flags != 0 || !r.categories.is_empty() || !r.properties.is_empty()
            || row.levels.is_some() || r.id!=sid(&r.name)
        { return Ok(None); }
        let [Some(enter), None, None] = row.callbacks else { return Ok(None); };
        let (exact,pieces) = match (r.name.as_str(),enter) {
            ("igc-sullivan-calendar-1",0x19250) => (Self::Enter,2),
            ("sullivan-stop-pointing-1",0x17770) => (Self::StopPointing,1),
            _ => return Ok(None),
        };
        if r.shapes.len()!=pieces || !r.shapes.iter().all(|shape|
            matches!(shape,crate::trigger::Shape::Uc1Planes(s) if s.len()==6)) {return Ok(None);}
        let root = crate::uc1_region::lambda(dc,p,enter)?;
        let (args, words) = crate::script::lambda_code(dc,root)?;
        let first = dc.mem.u32(args)?;
        let target = match exact {
            Self::Enter if words == ENTER && first == sid("igc-activate") => dc.mem.u32(args+4)?,
            Self::StopPointing if words.strip_suffix(&[0]) == Some(STOP.as_slice())
                && first == sid("igc-signal") && dc.mem.cstr(dc.mem.u32(args+4)?)? == "stop-flashlight"
                => dc.mem.u32(args+8)?,
            _ => return Ok(None),
        };
        Ok((target==sid(CALENDAR_INTRO)).then_some(exact))
    }
}

/// Original independent Sullivan/control tracks. Retain the original
/// row receipts used by the physical consumer instead of resuming the
/// actor on a synthetic global timeline.
#[derive(Clone, Copy)]
pub(crate) struct CalendarSource {
    pub(crate) remove_skill: u32,
    pub(crate) nav: u32,
    pub(crate) grab: u32,
    pub(crate) put_back: u32,
    pub(crate) hand: u32,
    pub(crate) waist: u32,
}
impl CalendarSource {
    pub(crate) fn read(dc: &Dc) -> Result<Option<Self>> {
        let Some(m) = dc.module(sid("igc-temple")).filter(|_|dc.uc1) else {return Ok(None)};
        let c = crate::uc1_encounter::IgcCatalog::read(m,dc)?;
        let Some(cue)=c.get(sid(CALENDAR_INTRO)).filter(|cue|cue.name==CALENDAR_INTRO
            && cue.scene=="temple" && cue.flags==2 && cue.rows.len()==21 && cue.gate_update.is_none()
            && cue.tracks.iter().map(|t|t.id).eq([S,A,CALENDAR_CONTROL].map(sid))) else {return Ok(None)};
        let mut addresses = [0u32;21];
        const C: &str = CALENDAR_CONTROL;
        const STOCK: [Row;21] = [
            Row(S,0x586ff17a80148479,"npc-remove-skill",&[Symbol(S)]), // bytecode immediate skill 18
            Row(S,0x5bc2c03b46328aef,"igc-bind",&[Text(S)]),
            Row(S,VOICE,"igc-say",&[Text(S),Text(CALENDAR_VOICE)]),
            Row(S,FLOAT,"igc-wait",&[Bits(2f32.to_bits())]),
            Row(S,0x6e5bf5c6390b9948,"igc-npc-move-to",&[Symbol("get-spawner-locator"),Text(CALENDAR_WALK)]),
            Row(S,ONE_TEXT,"igc-signal",&[Text("anim-start")]),
            Row(S,OPEN,"play-animation",&[Text(S),Text(CALENDAR_GRAB),Bits(1f32.to_bits()),Bits(0.5f32.to_bits()),
                Symbol("get-spawner-locator"),Text(CALENDAR_AP)]),
            Row(S,FLOAT,"igc-wait",&[Bits(2f32.to_bits())]),
            Row(S,ONE_TEXT,"igc-signal",&[Text("anim-enough")]),
            Row(C,ONE_TEXT,"igc-wait-for",&[Text("anim-start")]),
            Row(C,FLOAT,"igc-wait",&[Bits(0.5f32.to_bits())]),
            Row(C,ZERO,"sullivan-flashlight-to-hand",&[]),
            Row(C,ONE_TEXT,"igc-wait-for",&[Text("stop-flashlight")]),
            Row(C,ONE_TEXT,"igc-wait-for",&[Text("anim-enough")]),
            Row(C,ONE_TEXT,"igc-signal",&[Text("put-away-anim")]),
            Row(S,ONE_TEXT,"igc-wait-for",&[Text("put-away-anim")]),
            Row(S,ONE_TEXT,"igc-signal",&[Text("put-away-ctrl")]),
            Row(S,OPEN,"igc-play-animation",&[Text(S),Text(CALENDAR_PUT_BACK),Bits(1f32.to_bits()),Bits(0),
                Symbol("get-spawner-locator"),Text(CALENDAR_AP)]),
            Row(C,ONE_TEXT,"igc-wait-for",&[Text("put-away-ctrl")]),
            Row(C,FLOAT,"igc-wait",&[Bits(0.5f32.to_bits())]),
            Row(C,ZERO,"sullivan-flashlight-to-waist",&[]),
        ];
        for ((index,row),spec) in cue.rows.iter().enumerate().zip(STOCK) {
            let Some(address)=spec.validate(dc,row)? else{return Ok(None)};
            addresses[index]=address;
        }
        Ok(Some(Self{remove_skill:addresses[0],nav:addresses[4],grab:addresses[6],
            put_back:addresses[17],hand:addresses[11],waist:addresses[20]}))
    }
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounts installed UC1 Calendar cue, two region callbacks and exact movement animation assets"]
fn uc1_calendar_flashlight_source_keeps_original_independent_tracks() -> Result<()> {
    use anyhow::Context;
    use crysirror_core::vfs::VfsProvider;
    let root=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc=Dc::default();
    dc.load(sid("igc-temple"),&std::fs::read(root.join("dc1/igc-temple.bin"))?)?;
    let receipt=CalendarSource::read(&dc)?.context("21 exact original Calendar rows")?;
    dc.load(sid("anim-sullivan"),&std::fs::read(root.join("dc1/anim-sullivan.bin"))?)?;
    assert_eq!(calendar_motion_autos(&dc)?,Some(0.4));
    let addresses=[receipt.remove_skill,receipt.nav,receipt.grab,receipt.put_back,receipt.hand,receipt.waist];
    assert!(addresses.into_iter().all(|i|i>0));
    let levels=crate::adapter::tests::installed_archive_at(&root,"uc1-calendar-regions","pak19.psarc")?;
    let p=crate::mesh::Loaded::read(levels.open("temple-1-ingame.pak")?.as_ref(),128*1024*1024)?;
    let mut calls=Vec::new();
    for region in p.directory.items.iter().filter(|x|x.kind=="REGION_TREE"){
        for row in crate::uc1_region::regions(&p,region.payload_offset as usize)?{
            if let Some(c)=CalendarContact::read(&mut dc,&p,&row)? {calls.push(c);}
        }
    }
    assert_eq!(calls,[CalendarContact::Enter,CalendarContact::StopPointing]);
    let parts=crate::adapter::tests::installed_archive_at(&root,"uc1-calendar-animations","actor20.psarc")?;
    let rig=crate::mesh::Loaded::read(parts.open("sullivan-amazon.pak")?.as_ref(),128*1024*1024)?;
    let rig=crate::skeleton::of_package(&rig)?.context("stock Sullivan rig")?;
    let bank=crate::mesh::Loaded::read(parts.open("anim-temple-1-new.pak")?.as_ref(),128*1024*1024)?;
    let mut clips=Vec::new();
    for expected in [CALENDAR_GRAB,CALENDAR_POINT,CALENDAR_POINT_IDLE,CALENDAR_PUT_BACK,CALENDAR_PUT_BACK_END] {
        let (name,at)=crate::anim::items(&bank).find(|(n,_)|*n==expected).with_context(||expected.to_owned())?;
        assert!(crate::anim::controller_clip_binds(&bank,at,&rig)?);
        let clip=crate::anim::decode(&bank,at,name,rig.animated)?;
        assert!(clip.unsupported.is_empty() && !clip.additive);
        if [CALENDAR_GRAB,CALENDAR_PUT_BACK].contains(&expected){assert!(!clip.ap_reference.is_empty());}
        clips.push((clip.frames,clip.fps,clip.looping));
    }
    eprintln!("Temple Calendar: distinct region receipts {calls:?}; six native action lambdas and authored clips {clips:?}");
    Ok(())
}
