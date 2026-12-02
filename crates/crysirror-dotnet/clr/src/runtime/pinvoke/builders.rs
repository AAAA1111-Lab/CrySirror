//! Capacity-bounded StringBuilder marshaling. The native buffer is owned by the
//! stub; a null managed builder remains a null pointer, and [In] suppresses
//! copyback. Text conversion never scans beyond the allocated buffer.
use super::text_arrays::TextEncoding;
use super::*;

pub(super) struct BuilderSlot {
    object: Option<ObjectRef>,
    block: Option<layout::Block>,
    encoding: TextEncoding,
    output: bool,
}
impl BuilderSlot {
    pub fn pointer(&self) -> usize {
        self.block.as_ref().map_or(0, |b| b.pointer())
    }
}

impl Runtime {
    pub(super) fn pinvoke_builder_size(
        &self,
        value: &Value,
        encoding: TextEncoding,
    ) -> Result<usize> {
        if matches!(value, Value::Null) {
            return Ok(0);
        }
        let capacity = self.string_builder_capacity(value.as_object()?)?;
        capacity
            .checked_add(1)
            .and_then(|n| {
                n.checked_mul(match encoding {
                    TextEncoding::Utf8 => 3,
                    TextEncoding::Utf16 => 2,
                })
            })
            .and_then(|n| n.checked_add(2))
            .ok_or_else(|| Error::ResourceLimit("StringBuilder native capacity overflow".into()))
    }

    pub(super) fn pinvoke_builder_prepare(
        &mut self,
        value: &Value,
        encoding: TextEncoding,
        input: bool,
        output: bool,
    ) -> Result<BuilderSlot> {
        if matches!(value, Value::Null) {
            return Ok(BuilderSlot {
                object: None,
                block: None,
                encoding,
                output,
            });
        }
        let object = value.as_object()?;
        let mut block = layout::Block::new(
            self.pinvoke_builder_size(value, encoding)?,
            encoding.width(),
        )?;
        if input {
            let bytes = encoding.encode(&self.string_builder_text(object)?)?;
            if bytes.len() > block.bytes().len() {
                return Err(invalid("StringBuilder input exceeds declared capacity"));
            }
            block.bytes_mut()[..bytes.len()].copy_from_slice(&bytes);
        }
        Ok(BuilderSlot {
            object: Some(object),
            block: Some(block),
            encoding,
            output,
        })
    }

    pub(super) fn pinvoke_builder_finish(&mut self, slot: &BuilderSlot) -> Result<()> {
        if !slot.output {
            return Ok(());
        }
        let (Some(object), Some(block)) = (slot.object, &slot.block) else {
            return Ok(());
        };
        let text = match slot.encoding {
            TextEncoding::Utf8 => {
                let end = block.bytes().iter().position(|b| *b == 0).ok_or_else(|| {
                    invalid("native StringBuilder buffer is not terminated within its capacity")
                })?;
                String::from_utf8_lossy(&block.bytes()[..end])
                    .encode_utf16()
                    .collect()
            }
            TextEncoding::Utf16 => {
                let mut text = Vec::new();
                let mut terminated = false;
                for pair in block.bytes().chunks_exact(2) {
                    let unit = u16::from_ne_bytes([pair[0], pair[1]]);
                    if unit == 0 {
                        terminated = true;
                        break;
                    }
                    text.push(unit);
                }
                if !terminated {
                    return Err(invalid(
                        "native StringBuilder buffer is not terminated within its capacity",
                    ));
                }
                text
            }
        };
        self.pinvoke_replace_builder_text(object, text)
    }
}
