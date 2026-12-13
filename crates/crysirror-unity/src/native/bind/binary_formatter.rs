// SPDX-License-Identifier: MPL-2.0
//! Bounded MS-NRBF (`BinaryFormatter`) host binding for Unity Mono players
//! whose original save files wrap `byte[]` or `string` payloads in
//! `BinaryFormatter.Serialize` / `Deserialize`.
//!
//! Arbitrary object-graph deserialization remains rejected with
//! `System.NotSupportedException`; only primitive `byte[]`
//! (`ArraySinglePrimitive`, Byte=2), `string` (`BinaryObjectString`) and legacy `null` reads
//! (`ObjectNull`) are encoded/decoded, matching the exact Windows .NET MS-NRBF
//! wire layout so original save files interchange byte-for-byte.
use super::on;
use crate::native::{R, Shared};
use crysirror_dotnet::clr::{Error, Runtime, Value, value::ObjectData};

const BF: &str = "System.Runtime.Serialization.Formatters.Binary.BinaryFormatter";
const MAX_PAYLOAD_BYTES: usize = 64 << 20;

const REC_HEADER: u8 = 0x00;
const REC_STRING: u8 = 0x06;
const REC_NULL: u8 = 0x0A;
const REC_END: u8 = 0x0B;
const REC_ARRAY_PRIM: u8 = 0x0F;
const PRIM_BYTE: u8 = 2;

fn not_supported(msg: &str) -> Error {
    Error::Managed {
        type_name: "System.NotSupportedException".into(),
        message: msg.into(),
        stack_trace: Vec::new(),
    }
}

fn serialization_err(msg: &str) -> Error {
    Error::Managed {
        type_name: "System.Runtime.Serialization.SerializationException".into(),
        message: msg.into(),
        stack_trace: Vec::new(),
    }
}

fn write_7bit_len(out: &mut Vec<u8>, mut len: usize) {
    loop {
        let mut b = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            b |= 0x80;
        }
        out.push(b);
        if len == 0 {
            break;
        }
    }
}

fn encode_header(out: &mut Vec<u8>, root_id: i32) {
    out.push(REC_HEADER);
    out.extend_from_slice(&root_id.to_le_bytes());
    out.extend_from_slice(&(-1i32).to_le_bytes());
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
}

fn encode_bytes(bytes: &[u8]) -> R<Vec<u8>> {
    if bytes.len() > MAX_PAYLOAD_BYTES {
        return Err(serialization_err(
            "BinaryFormatter byte[] exceeds 64 MiB limit",
        ));
    }
    let mut out = Vec::with_capacity(28 + bytes.len());
    encode_header(&mut out, 1);
    out.push(REC_ARRAY_PRIM);
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend_from_slice(&(bytes.len() as i32).to_le_bytes());
    out.push(PRIM_BYTE);
    out.extend_from_slice(bytes);
    out.push(REC_END);
    Ok(out)
}

fn encode_string(text: &str) -> R<Vec<u8>> {
    let raw = text.as_bytes();
    if raw.len() > MAX_PAYLOAD_BYTES {
        return Err(serialization_err(
            "BinaryFormatter string exceeds 64 MiB limit",
        ));
    }
    let mut out = Vec::with_capacity(28 + raw.len());
    encode_header(&mut out, 1);
    out.push(REC_STRING);
    out.extend_from_slice(&1i32.to_le_bytes());
    write_7bit_len(&mut out, raw.len());
    out.extend_from_slice(raw);
    out.push(REC_END);
    Ok(out)
}

enum Decoded {
    Null,
    Bytes(Vec<u8>),
    String(String),
}

// BinaryFormatter consumes exactly one message. A save stream can contain
// several independent records followed by data in a game-specific format.
fn decode_nrbf(mut read: impl FnMut(usize) -> R<Vec<u8>>) -> R<Decoded> {
    let mut exact = |count: usize| -> R<Vec<u8>> {
        if count > MAX_PAYLOAD_BYTES {
            return Err(serialization_err(
                "BinaryFormatter payload exceeds 64 MiB limit",
            ));
        }
        let mut bytes = Vec::new();
        while bytes.len() < count {
            let request = (count - bytes.len()).min(65536);
            let chunk = read(request)?;
            if chunk.is_empty() || chunk.len() > request {
                return Err(serialization_err("invalid or truncated MS-NRBF record"));
            }
            if bytes.is_empty() {
                bytes = chunk;
            } else {
                bytes
                    .try_reserve(chunk.len())
                    .map_err(|_| Error::ResourceLimit("NRBF buffer".into()))?;
                bytes.extend_from_slice(&chunk);
            }
        }
        Ok(bytes)
    };
    let header = exact(18)?;
    if header[0] != REC_HEADER || header[9..13] != 1i32.to_le_bytes() {
        return Err(serialization_err("invalid MS-NRBF SerializedStreamHeader"));
    }
    let decoded = match header[17] {
        REC_NULL => Decoded::Null,
        REC_ARRAY_PRIM | REC_STRING => {
            let id = exact(4)?;
            if id != header[1..5] {
                return Err(serialization_err("MS-NRBF root object mismatch"));
            }
            if header[17] == REC_ARRAY_PRIM {
                let info = exact(5)?;
                if info[4] != PRIM_BYTE {
                    return Err(not_supported("only byte[] primitive arrays are supported"));
                }
                let len = u32::from_le_bytes(info[..4].try_into().unwrap());
                Decoded::Bytes(exact(len as usize)?)
            } else {
                let mut len = 0u32;
                for shift in (0..=28).step_by(7) {
                    let byte = exact(1)?[0];
                    if shift == 28 && byte > 7 {
                        return Err(serialization_err("invalid MS-NRBF string length"));
                    }
                    len |= u32::from(byte & 0x7f) << shift;
                    if byte < 128 {
                        break;
                    }
                }
                let text = String::from_utf8(exact(len as usize)?)
                    .map_err(|_| serialization_err("invalid UTF-8 in MS-NRBF string"))?;
                Decoded::String(text)
            }
        }
        other => {
            return Err(not_supported(&format!(
                "BinaryFormatter record 0x{other:02x} is not supported"
            )));
        }
    };
    if exact(1)?[0] != REC_END {
        return Err(serialization_err("missing MS-NRBF MessageEnd"));
    }
    Ok(decoded)
}

fn serialize_graph(vm: &mut Runtime, stream: &Value, graph: &Value) -> R<()> {
    if stream.is_null() {
        return Err(Error::Managed {
            type_name: "System.ArgumentNullException".into(),
            message: "serializationStream".into(),
            stack_trace: Vec::new(),
        });
    }
    let stream_obj = stream.as_object()?;
    if graph.is_null() {
        return Err(Error::Managed {
            type_name: "System.ArgumentNullException".into(),
            message: "graph".into(),
            stack_trace: Vec::new(),
        });
    }
    let encoded = {
        let obj = graph.as_object()?;
        let byte_ty = vm.builtin("System.Byte");
        match vm.heap.get(obj)? {
            ObjectData::String(s) => encode_string(&String::from_utf16_lossy(s))?,
            ObjectData::Array {
                element_type,
                elements,
                lengths,
                lower_bounds,
            } if *element_type == byte_ty
                && lengths.len() == 1
                && lower_bounds.as_slice() == [0] =>
            {
                if elements.len() > MAX_PAYLOAD_BYTES {
                    return Err(serialization_err(
                        "BinaryFormatter byte[] exceeds 64 MiB limit",
                    ));
                }
                if let Some(raw) = elements.bytes() {
                    encode_bytes(raw)?
                } else {
                    encode_bytes(&vm.byte_array(obj)?)?
                }
            }
            other => {
                let ty = match other {
                    ObjectData::Instance { ty, .. } | ObjectData::Boxed { ty, .. } => {
                        vm.type_name(ty).unwrap_or_default()
                    }
                    ObjectData::Array { element_type, .. } => {
                        format!("{}[]", vm.type_name(element_type).unwrap_or_default())
                    }
                    _ => "object".into(),
                };
                return Err(not_supported(&format!(
                    "BinaryFormatter.Serialize only supports byte[] and string in CrySirror Unity host (got {ty})"
                )));
            }
        }
    };
    vm.io_stream_write(stream_obj, &encoded)?;
    Ok(())
}

fn deserialize_graph(vm: &mut Runtime, stream: &Value) -> R<Value> {
    if stream.is_null() {
        return Err(Error::Managed {
            type_name: "System.ArgumentNullException".into(),
            message: "serializationStream".into(),
            stack_trace: Vec::new(),
        });
    }
    let stream_obj = stream.as_object()?;
    match decode_nrbf(|count| vm.io_stream_read(stream_obj, count))? {
        Decoded::Null => Ok(Value::Null),
        Decoded::Bytes(bytes) => Ok(Value::Object(vm.new_byte_array(bytes)?)),
        Decoded::String(text) => Ok(Value::Object(vm.string(&text)?)),
    }
}

pub(crate) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, BF, &["Serialize"], 2, false, |_, vm, a| {
        serialize_graph(vm, &a[1], &a[2])?;
        Ok(None)
    });
    on(vm, e, BF, &["Serialize"], 3, false, |_, vm, a| {
        serialize_graph(vm, &a[1], &a[2])?;
        Ok(None)
    });
    on(vm, e, BF, &["Deserialize"], 1, false, |_, vm, a| {
        deserialize_graph(vm, &a[1]).map(Some)
    });
    on(vm, e, BF, &["Deserialize"], 2, false, |_, vm, a| {
        deserialize_graph(vm, &a[1]).map(Some)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_message(source: &mut &[u8], chunk: usize) -> R<Decoded> {
        decode_nrbf(|n| {
            let (head, tail) = source.split_at(n.min(chunk).min(source.len()));
            *source = tail;
            Ok(head.to_vec())
        })
    }

    #[test]
    fn consecutive_messages_preserve_the_trailer_even_with_short_reads() {
        let bytes = vec![0x0b; 65537];
        let name = "界".repeat(60);
        let mut data = encode_bytes(&bytes).unwrap();
        data.extend(encode_string(&name).unwrap());
        data.push(0x34);
        let mut src = data.as_slice();
        assert!(matches!(read_message(&mut src, 103), Ok(Decoded::Bytes(b)) if b == bytes));
        assert!(matches!(read_message(&mut src, 1), Ok(Decoded::String(t)) if t == name));
        assert_eq!(src, &[0x34]);
    }

    #[test]
    fn invalid_lengths_and_truncation_are_rejected() {
        let mut data = encode_bytes(&[1, 2]).unwrap();
        for end in 0..data.len() {
            assert!(read_message(&mut &data[..end], 8).is_err());
        }
        data[22..26].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(read_message(&mut data.as_slice(), 9).is_err());
        let mut s = encode_string("").unwrap();
        s.splice(22..23, [128, 128, 128, 128, 16]);
        assert!(read_message(&mut s.as_slice(), 1).is_err());
    }

    #[test]
    fn nrbf_byte_array_round_trips_exact_layout() {
        let payload = br#"{"language":"japanese"}"#;
        let wire = encode_bytes(payload).unwrap();
        assert_eq!(wire[0], 0x00);
        assert_eq!(wire[17], 0x0F);
        assert_eq!(wire[26], 2);
        assert_eq!(*wire.last().unwrap(), 0x0B);
        match read_message(&mut wire.as_slice(), 65536).unwrap() {
            Decoded::Bytes(out) => assert_eq!(out, payload),
            _ => panic!("expected byte array"),
        }
    }

    #[test]
    fn nrbf_string_round_trips() {
        let wire = encode_string("レイジングループ").unwrap();
        match read_message(&mut wire.as_slice(), 65536).unwrap() {
            Decoded::String(s) => assert_eq!(s, "レイジングループ"),
            _ => panic!("expected string"),
        }
    }
}
