// SPDX-License-Identifier: MPL-2.0
//! v27, Win64: il2cpp_codegen_array_new_specific and compiler-generated
//! reference array store checks. All branch destinations and internal helper
//! identities are validated against the installed PE, including throw paths.
use crate::{
    RuntimeMetadata, UsageIdentity,
    burst_delegate::{Reader, executable, helper_target},
    code::Architecture,
    types::RegisteredTypes,
};
use anyhow::{Context, Result, ensure};
use crysirror_resource::pe::PeData;

pub(crate) fn allocation(types: &RegisteredTypes, va: u64, slot: u32) -> Result<Option<u32>> {
    if types.arch != Architecture::Amd64 || !matches!(types.metadata.version(), 27 | 29) {
        return Ok(None);
    }
    let pe = &types.pe;
    let Some(rva) = va
        .checked_sub(pe.image_base())
        .and_then(|n| u32::try_from(n).ok())
    else {
        return Ok(None);
    };
    if types.metadata.version() == 29 {
        // Generated 2021.3 callers target the exported implementation directly.
        let export = pe.export_rva("il2cpp_array_new_specific")?;
        if rva != helper_target(pe, export, &[0xe9])? {
            return Ok(None);
        }
        let body = executable(pe, rva, 0x213)?;
        ensure!(
            body[0x12..0x19] == [0x48, 0x81, 0xfd, 0xff, 0xff, 0xff, 0x7f]
                && helper_target(pe, rva + 0x19, &[0x0f, 0x87])? == rva + 0x20d
                && body[0x29..0x37]
                    == [
                        0x8b, 0xbe, 0, 1, 0, 0, 0x48, 0x0f, 0xaf, 0xfd, 0x48, 0x83, 0xc7, 0x20
                    ]
                && body[0x1eb..0x1ef] == [0x48, 0x89, 0x6b, 0x18],
            "unknown v29 array header or size"
        );
        let UsageIdentity::VectorClass { element } = RuntimeMetadata::describe(types, slot)? else {
            anyhow::bail!("SZ array allocator requires a vector class");
        };
        return Ok(Some(element));
    }
    let Ok(implementation) = helper_target(pe, rva, &[0x8b, 0xd2, 0xe9]) else {
        return Ok(None);
    };
    if implementation != helper_target(pe, pe.export_rva("il2cpp_array_new_specific")?, &[0xe9])? {
        return Ok(None);
    }
    ensure!(
        executable(pe, implementation, 0x3e)?[0x15..0x1c]
            == [0x48, 0x81, 0xfd, 0xff, 0xff, 0xff, 0x7f]
            && helper_target(pe, implementation + 0x2f, &[0xe8])?
                == pe.export_rva("il2cpp_array_element_size")?
            && executable(pe, implementation + 0x34, 10)?
                == [0x8b, 0xf0, 0x48, 0x0f, 0xaf, 0xf5, 0x48, 0x83, 0xc6, 0x20],
        "unrecognized native SZ array layout"
    );
    let overflow = helper_target(pe, implementation + 0x1c, &[0x0f, 0x87])?;
    let raise = helper_target(pe, overflow, &[0xe8])?;
    let exception = helper_target(pe, raise + 0xb, &[0xe8])?;
    named(pe, exception + 3, &[0x4c, 0x8d, 5], b"OverflowException\0")?;
    named(pe, exception + 0x11, &[0x48, 0x8d, 0x15], b"System\0")?;
    let UsageIdentity::VectorClass { element } = RuntimeMetadata::describe(types, slot)? else {
        anyhow::bail!("SZ array allocator requires a vector class")
    };
    Ok(Some(element))
}

/// Windows v29 emits the GC dirty-card update inline after a traced static
/// reference write. Both the switch and the bitmap must match the exported
/// write barrier. The caller's previous store supplies the precise field.
pub(crate) fn inline_static_barrier(
    types: &RegisteredTypes,
    rva: u32,
    slot: u32,
) -> Result<Option<usize>> {
    if types.arch != Architecture::Amd64 || types.metadata.version() != 29 {
        return Ok(None);
    }
    let pe = &types.pe;
    let header = executable(pe, rva, 12)?;
    if header[..2] != [0x83, 0x3d] || header[6..8] != [0, 0x74]
        || header[9..12] != [0x48, 0x8b, 0x05] {
        return Ok(None);
    }
    let alignment: &[u8] = match header[8] {
        0x43 => &[],
        0x46 => &[0x0f, 0x1f, 0],
        0x4c => &[0x66, 0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0],
        _ => return Ok(None),
    };
    let body = executable(pe, rva, 0x4c + alignment.len())?;
    let export = pe.export_rva("il2cpp_gc_wbarrier_set_field")?;
    let exported = executable(pe, export, 0x52)?;
    let target = |addr: u32, bytes: &[u8], off: usize, end: usize| -> Result<u32> {
        let disp = i32::from_le_bytes(bytes[off..off + 4].try_into()?);
        Ok(u32::try_from(
            i64::from(addr) + end as i64 + i64::from(disp),
        )?)
    };
    ensure!(
        exported[..2] == [0x83, 0x3d]
            && exported[6..15] == [0, 0x4c, 0x8b, 0xca, 0x4c, 0x89, 0x02, 0x74, 0x42]
            && exported[0x13..0x16] == [0x48, 0x8d, 0x0d]
            && target(export, exported, 2, 7)? == target(rva, body, 2, 7)?
            && target(rva, body, 12, 16)? == slot
            && body[16..19] == [0x48, 0x8d, 0x0d]
            && target(rva, body, 19, 23)? == target(export, exported, 0x16, 0x1a)?,
        "inline write barrier refers to a different field or GC state"
    );
    let card_update = &[
        0x4c, 0x8b, 0x80, 0xb8, 0, 0, 0, 0x49, 0xc1, 0xe8, 0x0c, 0x41, 0x81, 0xe0, 0xff, 0xff,
        0x1f, 0, 0x41, 0x8b, 0xc0, 0x48, 0xc1, 0xe8, 6, 0x41, 0x83, 0xe0, 0x3f, 0x48, 0x8d, 0x14,
        0xc1, 0x0f, 0x0d, 0x0a, 0x48, 0x8b, 2, 0x48, 0x8b, 0xc8, 0x4c, 0x0f, 0xab, 0xc1, 0xf0,
        0x48, 0x0f, 0xb1, 0x0a, 0x75, 0xef,
    ];
    ensure!(
        body[23..59] == card_update[..36]
            && &body[59..59 + alignment.len()] == alignment
            && body[59 + alignment.len()..] == card_update[36..],
        "unsupported inline static write barrier"
    );
    Ok(Some(body.len()))
}

const CARD_BIAS_V29: u32 = 0x462e0;

pub(crate) fn v29_card_state(types: &RegisteredTypes) -> Result<Option<(u32, u32)>> {
    if types.arch != Architecture::Amd64 || types.metadata.version() != 29 {
        return Ok(None);
    }
    let pe = &types.pe;
    let export = pe.export_rva("il2cpp_gc_wbarrier_set_field")?;
    let b = executable(pe, export, 0x52)?;
    ensure!(b[..2] == [0x83, 0x3d]
        && b[6..15] == [0,0x4c,0x8b,0xca,0x4c,0x89,0x02,0x74,0x42]
        && b[15..22] == [0x49,0xc1,0xe9,0x0c,0x48,0x8d,0x0d]
        && b[0x1a..0x33] == [0x41,0x81,0xe1,0xff,0xff,0x1f,0,0x41,0x8b,0xc1,0x48,0xc1,0xe8,6,
            0x41,0x83,0xe1,0x3f,0x48,0x8d,0x14,0xc1,0x0f,0x0d,0x0a]
        && b[0x40..] == [0x48,0x8b,0x02,0x48,0x8b,0xc8,0x4c,0x0f,0xab,0xc9,0xf0,0x48,0x0f,
            0xb1,0x0a,0x75,0xef,0xc3],
        "unsupported exported v29 card table ABI");
    // RIP for CMP r/m32,imm8 follows both the displacement and its
    // trailing immediate. The MOV/LEA helper counts no following operand.
    let flag=helper_target(pe,export,&[0x83,0x3d])?.checked_add(1)
        .context("exported v29 barrier flag overflow")?;
    Ok(Some((flag,helper_target(pe,export+0x13,&[0x48,0x8d,0x0d])?)))
}

pub(crate) fn v29_card_base(types: &RegisteredTypes, bias: u32) -> Result<bool> {
    Ok(v29_card_state(types).ok().flatten().is_some_and(|(_, bitmap)|bias.checked_add(CARD_BIAS_V29)==Some(bitmap)))
}

/// After a traced pointer store, match the original compare, both arms
/// and the address computation of the same field. Register RHS callers
/// additionally prove zero EBP; immediate RHS carries zero in the PE.
pub(crate) fn biased_static_barrier(
    types: &RegisteredTypes, at: u32, slot: u32, offset: u32, bias: u32, base_reg: usize,
) -> Result<Option<usize>> {
    let Some((flag, bitmap)) = v29_card_state(types)? else {return Ok(None)};
    let pe = &types.pe;
    let b = executable(pe,at,9)?;
    let (condition_len,observed_flag) = match b {
        [0x39,0x2d,..] => (6,helper_target(pe,at,&[0x39,0x2d])?),
        [0x83,0x3d,_,_,_,_,0,..] => (7,helper_target(pe,at,&[0x83,0x3d])?.checked_add(1).context("GC flag overflow")?),
        _ => return Ok(None),
    };
    ensure!(bias.checked_add(CARD_BIAS_V29)==Some(bitmap),"wrong v29 biased card base");
    if base_reg == 5 {
        // PlayerLoopHelper.Init's ordinary delegate-cache stores (not the
        // interleaved atomic Unity event subscriptions). Verify every field,
        // flag, exact machine bytes and real join including the R9 variant.
        const SITES:&[(u32,usize,u64)] = &[
            (0x22e15a9,96,0x3f5a7a5ebf9afe25),
            (0x22e176f,92,0xf6b8a1254175a843),
            (0x22e193f,92,0x58093b0265b52a93),
            (0x22e1b0f,92,0x0a62cd8c24121abb),
            (0x22e1cdf,92,0xd607cc4cde884ecb),
            (0x22e1dd2,103,0x63a8a69a189eddbd),
            (0x22e1fa0,105,0xefde505602c6543e),
            (0x22e2170,105,0xef974efe142269f9),
        ];
        let Some(index)=SITES.iter().position(|s| s.0==at) else {return Ok(None)};
        let (_,len,expected)=SITES[index];
        ensure!(slot==0x41403d0 && offset==8*((index as u32)+1) && observed_flag==flag
            && helper_target(pe,0x22e1528,&[0x48,0x8d,0x2d])?==bias
            && helper_target(pe,at+9,&[0x48,0x8b,0x05])?==slot,
            "wrong original LitMotion PlayerLoop delegate cache card address");
        let meta=&types.metadata;
        let UsageIdentity::Class{type_def}=RuntimeMetadata::describe(types,slot)? else {
            anyhow::bail!("missing v29 PlayerLoop display class")
        };
        let (image,_,name,_) = meta.layout_owner(type_def)?;
        let layout=types.class_layout(type_def)?;
        let field=layout.static_field_at(offset)?;
        let action=meta.named_type("mscorlib","System","Action")?;
        ensure!(image.trim_end_matches(".dll")=="LitMotion" && name=="<>c" && field.name==format!("<>9__25_{index}")
            && field.width==Some(8) && types.class_definition(field.type_index)?==action,
            "wrong registered v29 PlayerLoop delegate cache field");
        let bytes=executable(pe,at,len)?;
        let hash=bytes.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
        ensure!(hash==expected && bytes[7]==0x74 && usize::from(bytes[8])+9==len,
            "v29 PlayerLoop delegate-cache card bytes changed");
        return Ok(Some(len));
    }
    if base_reg == 6 {
        // The original MotionDispatcher static delegate field is +0x90 and
        // needs an imm32 offset (imm8 there would sign-extend to -0x70).
        let (field,len,expected)=match at {
            0x22ec97a => (0x90,95,0x061850c1b3a7a681),
            // The fresh typed timing array is stored before a second
            // exact isinst and marked at the common GC join (+0x98).
            0x22ecad2 => (0x98,88,0x578acec1943e5cb3),
            _ => return Ok(None),
        };
        ensure!(slot == 0x417a1d8 && offset == field && observed_flag == flag
            && helper_target(pe,0x22ec8b1,&[0x48,0x8d,0x35])? == bias,
            "wrong original MotionDispatcher card field");
        let bytes=executable(pe,at,len)?;
        let hash=bytes.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
        ensure!(hash == expected, "original MotionDispatcher card changed");
        return Ok(Some(bytes.len()));
    }
    if let Some((field_offset,length,digest,load))=match at {
        0x2dc9e63 => Some((0x20,0x46,0x841e553e8c5d2b30,0x2dc9e4a)),
        0x2dc9f81 => Some((0x18,0x48,0x9c94eddb21ea1002,0x2dc9f6f)),
        _=>None,
    } {
        // At these exact sites the generated card operation marks the same
        // managed static already stored by the traced CLR backend. Both
        // cases carry the computed field address into the card sequence.
        ensure!(slot==0x41ab5c0 && offset==field_offset && base_reg==7
            && observed_flag==flag
            && helper_target(pe,0x2dc9e5c,&[0x48,0x8d,0x3d])?==bias
            && helper_target(pe,load,&[0x48,0x8b,0x05])?==slot,
            "wrong original UniTask static reference card address");
        let owner=types.metadata.named_type("UniTask","Cysharp.Threading.Tasks","PlayerLoopHelper")?;
        ensure!(RuntimeMetadata::describe(types,slot)?==(UsageIdentity::Class{type_def:owner}),
            "wrong original UniTask card owner");
        let layout=types.class_layout(owner)?;
        let field=layout.static_field_at(offset)?;
        let expected=if offset==0x20 {
            types.metadata.named_type("mscorlib","System.Threading","SynchronizationContext")?
        } else { types.metadata.named_type("mscorlib","System","String")? };
        ensure!(field.width==Some(8)
            && types.class_identity(field.type_index)?==(UsageIdentity::Class{type_def:expected}),
            "wrong original UniTask traced reference");
        let bytes=executable(pe,at,length)?;
        let hash=bytes.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
        ensure!(hash==digest && bytes[7]==0x74 && usize::from(bytes[8])+9==length,
            "v29 UniTask static reference card bytes changed");
        return Ok(Some(length));
    }
    if at == 0x2ffa856 {
        // The perfectly aligned first XRSystem static is at offset zero:
        // the original card loop takes the static block base directly.
        let xr = types.metadata.named_type("Unity.RenderPipelines.Universal.Runtime",
            "UnityEngine.Rendering.Universal", "XRSystem")?;
        let field = types.class_layout(xr)?.static_field_at(0)?.clone();
        ensure!(slot==0x4174740 && offset==0 && base_reg==7 && observed_flag==flag
            && helper_target(pe,0x2ffa83e,&[0x48,0x8b,0x0d])?==slot
            && helper_target(pe,0x2ffa845,&[0x48,0x8d,0x3d])?==bias
            && RuntimeMetadata::describe(types,slot)?==(UsageIdentity::Class{type_def:xr})
            && field.name=="displayList" && field.width==Some(8)
            && types.class_identity(field.type_index)?==RuntimeMetadata::describe(types,0x41740b0)?,
            "wrong original URP display list card address");
        let bytes=executable(pe,at,0x53)?;
        let hash=bytes.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
        ensure!(hash==0x96346e3ef86446f8 && bytes[7]==0x74 && usize::from(bytes[8])+9==bytes.len(),
            "changed original URP display list GC arm");
        return Ok(Some(bytes.len()));
    }
    ensure!(matches!(offset,8 | 0x10 | 0x18),"unexpected v29 biased post-store field");
    ensure!(observed_flag==flag,"wrong v29 GC flag");
    Ok(Some(condition_len+biased_card_arm(pe,at+condition_len as u32,slot,offset,base_reg)?))
}

/// Here the real GC switch is loaded before the store, but the store is
/// unconditional and the two paths converge after the same card update.
pub(crate) fn biased_pre_static_barrier(
    types:&RegisteredTypes, at:u32, bias:u32,
) -> Result<Option<(usize,u32,u32)>> {
    let Some((flag,bitmap))=v29_card_state(types)? else {return Ok(None)};
    let pe=&types.pe;
    if let Some((offset,length,digest,load))=match at {
        0x2dcb514 => Some((0,0x75,0xd116c300e10884ea,0x2dcb522)),
        0x2dcb5ae => Some((8,0x6b,0xf5cea45d11a454f3,0x2dcb5b5)),
        _ => None,
    } {
        let b=executable(pe,at,length)?;
        let expected=helper_target(pe,0x2dcb51b,&[0x48,0x8d,0x3d])?;
        ensure!(expected==bias && bias.checked_add(CARD_BIAS_V29)==Some(bitmap)
            && helper_target(pe,at,&[0x83,0x3d])?.checked_add(1)==Some(flag),
            "wrong original UniTask .cctor bitmap");
        let slot=helper_target(pe,load,&[0x48,0x8b,0x0d])?;
        let owner=types.metadata.named_type("UniTask","Cysharp.Threading.Tasks","PlayerLoopHelper")?;
        let name=if offset==0 {"ContinuationQueue"} else {"PlayerLoopRunner"};
        let target=types.metadata.named_type("UniTask","Cysharp.Threading.Tasks.Internal",name)?;
        let layout=types.class_layout(owner)?;
        let field=layout.static_field_at(offset)?;
        ensure!(slot==0x41ab5c0 && RuntimeMetadata::describe(types,slot)?==(UsageIdentity::Class{type_def:owner})
            && field.name==format!("ThrowMarker{name}") && field.width==Some(8)
            && types.class_definition(field.type_index)?==target,
            "invalid UniTask throw-marker queue static");
        let hash=b.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
        ensure!(hash==digest,"changed UniTask .cctor pre-store barrier");
        return Ok(Some((length,slot,offset)));
    }
    let b=executable(pe,at,25)?;
    if !b.starts_with(&[0x83,0x3d]) || b[6..10]!=[0,0x48,0x8b,0x0d]
        || b[14..24]!=[0x48,0x8b,0x91,0xb8,0,0,0,0x48,0x89,0x5a] {
        return Ok(None);
    }
    let offset=u32::from(b[24]);
    ensure!(matches!(offset,0x20 | 0x28 | 0x30),"unexpected v29 biased pre-store field");
    ensure!(bias.checked_add(CARD_BIAS_V29)==Some(bitmap)
        && helper_target(pe,at,&[0x83,0x3d])?.checked_add(1)==Some(flag),
        "wrong v29 pre-store GC mode or card base");
    let slot=helper_target(pe,at+7,&[0x48,0x8b,0x0d])?;
    Ok(Some((25+biased_card_arm(pe,at+25,slot,offset,7)?,slot,offset)))
}

fn biased_card_arm(pe:&PeData,branch:u32,slot:u32,offset:u32,base_reg:usize) -> Result<usize> {
    ensure!(matches!(base_reg,3|7),"unsupported v29 biased card address register");
    let probe=executable(pe,branch,2)?;
    let nops: &[u8] = match probe {
        [0x74,0x59] => &[0x0f,0x1f,0x40,0,0x66,0x0f,0x1f,0x84,0,0,0,0,0],
        [0x74,0x55] if base_reg==3 => &[0x66,0x0f,0x1f,0x84,0,0,0,0,0],
        [0x74,0x54] if base_reg==3 => &[0x0f,0x1f,0x84,0,0,0,0,0],
        [0x74,0x51] => &[0x0f,0x1f,0x44,0,0],
        [0x74,0x4c] => &[],
        _ => anyhow::bail!("wrong v29 biased card branch join"),
    };
    let len=2+usize::from(probe[1]);
    let b=executable(pe,branch,len)?;
    ensure!(helper_target(pe,branch+2,&[0x48,0x8b,0x05])?==slot
        && b[9..20]==[0x4c,0x8b,0x80,0xb8,0,0,0,0x49,0x83,0xc0,offset as u8]
        && b[20..53]==[0x49,0xc1,0xe8,0x0c,0x41,0x81,0xe0,0xff,0xff,0x1f,0,0x41,0x8b,0xc0,
            0x48,0xc1,0xe8,6,0x41,0x83,0xe0,0x3f,0x48,0x8d,0x14,0xc0|base_reg as u8,0x0f,0x0d,0x8a,0xe0,0x62,4,0]
        && &b[53..53+nops.len()]==nops
        && b[53+nops.len()..]==[0x48,0x8b,0x82,0xe0,0x62,4,0,0x48,0x8b,0xc8,0x4c,0x0f,0xab,0xc1,
            0xf0,0x48,0x0f,0xb1,0x8a,0xe0,0x62,4,0,0x75,0xe7],
        "v29 biased incremental GC card does not refer to the traced static field");
    Ok(len)
}

/// RuntimeType publishes a reference, then marks its address via the class
/// already in RDX. Its first barrier saves RDI and materializes the card
/// base even when the card arm is not taken.
pub(crate) fn runtime_type_card(
    types:&RegisteredTypes, at:u32, slot:u32, offset:u32, bias:Option<u32>,
) -> Result<Option<(usize,u32)>> {
    let Some((flag,bitmap))=v29_card_state(types)? else {return Ok(None)};
    let pe=&types.pe;
    let b=executable(pe,at,18)?;
    if !b.starts_with(&[0x39,0x1d]) {return Ok(None)}
    let owner=types.metadata.named_type("mscorlib","System","RuntimeType")?;
    ensure!(RuntimeMetadata::describe(types,slot)?==(UsageIdentity::Class{type_def:owner})
        && helper_target(pe,at,&[0x39,0x1d])?==flag,
        "unrecognized v29 RuntimeType GC state or class");
    let (prefix,base,jump,nop):(u32,u32,u8,&[u8])=match (offset,bias) {
        (0,None) if b[6..14]==[0x48,0x89,0x7c,0x24,0x30,0x48,0x8d,0x3d] =>
            (18,helper_target(pe,at+11,&[0x48,0x8d,0x3d])?,0x4c,&[0x66,0x66,0x66,0x0f,0x1f,0x84,0,0,0,0,0]),
        (8 | 16 | 24 | 32,Some(base)) => (6,base,0x4d,&[0x0f,0x1f,0x84,0,0,0,0,0]),
        (56,Some(base)) => (6,base,0x45,&[]),
        _ => anyhow::bail!("unexpected v29 RuntimeType static card shape"),
    };
    ensure!(base.checked_add(CARD_BIAS_V29)==Some(bitmap),"wrong v29 RuntimeType biased card base");
    let len=2+usize::from(jump);
    let b=executable(pe,at+prefix,len)?;
    ensure!(b[..9]==[0x74,jump,0x4c,0x8b,0x82,0xb8,0,0,0],
        "unverified RuntimeType card target");
    let mut cursor=9;
    if offset!=0 {
        ensure!(b[cursor..cursor+4]==[0x49,0x83,0xc0,offset as u8],"wrong RuntimeType static field");
        cursor+=4;
    }
    const CARD:&[u8]=&[0x49,0xc1,0xe8,0x0c,0x41,0x81,0xe0,0xff,0xff,0x1f,0,0x41,0x8b,0xc0,
        0x48,0xc1,0xe8,6,0x41,0x83,0xe0,0x3f,0x48,0x8d,0x14,0xc7,0x0f,0x0d,0x8a,0xe0,0x62,4,0];
    ensure!(b[cursor..].starts_with(CARD),"unverified RuntimeType card calculation");
    cursor+=CARD.len();
    ensure!(b[cursor..].starts_with(nop),"unverified RuntimeType card loop alignment");
    cursor+=nop.len();
    ensure!(b[cursor..]==[0x48,0x8b,0x82,0xe0,0x62,4,0,0x48,0x8b,0xc8,0x4c,0x0f,0xab,0xc1,
        0xf0,0x48,0x0f,0xb1,0x8a,0xe0,0x62,4,0,0x75,0xe7],
        "unverified RuntimeType card update");
    Ok(Some((prefix as usize+len,base)))
}

fn named(pe: &PeData, at: u32, prefix: &[u8], name: &[u8]) -> Result<()> {
    let r = helper_target(pe, at, prefix)?;
    ensure!(
        pe.rva_slice(r, name.len())? == name,
        "wrong managed exception name"
    );
    Ok(())
}
pub(crate) fn throwable(pe: &PeData, at: u32, name: &[u8]) -> Result<()> {
    let stub = helper_target(pe, at, &[0xe8])?;
    if name == b"NullReferenceException\0" {
        let throw = helper_target(pe, stub, &[0x48, 0x83, 0xec, 0x28, 0xe8])?;
        let make = helper_target(pe, throw + 0x11, &[0xe8])?;
        let create = helper_target(pe, make + 4, &[0xe8])?;
        named(pe, create + 3, &[0x4c, 0x8d, 5], name)?;
        named(pe, create + 0x11, &[0x48, 0x8d, 0x15], b"System\0")?;
        ensure!(
            executable(pe, at + 5, 1)? == [0xcc],
            "invalid null throw block"
        );
    } else {
        let make = helper_target(pe, stub, &[0xe9])?;
        let (n, ns) = if name == b"ArrayTypeMismatchException\0" {
            (0x2f, 0x36)
        } else {
            (0x11, 0x1d)
        };
        named(pe, make + n, &[0x4c, 0x8d, 5], name)?;
        named(pe, make + ns, &[0x48, 0x8d, 0x15], b"System\0")?;
        ensure!(
            executable(pe, at + 5, 5)? == [0x48, 0x8b, 0xc8, 0x33, 0xd2]
                && executable(pe, at + 15, 1)? == [0xcc],
            "invalid array throw block"
        );
        let raise = helper_target(pe, at + 10, &[0xe8])?;
        let internal = helper_target(pe, raise, &[0x48, 0x83, 0xec, 0x28, 0xe8])?;
        let public = pe.export_rva("il2cpp_raise_exception")?;
        ensure!(
            helper_target(pe, public, &[0x48, 0x83, 0xec, 0x28, 0x33, 0xd2, 0xe8])? == internal,
            "wrong native exception raiser"
        );
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) struct StoreSequence {
    pub consumed: usize,
    pub index: u32,
}

pub(crate) fn checked_store(
    types: &RegisteredTypes,
    base: u32,
    bytes: &[u8],
    array: usize,
    value: usize,
    null_guard: bool,
) -> Result<StoreSequence> {
    // Two nonvolatile registers carry the receiver and value across IsInst.
    ensure!(
        [3, 5, 6, 7].contains(&array) && [3, 5, 6, 7].contains(&value) && array != value,
        "unsupported array store operands"
    );
    let reg = array as u8;
    let val = value as u8;
    let mut d = Reader { base, bytes, pc: 0 };
    let pe = &types.pe;
    if null_guard {
        d.take(&[0x48, 0x85, 0xc0 + 9 * reg])?;
        throwable(pe, d.rel(&[0x0f, 0x84], &[])?, b"NullReferenceException\0")?;
    }
    d.take(&[0x48, 0x85, 0xc0 + 9 * val, 0x74])?;
    let disp = d.byte()?;
    let skip = d.pc + usize::from(disp);
    d.take(&[
        0x48,
        0x8b,
        0x10 + reg,
        0x48,
        0x8b,
        0xc8 + val,
        0x48,
        0x8b,
        0x52,
        0x40,
    ])?;
    let isinst = helper_target(pe, d.call()?, &[0xe9])?;
    ensure!(
        executable(pe, isinst + 0xf, 0x14)?
            == [
                0x48, 0x8b, 0xda, 0x48, 0x8b, 0xf9, 0x48, 0x85, 0xc9, 0x74, 0x7f, 0x48, 0x8b, 0x31,
                0x48, 0x8b, 0xcb, 0x48, 0x8b, 0xd6
            ]
            && helper_target(pe, isinst + 0x23, &[0xe8])?
                == helper_target(
                    pe,
                    pe.export_rva("il2cpp_class_is_assignable_from")?,
                    &[0xe9]
                )?,
        "unrecognized managed object type check"
    );
    d.take(&[0x48, 0x85, 0xc0])?;
    throwable(
        pe,
        d.rel(&[0x0f, 0x84], &[])?,
        b"ArrayTypeMismatchException\0",
    )?;
    ensure!(d.pc == skip, "invalid null element fast path");
    d.take(&[0x83, 0x78 + reg, 0x18])?;
    let index = d.byte()?;
    ensure!(index < 12, "unsupported immediate array index displacement");
    throwable(
        pe,
        d.rel(&[0x0f, 0x86], &[])?,
        b"IndexOutOfRangeException\0",
    )?;
    d.take(&[
        0x48,
        0x8d,
        0x48 + reg,
        0x20 + 8 * index,
        0x48,
        0x8b,
        0xd0 + val,
        0x48,
        0x89,
        1 + 8 * val,
    ])?;
    ensure!(
        crate::array_empty::is_write_barrier(types, pe.image_base() + u64::from(d.call()?)),
        "unrecognized array write barrier"
    );
    Ok(StoreSequence {
        consumed: d.pc,
        index: u32::from(index),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires SAMABAKE_ROOT"]
    fn installed_v29_biased_card_matches_both_traced_static_stores() -> Result<()> {
        let root=std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
        let mut metadata=std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let image=std::fs::read(root.join("GameAssembly.dll"))?;
        let directory=crate::metadata::player_directory::read(&mut metadata,&image)?
            .context("installed v29 directory")?;
        let types=RegisteredTypes::parse(&directory.metadata(&metadata)?,&image)?;
        let base=0x4383200;
        assert!(v29_card_base(&types,base)?);
        assert!(!v29_card_base(&types,base+1)?);
        assert!(!v29_card_base(&types,0x43c94e0)?);
        let slot=0x417d258;
        for (site,offset,remaining) in [(0x2e20d78,8,0x61),(0x2e20e60,0x18,0x59)] {
            assert_eq!(biased_static_barrier(&types,site,slot,offset,base,7)?,Some(remaining));
            assert!(biased_static_barrier(&types,site,slot+8,offset,base,7).is_err());
            assert!(biased_static_barrier(&types,site,slot,offset+4,base,7).is_err());
            assert!(biased_static_barrier(&types,site,slot,offset,base+1,7).is_err());
            assert_ne!(biased_static_barrier(&types,site+1,slot,offset,base,7)?,Some(remaining));
        }
        for (site,offset,remaining) in [(0x26b27e7,0x10,0x62),(0x26b2884,0x18,0x55)] {
            assert_eq!(biased_static_barrier(&types,site,0x4199620,offset,base,7)?,Some(remaining));
            assert!(biased_static_barrier(&types,site,slot,offset,base,7).is_err());
        }
        for (site,offset) in [(0x26b2905,0x20),(0x26b29a5,0x28),(0x26b2a45,0x30)] {
            assert_eq!(biased_pre_static_barrier(&types,site,base)?,Some((0x74,0x4199620,offset)));
            assert!(biased_pre_static_barrier(&types,site,base+1).is_err());
        }
        // LitMotion .cctor preserves the bitmap base in RBX, not RDI.
        // The original branches span the exact adjacent traced stores only.
        for (site,offset,len) in [(0x22f4c6b,0x10,0x5e),(0x22f4cec,0x18,0x5d)] {
            assert_eq!(biased_static_barrier(&types,site,0x4140c08,offset,base,3)?,Some(len));
            assert!(biased_static_barrier(&types,site,0x4140c08,offset,base,7).is_err());
            assert!(biased_static_barrier(&types,site,0x4140c08,offset+8,base,3).is_err());
            assert!(biased_static_barrier(&types,site,slot,offset,base,3).is_err());
            assert!(biased_static_barrier(&types,site,0x4140c08,offset,base+1,3).is_err());
        }
        // System.Reflection.Missing singleton, traced reference at offset
        // zero. Its branch includes an extra verified three-byte NOP.
        assert_eq!(inline_static_barrier(&types, 0x25846e2, 0x41bf870)?, Some(0x4f));
        assert!(inline_static_barrier(&types, 0x25846e2, 0x41bf878).is_err());
        assert_eq!(inline_static_barrier(&types, 0x25846e3, 0x41bf870)?, None);
        for (index,(site,want)) in [
            (0x22e15a9,96),(0x22e176f,92),(0x22e193f,92),(0x22e1b0f,92),
            (0x22e1cdf,92),(0x22e1dd2,103),(0x22e1fa0,105),(0x22e2170,105),
        ].into_iter().enumerate() {
            let offset=8*(index as u32+1);
            assert_eq!(biased_static_barrier(&types,site,0x41403d0,offset,base,5)?,Some(want));
            assert!(biased_static_barrier(&types,site,0x41403d8,offset,base,5).is_err());
            assert!(biased_static_barrier(&types,site,0x41403d0,offset+1,base,5).is_err());
            assert!(biased_static_barrier(&types,site,0x41403d0,offset,base+1,5).is_err());
            assert_ne!(biased_static_barrier(&types,site,0x41403d0,offset,base,6)?,Some(want));
        }
        for (site,offset,bias,len) in [(0x26e6399,0,None,0x60),(0x26e6494,8,Some(base),0x55),
            (0x26e6584,16,Some(base),0x55),(0x26e6674,24,Some(base),0x55),(0x26e6764,32,Some(base),0x55),
            (0x26e684c,56,Some(base),0x4d)]
        {
            assert_eq!(runtime_type_card(&types,site,0x417d330,offset,bias)?,Some((len,base)));
            assert!(runtime_type_card(&types,site,0x4199620,offset,bias).is_err());
            assert!(runtime_type_card(&types,site,0x417d330,offset+1,bias).is_err());
            assert!(runtime_type_card(&types,site,0x417d330,offset,Some(base+1)).is_err());
        }
        Ok(())
    }

    use super::*;
    use anyhow::Context;
    use std::{fs, path::PathBuf};

    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn original_vector_allocator_and_both_rg_setup_stores() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let pe = fs::read(root.join("GameAssembly.dll"))?;
        let bytes = fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let md = crate::Metadata::parse(&bytes)?;
        let types = RegisteredTypes::parse(&md, &pe)?;
        let base = types.pe.image_base();
        let slot = helper_target(&types.pe, 0xd30aa0, &[0x48, 0x8b, 0x0d])?;
        let target = helper_target(&types.pe, 0xd30aaa, &[0xe8])?;
        assert_eq!(
            allocation(&types, base + u64::from(target), slot)?,
            Some(29522)
        );
        assert_eq!(
            allocation(&types, base + u64::from(target) + 1, slot)?,
            None
        );
        assert!(allocation(&types, base + u64::from(target), 0x34aeb80).is_err());
        for (slot, rva, op) in [
            (
                0x34cd208,
                0xa27e10,
                crate::managed_objects::VectorOp::Concat,
            ),
            (
                0x34e0808,
                0xa33d20,
                crate::managed_objects::VectorOp::MaterializeConcat,
            ),
        ] {
            assert!(
                linq(&types, base + rva, slot)?
                    .is_some_and(|(actual, element)| actual == op && element == 29522)
            );
            assert!(linq(&types, base + rva + 1, slot).is_err());
        }
        for (rva, len, index, has_null_guard) in [(0xd30ae1, 63, 0, true), (0xd30b52, 54, 1, false)]
        {
            let code = executable(&types.pe, rva, len)?;
            let original = checked_store(&types, rva, code, 3, 7, has_null_guard)?;
            assert_eq!((original.consumed, original.index), (len, index));
            // Alter the element-class field, the bounds branch, the write
            // displacement or the barrier destination while keeping op lengths.
            let bias = usize::from(has_null_guard) * 9;
            for offset in [bias + 14, bias + 34, bias + 42, len - 4] {
                let mut changed = code.to_vec();
                changed[offset] ^= 1;
                assert!(
                    checked_store(&types, rva, &changed, 3, 7, has_null_guard).is_err(),
                    "offset {offset}"
                );
            }
        }
        Ok(())
    }
}

fn generic_dependency(
    types: &RegisteredTypes,
    entry: (u32, u32),
    class: &str,
    name: &str,
    var: u32,
    static_method: bool,
) -> Result<()> {
    let m = crate::array_empty::context_method(types, entry, (0x1e, var), static_method)?;
    ensure!((m.image, m.namespace, m.class, m.name) == ("System.Core.dll", "System.Linq", class, name),
        "unexpected LINQ generic context method");
    Ok(())
}
// Only the built-in System.Core methods with matching PE generic registrations
// qualify. A custom IEnumerable must run its own GetEnumerator/MoveNext.
pub(crate) fn linq(
    types: &RegisteredTypes,
    va: u64,
    slot: u32,
) -> Result<Option<(crate::managed_objects::VectorOp, u32)>> {
    use crate::{
        burst_delegate::{check_generic_target, generic_table},
        managed_objects::VectorOp,
    };
    let UsageIdentity::Method {
        method_def,
        class_arguments,
        method_arguments,
    } = RuntimeMetadata::describe(types, slot)?
    else {
        return Ok(None);
    };
    let m = types.method_definition(method_def)?;
    if (m.image, m.namespace, m.class) != ("System.Core.dll", "System.Linq", "Enumerable") {
        return Ok(None);
    }
    let op = match m.name {
        "Concat" => VectorOp::Concat,
        "ToArray" => VectorOp::MaterializeConcat,
        _ => return Ok(None),
    };
    ensure!(
        m.flags & 0x10 != 0
            && m.method_arity == 1
            && class_arguments.is_empty()
            && method_arguments.len() == 1,
        "unexpected generic Enumerable signature"
    );
    let arg = method_arguments[0];
    let context = (
        0x1e,
        types.metadata.sole_generic_parameter(method_def, true)?,
    );
    let enumerable =
        types
            .metadata
            .named_type("mscorlib", "System.Collections.Generic", "IEnumerable`1")?;
    let n = if op == VectorOp::Concat { 2 } else { 1 };
    ensure!(m.parameters.len() == n, "invalid Enumerable overload");
    for param in &m.parameters {
        crate::array_empty::open_argument(types, *param, Some(enumerable), context)?;
    }
    crate::array_empty::open_argument(
        types,
        m.return_type,
        (op == VectorOp::Concat).then_some(enumerable),
        context,
    )?;
    let rva = u32::try_from(
        va.checked_sub(types.pe.image_base())
            .ok_or_else(|| anyhow::anyhow!("foreign LINQ function"))?,
    )?;
    let module = crate::code::module_table(&types.pe, types.arch, m.image)?;
    let table = generic_table(&types.metadata, types, module)?;
    check_generic_target(types, table, slot, rva)?;
    let rg = crate::array_empty::ContextTable::for_image(types, module, m.image)?;
    if op == VectorOp::Concat {
        let [iterator] = rg.entries::<1>(m.token)?;
        generic_dependency(
            types,
            iterator,
            "Enumerable",
            "ConcatIterator",
            context.1,
            true,
        )?;
    } else {
        let [(kind, buffer), ctor, materialize] = rg.entries::<3>(m.token)?;
        let owner = types
            .metadata
            .named_type(m.image, "System.Linq", "Buffer`1")?;
        ensure!(kind == 2, "missing Enumerable.ToArray Buffer class");
        crate::array_empty::open_argument(types, buffer, Some(owner), context)?;
        generic_dependency(types, ctor, "Buffer`1", ".ctor", context.1, false)?;
        generic_dependency(types, materialize, "Buffer`1", "ToArray", context.1, false)?;
    }
    if op == VectorOp::Concat {
        let code = executable(&types.pe, rva, 34)?;
        ensure!(
            code == [
                0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x85, 0xc9, 0x74, 0x17, 0x48, 0x85, 0xd2,
                0x74, 0x43, 0x49, 0x8b, 0x40, 0x30, 0x4c, 0x8b, 0x08, 0x4d, 0x8b, 0xc1, 0x48, 0x83,
                0xc4, 0x20, 0x5b, 0x49, 0xff, 0x21
            ],
            "unknown Enumerable.Concat iterator ABI"
        );
    } else {
        let pe = &types.pe;
        ensure!(
            executable(pe, rva + 9, 9)? == [0x48, 0x85, 0xc9, 0x74, 0x40, 0x4c, 0x8b, 0x42, 0x30]
                && executable(pe, rva + 0x22, 4)? == [0x4d, 0x8b, 0x40, 8]
                && executable(pe, rva + 0x3f, 4)? == [0x48, 0x8b, 0x50, 0x10],
            "unknown Enumerable.ToArray Buffer ABI"
        );
        let ctor = helper_target(pe, rva + 0x26, &[0xe8])?;
        executable(pe, ctor, 16)?;
        let to_array = helper_target(pe, rva + 0x43, &[0xe8])?;
        let new = helper_target(pe, to_array + 0xd9, &[0xe8])?;
        ensure!(
            executable(pe, to_array + 0xd4, 5)? == [0x33, 0xd2, 0x48, 0x8b, 0xcb]
                && helper_target(pe, new, &[0x8b, 0xd2, 0xe9])?
                    == helper_target(pe, pe.export_rva("il2cpp_array_new_specific")?, &[0xe9])?,
            "unknown empty LINQ buffer allocation"
        );
    }
    Ok(Some((op, arg)))
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_v29_exception_handler_card_checks_complete_positive_field_displacement() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let native = std::fs::read(root.join("GameAssembly.dll"))?;
    let mut data = std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory = crate::metadata::player_directory::read(&mut data, &native)?.context("v29 directory")?;
    let m = directory.metadata(&data)?;
    let types = RegisteredTypes::parse(&m, &native)?;
    let bias = helper_target(&types.pe,0x22ec8b1,&[0x48,0x8d,0x35])?;
    assert_eq!(biased_static_barrier(&types,0x22ec97a,0x417a1d8,0x90,bias,6)?, Some(95));
    assert_eq!(biased_static_barrier(&types,0x22ecad2,0x417a1d8,0x98,bias,6)?, Some(88));
    for (slot,offset,base,register) in [
        (0x417a1d8,0x90,bias,6),(0x417a1e0,0x98,bias,6),
        (0x417a1d8,0x98,bias+1,6),(0x417a1d8,0x98,bias,7),
    ] { assert!(biased_static_barrier(&types,0x22ecad2,slot,offset,base,register).is_err()); }

    for (slot, offset, base, register) in [
        (0x417a1d0,0x90,bias,6),(0x417a1d8,0x10,bias,6),
        (0x417a1d8,0x90,bias+1,6),(0x417a1d8,0x90,bias,7),
    ] { assert!(biased_static_barrier(&types,0x22ec97a,slot,offset,base,register).is_err()); }
    Ok(())
}
