//! Selected catalogue and region, not the current computer's locale.
//!
//! BCAS20097 0x97BD4 compares the title ID with "BCJS"; 0x140DC4 →
//! 0x97DF4 accepts that region or *any* Japanese text/voice/subtitle
//! selection (internal id 8). 0x9266C0 writes 11 at record 8 + 12;
//! 0x92979C passes that field to the "%s/%s%i.%s" archive lookup.
//! This adapter selects a single common/subtitles catalogue. UC1 has
//! its own independent speech package selector; other titles default
//! to English speech. There is no separate region override.

/// BCUS98103 0x1C04C0 reads the separate speech setting at +0x2f0.
/// 0x1C0708/0x1C0714 use the chosen language's +0x14 name to open
/// `sound1/speech/%s.psarc`. These eight values are both native labels
/// and installed archive names. Text catalogs are not used to pick speech.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Uc1Speech {
    Dutch,
    #[default]
    English,
    French,
    German,
    Italian,
    Japanese,
    Portuguese,
    Spanish,
}

impl Uc1Speech {
    // Records 0..8 of the BCUS98103 36-byte language table, initialized
    // at d311c. The archive gate deliberately omits Danish (record 5).
    pub(super) const ORDER: [Self; 8] = [
        Self::English, Self::French, Self::Italian, Self::German, Self::Spanish,
        Self::Portuguese, Self::Dutch, Self::Japanese,
    ];

    pub(super) const fn label(self) -> u32 {
        match self {
            Self::English => 0x93da_30bb,
            Self::French => 0x83fc_c51a,
            Self::Italian => 0x98e5_499e,
            Self::German => 0xb36e_1886,
            Self::Spanish => 0xe99f_4001,
            Self::Portuguese => 0x444f_d5b4,
            Self::Dutch => 0x50ff_f313,
            Self::Japanese => 0x2af9_444e,
        }
    }

    pub(super) const fn archive(self) -> &'static str {
        match self {
            Self::Dutch => "sound1/speech/dutch.psarc",
            Self::English => "sound1/speech/english.psarc",
            Self::French => "sound1/speech/french.psarc",
            Self::German => "sound1/speech/german.psarc",
            Self::Italian => "sound1/speech/italian.psarc",
            Self::Japanese => "sound1/speech/japanese.psarc",
            Self::Portuguese => "sound1/speech/portuguese.psarc",
            Self::Spanish => "sound1/speech/spanish.psarc",
        }
    }
}

/// Read just the string value of TITLE_ID from the little-endian PSF
/// directory. Do not search arbitrary strings (e.g. a translated title).
fn title_id(psf: &[u8]) -> Option<&[u8]> {
    if psf.get(..4)? != b"\0PSF" {
        return None;
    }
    let word = |s: &[u8]| u32::from_le_bytes(s.try_into().unwrap()) as usize;
    let keys = word(psf.get(8..12)?);
    let data = word(psf.get(12..16)?);
    let count = word(psf.get(16..20)?);
    let table_end = count.checked_mul(16)?.checked_add(20)?;
    let table = psf.get(20..table_end)?;
    if table_end > keys {
        return None;
    }
    let names = psf.get(keys..data)?;
    let values = psf.get(data..)?;
    for entry in table.chunks_exact(16) {
        let name = u16::from_le_bytes([entry[0], entry[1]]) as usize;
        if !names.get(name..)?.starts_with(b"TITLE_ID\0") {
            continue;
        }
        let len = word(&entry[4..8]);
        let size = word(&entry[8..12]);
        if entry[2..4] != 0x0204u16.to_le_bytes() || len > size {
            return None;
        }
        let bytes = values
            .get(word(&entry[12..16])..)?
            .get(..size)?
            .get(..len)?;
        return bytes.strip_suffix(b"\0");
    }
    None
}

pub(super) fn is_japan(psf: &[u8], catalogue: u32) -> bool {
    catalogue == 11 || title_id(psf).is_some_and(|id| id.starts_with(b"BCJS"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uc1_speech_language_is_separate_from_text_and_sequel_configs() -> anyhow::Result<()> {
        use crate::Config;
        use serde_json::{from_value, json};
        let japanese_voice: Config = from_value(json!({
            "title": "uc1", "language": 2, "speech_language": "japanese"
        }))?;
        japanese_voice.validate()?;
        assert_eq!(japanese_voice.language, Some(2));
        assert_eq!(japanese_voice.speech_language.unwrap().archive(),
            "sound1/speech/japanese.psarc");
        let japanese_text: Config = from_value(json!({"title": "uc1", "language": 11}))?;
        japanese_text.validate()?;
        assert_eq!(japanese_text.speech_language.unwrap_or_default().archive(),
            "sound1/speech/english.psarc");
        for title in ["uc2", "uc3"] {
            let other: Config = from_value(json!({"title": title, "speech_language": "japanese"}))?;
            assert!(other.validate().is_err());
        }
        for invalid in ["../english", "path/to/japanese", "danish"] {
            assert!(from_value::<Config>(json!({"title": "uc1", "speech_language": invalid})).is_err());
        }
        Ok(())
    }

    #[test]
    fn language_selector_not_filename_or_display_text() {
        let mut psf = vec![0; 36];
        psf[..4].copy_from_slice(b"\0PSF");
        for (offset, value) in [(8, 36u32), (12, 45), (16, 1), (24, 10), (28, 10)] {
            psf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        psf[22..24].copy_from_slice(&0x204u16.to_le_bytes());
        psf.extend_from_slice(b"TITLE_ID\0BCJS37013\0");
        assert!(is_japan(&psf, 2));
        for i in 0..psf.len() {
            assert!(!is_japan(&psf[..i], 2));
        }
        psf[36] = b'X';
        assert!(!is_japan(&psf, 2));
        assert!(is_japan(&[], 11));
        psf[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(title_id(&psf), None);
    }

    #[test]
    #[ignore = "requires local BCAS20097 via UNCHARTED2_ROOT"]
    fn installed_is_japan_uses_catalogue_not_console_country() -> anyhow::Result<()> {
        use crate::{adapter::Stage, dc::Dc, ss::Runtime};
        let root = std::path::PathBuf::from(std::env::var_os("UNCHARTED2_ROOT").unwrap());
        let psf = std::fs::read(root.join("PS3_GAME/PARAM.SFO"))?;
        assert_eq!(title_id(&psf), Some(&b"BCAS20097"[..]));
        let mut rt = Runtime::new(Dc::default());
        for catalogue in [2, 11, 16, 8] {
            let mut stage = Stage {
                japanese_content: is_japan(&psf, catalogue),
                ..Stage::default()
            };
            assert_eq!(
                rt.call_for_test(&mut stage, "is-japan?", &[])?,
                u32::from(catalogue == 11)
            );
        }
        assert!(rt.inner.missing.is_empty());
        Ok(())
    }
}
