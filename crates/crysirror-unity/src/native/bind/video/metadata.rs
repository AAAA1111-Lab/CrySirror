// SPDX-License-Identifier: MPL-2.0
//! VideoClip (329) and VideoPlayer (328) use different track counts.
use super::*;
use managed::{Fields, Value as Field};

pub(super) fn info(f: &Fields) -> (f64, f64, u64, u32, u32) {
    let fps = field_num(f, "m_FrameRate", 0.0);
    let frames = f.int("m_FrameCount").unwrap_or(0) as u64;
    let length = if fps > 0.0 { frames as f64 / fps } else { 0.0 };
    // Release trees spell Width and Height without the usual m_ prefix.
    let dim = |name, old| f.int(name).or_else(|| f.int(old)).unwrap_or(0) as u32;
    (
        length,
        fps,
        frames,
        dim("Width", "m_Width"),
        dim("Height", "m_Height"),
    )
}
fn language(f: &Fields, track: i32) -> &str {
    match f.get("m_AudioLanguage") {
        Some(Field::Array(v)) => match v.get(track as usize) {
            Some(Field::String(s)) => s,
            _ => "",
        },
        _ => "",
    }
}
fn pixel(f: &Fields, numerator: bool) -> u32 {
    // The release tree omits the t in Aspect in all three profiles.
    f.int(if numerator {
        "m_PixelAspecRatioNum"
    } else {
        "m_PixelAspecRatioDen"
    })
    .unwrap_or(1) as u32
}

pub(super) fn selected_clip(e: &Engine, vm: &mut Runtime, id: i32) -> R<Option<i32>> {
    if props::get_num(e, id, "m_DataSource", 0.0)? == 1.0 {
        Ok(None)
    } else {
        clip_of(e, vm, id)
    }
}

fn controlled(f: &Fields) -> i32 {
    f.int("m_ControlledAudioTrackCount")
        .unwrap_or(1)
        .clamp(0, 64) as i32
}
fn set_count(f: &mut Fields, n: i32) {
    props::set_field(f, "m_ControlledAudioTrackCount", Field::Int(n.into()))
}

// Keep serialized arrays as the baseline when only one setting has changed.
// Override keys belong to this component and survive Instantiate.
fn track_field<'a>(f: &'a Fields, track: i32, field: &str) -> Option<&'a Field> {
    let key = format!("crysirror:{field}:{track}");
    f.get(&key)
        .or_else(|| props::field(f, &format!("{field}.{track}")))
}
pub(super) fn key(track: i32, field: &str) -> R<String> {
    if !(0..64).contains(&track) {
        return Err(host("VideoPlayer track outside control range"));
    }
    Ok(format!("crysirror:{field}:{track}"))
}
pub(super) fn setting(f: &Fields, track: i32, field: &str, default: f64) -> f64 {
    props::num(track_field(f, track, field))
        .or_else(|| match f.get(field) {
            Some(Field::Floats(v)) => v.get(track as usize).copied().map(f64::from),
            _ => None,
        })
        .unwrap_or(default)
}
pub(super) fn audible(f: &Fields) -> bool {
    controlled(f) > 0 && setting(f, 0, "m_EnabledAudioTracks", 1.0) != 0.0
}
pub(super) fn target(e: &Engine, vm: &mut Runtime, player: i32, track: i32) -> R<Value> {
    let (file, p) = props::with_fields(e, player, |f, file| {
        let ptr = match track_field(f, track, "m_TargetAudioSources") {
            Some(Field::PPtr(p)) => Some(*p),
            _ => None,
        };
        (file, ptr)
    })?;
    props::resolve_pointer(e, vm, file, p)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    for (name, num) in [
        ("get_pixelAspectRatioNumerator", true),
        ("get_pixelAspectRatioDenominator", false),
    ] {
        on(vm, e, VC, &[name], 0, false, move |e, _, a| {
            let clip = e.world()?.id(&a[0])?;
            let v = props::with_fields(e, clip, |f, _| pixel(f, num))?;
            Ok(Some(Value::I32(v as i32)))
        });
    }
    for (ty, name) in [(VC, "GetAudioLanguage"), (VP, "GetAudioLanguageCode")] {
        on(vm, e, ty, &[name], 1, false, move |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let clip = if ty == VP {
                selected_clip(e, vm, id)?
            } else {
                Some(id)
            };
            let track = a[1].as_i32()?;
            let lang = match clip {
                Some(clip) => props::with_fields(e, clip, |f, _| language(f, track).to_owned())?,
                None => String::new(),
            };
            e.string(vm, &lang)
        });
    }
    // From 2018 the public setter is managed IL, including its ArgumentException.
    let (get, set) = if e.unity_version.starts_with("2017.") {
        (
            "get_controlledAudioTrackCount",
            "set_controlledAudioTrackCount",
        )
    } else {
        (
            "GetControlledAudioTrackCount",
            "SetControlledAudioTrackCount",
        )
    };
    on(vm, e, VP, &[get], 0, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        Ok(Some(Value::I32(props::with_fields(e, id, |f, _| {
            controlled(f)
        })?)))
    });
    on(vm, e, VP, &[set], 1, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let n = a[1].as_i32()?;
        if !(0..=64).contains(&n) {
            return Err(host("VideoPlayer supports up to 64 controlled tracks"));
        }
        props::update_fields(e, id, |f| set_count(f, n))?;
        sync_audio(e, vm, id)?;
        Ok(None)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_clip_layouts() -> anyhow::Result<()> {
        for version in ["2017.4.24f1", "2018.2.21f1", "2019.4.9f1"] {
            let tree = crate::layouts::for_version(version)
                .into_iter()
                .find(|(id, _)| *id == 329)
                .unwrap()
                .1;
            let mut bytes = Vec::new();
            for n in [0u32, 0, 320, 240, 720, 576, 16, 15] {
                bytes.extend(n.to_le_bytes());
            }
            bytes.extend(25.0f64.to_le_bytes());
            bytes.extend(150u64.to_le_bytes());
            for n in [0u32, 2, 2 | (6 << 16), 2, 44100, 48000, 2] {
                bytes.extend(n.to_le_bytes());
            }
            for lang in [b"jpn", b"eng"] {
                bytes.extend(3u32.to_le_bytes());
                bytes.extend(lang);
                bytes.push(0);
            }
            bytes.extend([0u8; 21]); // empty resource and split alpha flag
            if version.starts_with("2019.") {
                bytes.push(1)
            }
            let f = tree.decode(&bytes)?;
            assert_eq!(info(&f), (6.0, 25.0, 150, 720, 576));
            assert_eq!((pixel(&f, true), pixel(&f, false)), (16, 15));
            assert_eq!(
                [language(&f, 0), language(&f, 1), language(&f, 2)],
                ["jpn", "eng", ""]
            );
            assert_eq!(
                props::field(&f, "m_AudioChannelCount.1"),
                Some(&Field::Int(6))
            );
            assert!(tree.decode(&bytes[..bytes.len() - 1]).is_err());
        }
        Ok(())
    }

    #[test]
    fn video_track_control() {
        let mut f = Fields(vec![
            (
                "m_EnabledAudioTracks".into(),
                Field::Array(vec![Field::Bool(false), Field::Bool(true)]),
            ),
            (
                "m_DirectAudioVolumes".into(),
                Field::Floats(vec![0.25, 0.75]),
            ),
        ]);
        set_count(&mut f, 2);
        assert!(!audible(&f));
        props::set_field(
            &mut f,
            &key(0, "m_EnabledAudioTracks").unwrap(),
            Field::Bool(true),
        );
        assert!(audible(&f));
        set_count(&mut f, 0);
        assert!(!audible(&f));
        set_count(&mut f, 64);
        assert_eq!(controlled(&f), 64);
        assert!(key(64, "m_TargetAudioSources").is_err());
        assert_eq!(setting(&f, 0, "m_DirectAudioVolumes", 1.0), 0.25);
        props::set_field(
            &mut f,
            &key(0, "m_DirectAudioVolumes").unwrap(),
            Field::Float(0.125),
        );
        assert_eq!(setting(&f, 0, "m_DirectAudioVolumes", 1.0), 0.125);
        assert_eq!(setting(&f, 1, "m_DirectAudioVolumes", 1.0), 0.75);
    }
}
