// SPDX-License-Identifier: MPL-2.0
//! Big-endian format 5, verified against Unity 1.5.0b5, 1.5.0f1 and 1.6.1.
//! The 16-byte header precedes object data. Metadata is stored at the end.
//! Type IDs can be signed and need not equal the object's class ID.

use crate::{
    MAX_METADATA_BYTES, MAX_OBJECT_BYTES, MAX_OBJECTS, ObjectInfo, Reader, SerializedFile,
    SerializedType, read_exact, typetree::TypeTree,
};
use anyhow::{Context, Result, ensure};
use crysirror_core::service::AssetReader;
use std::{collections::HashMap, sync::Arc};

const HEADER_SIZE: u64 = 16;
const MAX_TYPE_NODES: usize = 1 << 20;

impl SerializedFile {
    pub(crate) fn open_5(source: Arc<dyn AssetReader>, length: u64, header: &[u8]) -> Result<Self> {
        let mut r = Reader::big_endian(header);
        let metadata_size = u64::from(r.u32()?);
        ensure!(
            u64::from(r.u32()?) == length,
            "Unity format-5 file size mismatch"
        );
        let format = r.u32()?;
        let data_offset = u64::from(r.u32()?);
        ensure!(
            (1..=MAX_METADATA_BYTES).contains(&metadata_size),
            "Unity format-5 metadata size"
        );
        let metadata_start = length
            .checked_sub(metadata_size)
            .filter(|start| *start >= HEADER_SIZE && *start >= data_offset)
            .context("Unity format-5 metadata lies outside the file")?;
        let mut metadata = vec![0; metadata_size as usize];
        read_exact(source.as_ref(), metadata_start, &mut metadata)?;
        let mut r = Reader::big_endian(&metadata);
        ensure!(r.u8()? == 1, "unsupported Unity format-5 byte order");

        let type_count = r.count(30)?;
        let mut types = Vec::new();
        let mut type_indices = HashMap::new();
        let mut node_budget = MAX_TYPE_NODES;
        for index in 0..type_count {
            let type_id = r.i32()?;
            ensure!(
                type_indices.insert(type_id, index).is_none(),
                "duplicate Unity format-5 type ID {type_id}"
            );
            types.push(SerializedType {
                class_id: type_id,
                script_type_index: -1,
                script_id: None,
                type_hash: [0; 16],
                tree: Some(Arc::new(TypeTree::read_legacy(&mut r, &mut node_budget)?)),
            });
        }

        let object_count = r.count(20)?;
        ensure!(object_count <= MAX_OBJECTS, "Unity object limit");
        let mut objects = Vec::with_capacity(object_count);
        let mut by_path = HashMap::with_capacity(object_count);
        for index in 0..object_count {
            let path_id = i64::from(r.i32()?);
            let offset = data_offset + u64::from(r.u32()?);
            let size = r.u32()?;
            let type_id = r.i32()?;
            let class_id = i32::from(r.u16()?);
            let _destroyed = r.u16()?;
            ensure!(
                u64::from(size) <= MAX_OBJECT_BYTES
                    && (HEADER_SIZE..=metadata_start).contains(&offset)
                    && u64::from(size) <= metadata_start - offset,
                "Unity object {path_id} outside the format-5 data"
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

        let external_count = r.count(21)?;
        let mut externals = Vec::with_capacity(external_count);
        let mut external_guids = Vec::with_capacity(external_count);
        for _ in 0..external_count {
            external_guids.push(r.take(16)?.try_into().unwrap());
            let _kind = r.i32()?;
            externals.push(r.cstring()?);
        }
        let _user_information = r.cstring()?;
        ensure!(r.remaining() == 0, "trailing Unity format-5 metadata");
        Ok(Self {
            unity_version: String::new(),
            platform: -1,
            format,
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
