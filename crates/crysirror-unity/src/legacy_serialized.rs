// SPDX-License-Identifier: MPL-2.0
//! Recursive serialized layouts from Unity 1.x through 4.x.
//! Formats 5–8 place metadata after the objects. Format 9 stores it
//! before the objects and moves the byte-order marker into the header.

use crate::{
    MAX_METADATA_BYTES, MAX_OBJECT_BYTES, MAX_OBJECTS, ObjectInfo, Reader, SerializedFile,
    SerializedType, read_exact, typetree::TypeTree,
};
use anyhow::{Context, Result, ensure};
use crysirror_core::service::AssetReader;
use std::{collections::HashMap, sync::Arc};

const FOOTER_HEADER_SIZE: u64 = 16;
const INLINE_HEADER_SIZE: u64 = 20;
const MAX_TYPE_NODES: usize = 1 << 20;

impl SerializedFile {
    pub(crate) fn open_recursive(
        source: Arc<dyn AssetReader>,
        length: u64,
        header: &[u8],
    ) -> Result<Self> {
        let mut r = Reader::big_endian(header);
        let metadata_size = u64::from(r.u32()?);
        ensure!(
            u64::from(r.u32()?) == length,
            "Unity serialized file size mismatch"
        );
        let format = r.u32()?;
        let data_offset = u64::from(r.u32()?);
        ensure!(
            (1..=MAX_METADATA_BYTES).contains(&metadata_size),
            "Unity serialized metadata size"
        );
        let footer = format < 9;
        let (metadata_start, object_start, object_end) = if footer {
            let start = length
                .checked_sub(metadata_size)
                .filter(|start| *start >= FOOTER_HEADER_SIZE && *start >= data_offset)
                .context("Unity metadata footer lies outside the file")?;
            (start, FOOTER_HEADER_SIZE, start)
        } else {
            ensure!(
                INLINE_HEADER_SIZE + metadata_size <= data_offset && data_offset <= length,
                "Unity inline metadata overlaps the object data"
            );
            (INLINE_HEADER_SIZE, data_offset, length)
        };
        let mut metadata = vec![0; metadata_size as usize];
        read_exact(source.as_ref(), metadata_start, &mut metadata)?;
        let (order, metadata) = if footer {
            (metadata[0], &metadata[1..])
        } else {
            (header[16], metadata.as_slice())
        };
        ensure!(
            order <= 1,
            "unsupported Unity serialized byte order {order}"
        );
        let big_endian = order != 0;
        let mut r = Reader::with_byte_order(metadata, big_endian);
        let unity_version = if format >= 7 {
            r.cstring()?
        } else {
            String::new()
        };
        let platform = if format >= 8 { r.i32()? } else { -1 };

        let type_count = r.count(30)?;
        let mut types = Vec::new();
        let mut type_indices = HashMap::new();
        let mut node_budget = MAX_TYPE_NODES;
        for index in 0..type_count {
            let type_id = r.i32()?;
            ensure!(
                type_indices.insert(type_id, index).is_none(),
                "duplicate Unity serialized type ID {type_id}"
            );
            types.push(SerializedType {
                class_id: type_id,
                script_type_index: -1,
                script_id: None,
                type_hash: [0; 16],
                tree: Some(Arc::new(TypeTree::read_legacy(&mut r, &mut node_budget)?)),
            });
        }

        let long_object_ids = format >= 7 && r.i32()? != 0;
        let object_count = r.count(if long_object_ids { 24 } else { 20 })?;
        ensure!(object_count <= MAX_OBJECTS, "Unity object limit");
        let mut objects = Vec::with_capacity(object_count);
        let mut by_path = HashMap::with_capacity(object_count);
        for index in 0..object_count {
            let path_id = if long_object_ids {
                r.i64()?
            } else {
                i64::from(r.i32()?)
            };
            let offset = data_offset + u64::from(r.u32()?);
            let size = r.u32()?;
            let type_id = r.i32()?;
            let class_id = i32::from(r.u16()?);
            let _destroyed = r.u16()?;
            ensure!(
                u64::from(size) <= MAX_OBJECT_BYTES
                    && (object_start..=object_end).contains(&offset)
                    && u64::from(size) <= object_end - offset,
                "Unity object {path_id} outside the serialized data"
            );
            ensure!(
                by_path.insert(path_id, index).is_none(),
                "duplicate Unity path id {path_id}"
            );
            objects.push(ObjectInfo {
                path_id,
                offset,
                size,
                type_id,
                class_id,
                type_index: type_indices.get(&type_id).copied(),
            });
        }

        let external_count = r.count(if format >= 6 { 22 } else { 21 })?;
        let mut externals = Vec::with_capacity(external_count);
        let mut external_guids = Vec::with_capacity(external_count);
        for _ in 0..external_count {
            if format >= 6 {
                let _asset_path = r.cstring()?;
            }
            external_guids.push(r.take(16)?.try_into().unwrap());
            let _kind = r.i32()?;
            externals.push(r.cstring()?);
        }
        // Some stripped format-9 files omit the optional user string.
        if footer || r.remaining() != 0 {
            let _user_information = r.cstring()?;
        }
        ensure!(r.remaining() == 0, "trailing Unity recursive metadata");
        Ok(Self {
            unity_version,
            platform,
            format,
            big_endian,
            types,
            ref_types: Vec::new(),
            objects,
            externals,
            external_guids,
            by_path,
            source,
        })
    }
}
