// SPDX-License-Identifier: MPL-2.0
//! Keep the validated object bytes for a ParticleSystem template. Expanding
//! all of its curve modules can cost hundreds of small heap allocations even
//! when the template has never been played. No file or bundle is pinned.
use super::{Arc, Fields, Files, Result, Source, TypeTree};
use anyhow::Context;
use std::sync::OnceLock;

pub(crate) struct ParticleSource {
    tree: Arc<TypeTree>,
    data: Vec<u8>,
    decoded: OnceLock<Fields>,
}

impl ParticleSource {
    fn checked(tree: Arc<TypeTree>, data: Vec<u8>) -> Result<(Fields, Arc<Self>)> {
        // Validate the entire payload before publishing the Unity object.
        // Retain the header and scalar properties needed by the registry.
        let mut header = tree.decode(&data)?;
        header.0.retain(|(name, value)| {
            !name.ends_with("Module") || !matches!(value, crate::managed::Value::Struct(_))
        });
        Ok((
            header,
            Arc::new(Self {
                tree,
                data,
                decoded: OnceLock::new(),
            }),
        ))
    }

    pub(crate) fn owned_fields(&self) -> super::super::R<Fields> {
        match self.decoded.get() {
            Some(fields) => Ok(fields.clone()),
            None => self.tree.decode(&self.data).map_err(super::super::anyhow_err),
        }
    }

    pub(crate) fn fields(&self) -> super::super::R<&Fields> {
        if let Some(fields) = self.decoded.get() {
            return Ok(fields);
        }
        let fields = self
            .tree
            .decode(&self.data)
            .map_err(super::super::anyhow_err)?;
        Ok(self.decoded.get_or_init(|| fields))
    }

    pub(crate) fn resident(&self) -> (usize, Option<&Fields>) {
        (self.data.capacity(), self.decoded.get())
    }
}

impl Files {
    pub(crate) fn particle_source(
        &self,
        src: Source,
        info: &crate::ObjectInfo,
    ) -> Result<Option<(Fields, Arc<ParticleSource>)>> {
        if info.class_id != crate::particles::PARTICLE_SYSTEM || super::retain_serialized() {
            return Ok(None);
        }
        let file = &self.files[src.file].file;
        // Keep the general decoder for reference registries. The packed
        // path must remain valid even after Unload(false) or a patch.
        if !file.ref_types.is_empty() {
            return Ok(None);
        }
        let tree = info
            .type_index
            .and_then(|i| file.types.get(i))
            .and_then(|t| t.tree.as_ref())
            .or_else(|| self.registry.by_class.get(&info.class_id));
        let Some(tree) = tree else { return Ok(None) };
        ParticleSource::checked(tree.clone(), file.bytes(info)?)
            .with_context(|| {
                format!(
                    "ParticleSystem {} in {}",
                    src.path_id, self.files[src.file].name
                )
            })
            .map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{managed::Value, typetree::TypeNode};

    #[test]
    fn particle_payload_validates_then_shares_and_detaches() -> Result<()> {
        let node = |ty: &str, name: &str, level: u8, size: i32| TypeNode {
            type_name: ty.into(),
            name: name.into(),
            byte_size: size,
            level,
            is_array: false,
            meta_flag: 0,
        };
        let tree = Arc::new(TypeTree {
            nodes: vec![
                node("ParticleSystem", "Base", 0, 8),
                node("int", "randomSeed", 1, 4),
                node("InitialModule", "InitialModule", 1, 4),
                node("float", "startSize", 2, 4),
            ],
        });
        let bytes = [42i32.to_le_bytes(), 2.5f32.to_le_bytes()].concat();
        assert!(ParticleSource::checked(tree.clone(), bytes[..7].to_vec()).is_err());
        let expected = tree.decode(&bytes)?;
        let (header, source) = ParticleSource::checked(tree, bytes)?;
        assert_eq!(header.int("randomSeed"), Some(42));
        assert!(header.get("InitialModule").is_none());
        assert!(source.resident().1.is_none());
        assert_eq!(source.owned_fields()?, expected);
        assert!(source.resident().1.is_none());
        let sibling = source.clone();
        assert_eq!(source.fields()?, &expected);
        assert!(std::ptr::eq(sibling.fields()?, source.fields()?));
        let mut local = source.owned_fields()?;
        assert!(local.set("InitialModule.startSize", Value::Float(7.0)));
        assert_eq!(sibling.fields()?, &expected);
        assert_eq!(
            local.fields("InitialModule").unwrap().float("startSize"),
            Some(7.0)
        );
        Ok(())
    }
}
