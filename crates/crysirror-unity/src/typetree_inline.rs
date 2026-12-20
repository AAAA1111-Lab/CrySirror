// SPDX-License-Identifier: MPL-2.0
//! Player-only texture decoding. Keep the ordinary TypeTree reader (and
//! tools using it) lossless. Record a bounded range for large inline texture
//! payloads while still decoding aligned fields following the image.
use super::*;
use std::ops::Range;

impl TypeTree {
    /// Only a leading serialized string can be read without walking the
    /// remainder. Other layouts (including PropertyName) use full decoding.
    pub(crate) fn has_leading_name(&self) -> bool {
        self.nodes.get(1).is_some_and(|n| {
            n.level == 1 && n.name == "m_Name" && n.type_name == "string"
                && !n.is_array && self.children(1).iter().all(|&i| self.nodes[i].is_array)
        })
    }

    pub(crate) fn texture_fields(
        &self,
        bytes: &[u8],
        refs: &[RefType],
    ) -> Result<(Fields, Option<Range<usize>>)> {
        let mut r = Reader::new(bytes);
        let mut range = None;
        let mut fields = Fields::default();
        for i in self.children(0) {
            let node = &self.nodes[i];
            let byte_array = node.is_array
                && matches!(self.children(i).as_slice(), [_, data]
                if self.end(*data) == *data + 1
                    && self.nodes[*data].meta_flag & 0x4000 == 0
                    && matches!(self.nodes[*data].type_name.as_str(), "UInt8" | "SInt8" | "char"));
            let value = if node.name == "image data"
                && (byte_array || (!node.is_array && node.type_name == "TypelessData"))
            {
                let size = r.count(1)?;
                ensure!(
                    !byte_array || size <= MAX_ELEMENTS,
                    "texture array size {size}"
                );
                let offset = r.position();
                let pixels = r.take(size)?;
                if node.meta_flag & 0x4000 != 0 {
                    r.align()?;
                }
                if size >= 256 * 1024 {
                    ensure!(range.is_none(), "duplicate inline texture payload");
                    range = Some(offset..offset + size);
                    Value::Bytes(Vec::new())
                } else {
                    Value::Bytes(pixels.to_vec())
                }
            } else {
                self.value(&mut r, i, refs, false)?
            };
            fields.0.push((node.name.clone(), value));
        }
        if self.nodes[0].meta_flag & 0x4000 != 0 {
            r.align()?;
        }
        ensure!(r.remaining() == 0, "trailing texture bytes");
        if fields
            .fields("m_StreamData")
            .and_then(|s| s.int("size"))
            .unwrap_or(0)
            != 0
            && let Some(span) = range.take()
        {
            // A native sidecar takes precedence. Preserve both payloads.
            fields.set("image data", Value::Bytes(bytes[span].to_vec()));
        }
        Ok((fields, range))
    }
}

#[test]
fn inline_range_excludes_count_padding_and_following_fields() -> Result<()> {
    let node = |ty: &str, name: &str, level| TypeNode {
        name: name.into(),
        type_name: ty.into(),
        is_array: false,
        byte_size: -1,
        level,
        meta_flag: 0x4000,
    };
    let tree = TypeTree {
        nodes: vec![
            node("Texture2D", "Base", 0),
            node("TypelessData", "image data", 1),
            node("int", "tail", 1),
        ],
    };
    for len in [3usize, 262145] {
        let mut raw = (len as i32).to_le_bytes().to_vec();
        raw.extend((0..len).map(|x| x as u8));
        raw.resize(raw.len().next_multiple_of(4), 0);
        raw.extend(1234i32.to_le_bytes());
        let (mut fields, range) = tree.texture_fields(&raw, &[])?;
        assert_eq!(fields.int("tail"), Some(1234));
        if len > 3 {
            let range = range.unwrap();
            assert_eq!(range, 4..4 + len);
            assert!(fields.set("image data", Value::Bytes(raw[range].to_vec())));
        } else {
            assert!(range.is_none());
        }
        assert_eq!(fields, tree.decode(&raw)?);
        assert!(tree.texture_fields(&raw[..len], &[]).is_err());
    }
    Ok(())
}
