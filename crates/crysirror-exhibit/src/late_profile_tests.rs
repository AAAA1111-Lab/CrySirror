// SPDX-License-Identifier: MPL-2.0
//! Synthetic checks for the late-resident and 2011 composite forms.
use super::*;
use crate::registers::{Limits, Registers};

fn regs() -> Result<Registers> {
    Registers::new(Some(Limits {
        regs: 2048,
        sys: 4864,
        cg: 1,
        sound: 1,
        scene: 1,
        strings: 256,
        characters: 0,
        locals: 20,
        messages: 64,
    }))
}

const LATE_AREA: &[u8] = b"5,8519936,0,8,,,,240,0,1440,1080,40,120,1200,800,0,0,0,0,12,0,16777215,\
-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,15633647,4210752,-1,0,-1,0,0x00404040;1;1;0x00404040;1;1,-1,0;0;0;0,\
A,33792,400,58,36,128,0,16777215,4210752,B,34049,400,28,26,128,0,16777215,4210752";

#[test]
fn late_area_frames_keep_their_type_and_reject_unmodelled_glyph_flags() -> Result<()> {
    let def = midori_message::AreaDefinition::parse_profile(LATE_AREA, true)?;
    assert!(format!("{def:?}").contains("Color { color: 0, level: 8, size: [1440, 1080] }"));
    // The 2011 resident admits only its single image-frame mode.
    assert!(midori_message::AreaDefinition::parse_profile(LATE_AREA, false).is_err());
    // 0x200 (param 0x20000) is outside the modelled flag set.
    let flagged = String::from_utf8_lossy(LATE_AREA).replacen("8519936", &(8519936 | 0x200).to_string(), 1);
    assert!(midori_message::AreaDefinition::parse_profile(flagged.as_bytes(), true).is_err());
    Ok(())
}

#[test]
fn exit_face_up_expands_cover_rebuild_and_timed_removal_in_native_order() -> Result<()> {
    let mut fields = vec!["1619001601", "700", "-1.0-699", "400", "0", "317", "0", "0", "1024", "576"];
    let actor = ["4", "3", "6", "16842752", "-1", "-12345", "0"];
    fields.extend(actor);
    for _ in 1..6 {
        fields.extend(["-1", "0", "0", "0", "0", "-12345", "-12345"]);
    }
    let records = exit_face_up_2011(fields.join(",").as_bytes())?;
    let ops: Vec<u16> = records.iter().map(|r| r.0).collect();
    assert_eq!(ops, [0x5e, 0x4a, 0xfff1, 0x25, 0x5f]);
    assert_eq!(records[1].2[..11], [317, 255, 0, 0, 0, 0, 0, 0, 0, 1024, 576]);
    assert_eq!(records[3].2, [4, 3, 6, 16842752, 255, -1, 0, -1, -12345, -12345, 0]);
    assert_eq!(records[4].3[0], b"700,400,0,*");
    // Every expansion record goes back through the ordinary decoder.
    let mut inline = inline_script_flags(3, Some(profile::Resident::Midori2011), &records)?;
    while inline.remaining > 0 {
        inline.next()?;
    }
    // A solid cover parses its RRGGBB colour as hexadecimal.
    fields[0] = "8389504"; // 0x800180: solid cover, clearAll, flag 0x100
    fields[2] = "ff0000.300";
    let solid = exit_face_up_2011(fields.join(",").as_bytes())?;
    assert!(solid[0].3[0].starts_with(b"1,700,0,255,"));
    Ok(())
}

#[test]
fn range_fill_writes_each_register_whose_condition_holds() -> Result<()> {
    let mut regs = regs()?;
    for i in 1000..=1003 {
        regs.set_local(i, 7)?;
    }
    late_numeric::RangeFill::parse(b"R1000,R1002,*,0")?.apply(&mut regs)?;
    assert_eq!([1000, 1002, 1003].map(|i| regs.read(registers::Value::Local(i)).unwrap()), [0, 0, 7]);
    regs.set_local(1001, 5)?;
    // R1001＝5 holds only for the register itself.
    late_numeric::RangeFill::parse(b"R1000,R1001,*\x81\x815,9")?.apply(&mut regs)?;
    assert_eq!(regs.read(registers::Value::Local(1000))?, 0);
    assert_eq!(regs.read(registers::Value::Local(1001))?, 9);
    assert!(late_numeric::RangeFill::parse(b"F0,F3,*,1").is_err());
    Ok(())
}

#[test]
fn face_sequences_apply_to_the_faces_defined_at_the_call() -> Result<()> {
    let mut catalog = character::Catalog::new(64);
    catalog.define(character::Definition::parse_late(b"4,80,1,A,,,,,,,,,,")?)?;
    let body = character_body::tests::payload_2011(4, 2);
    catalog.define_body_2011(character_body::Definition2011::parse(&body)?)?;
    catalog.set_face_sequence(4, -1, -1, 0, b"10[..]")?;
    assert_eq!(catalog.face_sequence(4, 2, 0, 0), Some(&b"10[..]"[..]));
    assert_eq!(catalog.face_sequence(4, 3, 0, 0), None);
    catalog.set_face_sequence(4, 2, 0, 5, b"x")?;
    assert_eq!(catalog.face_sequence(4, 2, 0, 5), None);
    Ok(())
}

#[test]
fn settings_call_admits_the_plain_loader_only() -> Result<()> {
    let path = settings_call(b"250,-1,0,0,0,0,res\\c\\settings.user.rnf")?;
    assert_eq!(path.relative(), "res/c/settings.user.rnf");
    assert!(settings_call(b"250,-1,1,0,0,0,x.rnf").is_err());
    assert!(settings_call(b"250,-1,0,7,0,0,x.rnf").is_err());
    Ok(())
}

#[test]
fn late_move_curves_end_on_target_and_split_where_native_does() -> Result<()> {
    use panel_animation::{Kind, Spec};
    let spec = Spec::parse_profile(Kind::Move, b"0,300,0,1,1011,0,-64,5,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1", true)?;
    assert!(format!("{spec:?}").contains("mode: 105"));
    assert!(Spec::parse_profile(Kind::Move, b"0,300,0,1,1011,0,-64,5,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1", false).is_err());
    Ok(())
}
