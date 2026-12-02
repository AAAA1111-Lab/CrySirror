// SPDX-License-Identifier: MPL-2.0
use crate::{Reader, SerializedFile};
use anyhow::{Result, ensure};

/// Default standalone render dimensions in the PlayerSettings object of these
/// Windows player profiles. Older builds pack fewer Android flags into the
/// same four-byte aligned field group after the GUID.
pub fn screen_size(managers: &SerializedFile) -> Result<Option<[u32; 2]>> {
    let known = ["5.6.", "2017.4.", "2018.2.", "2019.4.", "2020.3."];
    if !known.iter().any(|p| managers.unity_version.starts_with(p)) {
        return Ok(None);
    }
    let Some(obj) = managers.objects.iter().find(|o| o.class_id == 129) else {
        return Ok(None);
    };
    ensure!(obj.size < 8 << 20, "oversized Unity PlayerSettings");
    let bytes = managers.bytes(obj)?;
    let mut r = Reader::new(&bytes);
    r.take(36)?; // GUID, aligned Android flags, orientation/device, ODR, accelerometer
    r.bytes()?; // companyName
    r.bytes()?; // productName
    r.pptr64()?; // defaultCursor
    r.take(8 + 16)?; // cursorHotspot, splash background color
    r.take(2)?; // show splash, show logo
    r.align()?;
    r.take(4 * 8 + 16 * 2)?; // splash animation/drawing settings and UV rects
    let logos = r.count(16)?;
    r.take(logos * 16)?; // sprite reference and duration
    for _ in 0..4 {
        r.pptr64()?;
    }
    let (width, height) = (r.i32()?, r.i32()?);
    if width == 0 || height == 0 {
        return Ok(None);
    }
    ensure!(
        width > 0 && height > 0,
        "negative Unity default render dimensions"
    );
    Ok(Some([width as u32, height as u32]))
}
