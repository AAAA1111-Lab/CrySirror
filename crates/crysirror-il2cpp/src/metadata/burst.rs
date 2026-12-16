// SPDX-License-Identifier: MPL-2.0
use super::*;

impl Metadata<'_> {
    pub(crate) fn owner_methods(&self, owner: u32) -> Result<Range<usize>> {
        let ty = self
            .types
            .get(owner as usize)
            .context("invalid delegate owner")?;
        row_range(u32_at(ty, 36), u16_at(ty, 64).into(), self.methods.len())
    }

    pub(crate) fn owner_fields(&self, owner: u32) -> Result<impl Iterator<Item = (u32, u32)> + '_> {
        let ty = self
            .types
            .get(owner as usize)
            .context("invalid static field owner")?;
        let range = row_range(u32_at(ty, 32), u16_at(ty, 68).into(), self.fields.len())?;
        Ok(range.map(|i| (u32_at(&self.fields[i], 4), u32_at(&self.fields[i], 8))))
    }

    pub(crate) fn object_flags(&self, owner: u32) -> Result<(u32, u32)> {
        let ty = self
            .types
            .get(owner as usize)
            .context("invalid allocation owner")?;
        Ok((u32_at(ty, 28), u32_at(ty, 80)))
    }

    pub(crate) fn parent_type(&self, row: u32) -> Result<u32> {
        let ty = self
            .types
            .get(row as usize)
            .context("invalid delegate class")?;
        Ok(u32_at(ty, 16))
    }

    pub(crate) fn named_type(&self, image: &str, namespace: &str, name: &str) -> Result<u32> {
        Ok(self.top_level_type(image, namespace, name)?.try_into()?)
    }
}

impl Metadata<'_> {
    pub(crate) fn attributes_v27(&self, image_name: &str, token: u32) -> Result<Vec<u32>> {
        ensure!(self.version == 27, "unsupported IL2CPP attribute encoding");
        let image = self
            .images
            .iter()
            .find(|i| self.string(u32_at(*i, 0)).ok() == Some(image_name))
            .context("missing attribute owner image")?;
        let rows = rows::<12>(self.attribute_directory)?;
        let types = super::rows::<4>(self.attribute_types)?;
        let range = row_range(u32_at(image, 32), u32_at(image, 36), rows.len())?;
        let mut matches = rows[range].iter().filter(|r| u32_at(*r, 0) == token);
        let Some(entry) = matches.next() else {
            return Ok(Vec::new());
        };
        ensure!(
            matches.next().is_none(),
            "duplicate custom attribute record"
        );
        let range = row_range(u32_at(entry, 4), u32_at(entry, 8), types.len())?;
        Ok(types[range]
            .iter()
            .map(|row| u32::from_le_bytes(*row))
            .collect())
    }
}

impl Metadata<'_> {
    pub(crate) fn image_types_for_burst(&self, image: &str, owner: u32) -> Result<bool> {
        Ok(self.image_types(image)?.contains(&(owner as usize)))
    }
}

impl Metadata<'_> {
    pub(crate) fn string_literal(&self, index: u32) -> Result<&str> {
        let table = rows::<8>(self.literals)?;
        let row = table
            .get(index as usize)
            .context("invalid string literal index")?;
        let range = row_range(u32_at(row, 4), u32_at(row, 0), self.literal_bytes.len())?;
        Ok(std::str::from_utf8(&self.literal_bytes[range])?)
    }
}

impl Metadata<'_> {
    pub(crate) fn runtime_class_token(&self, owner: u32) -> Result<u32> {
        let row = self
            .types
            .get(owner as usize)
            .context("invalid RGCTX type owner")?;
        let token = u32_at(row, 84);
        ensure!(
            token >> 24 == 2 && token & 0x00ff_ffff != 0,
            "invalid RGCTX TypeDef token"
        );
        Ok(token)
    }
    pub(crate) fn sole_generic_parameter(&self, owner: u32, method: bool) -> Result<u32> {
        let range=self.generic_parameter_range(owner,method)?;
        ensure!(range.len()==1,"expected a single generic parameter");
        Ok(range.start as u32)
    }

    pub(crate) fn generic_parameter_range(&self,owner:u32,method:bool)->Result<Range<usize>>{
        let idx = if method {
            ensure!(
                (owner as usize) < self.methods.len(),
                "invalid generic method owner"
            );
            u32_at(self.methods.row(owner as usize).parameters_and_flags, 4)
        } else {
            u32_at(
                self.types
                    .get(owner as usize)
                    .context("invalid generic class owner")?,
                24,
            )
        };
        let arity=self.generic_arity(idx,owner,method)?;
        ensure!(arity>0,"missing generic parameters");
        row_range(u32_at(&self.generic_containers[idx as usize],12),u32::try_from(arity)?,self.generic_parameters.len())
    }
}

impl Metadata<'_> {
    /// v29 stores a serialized attribute blob followed by a separate
    /// (owner token, blob offset) table. This lookup only resolves the real
    /// constructors, not their argument payloads or reflection objects.
    pub(crate) fn attribute_constructors_v29(
        &self,
        image_name: &str,
        token: u32,
    ) -> Result<Vec<u32>> {
        ensure!(self.version == 29, "unsupported IL2CPP attribute blob encoding");
        let mut images = self.images.iter()
            .filter(|image| self.string(u32_at(*image, 0)).ok() == Some(image_name));
        let image = images.next().context("missing attribute owner image")?;
        ensure!(images.next().is_none(), "ambiguous attribute owner image");
        // In v27 these table positions held the directory and type lists,
        // respectively. In the v29 reader the blob comes before the ranges.
        let ranges = rows::<8>(self.attribute_types)?;
        let region = row_range(u32_at(image, 32), u32_at(image, 36), ranges.len())?;
        let mut matching = region.filter(|&row| u32_at(&ranges[row], 0) == token);
        let Some(row) = matching.next() else { return Ok(Vec::new()); };
        ensure!(matching.next().is_none(), "ambiguous serialized attribute range");
        let start = u32_at(&ranges[row], 4) as usize;
        let end = u32_at(ranges.get(row + 1).context("missing attribute range end")?, 4) as usize;
        let data = self.attribute_directory.get(start..end).context("invalid attribute blob extent")?;
        let methods = v29_attribute_prefix(data)?;
        for &method in &methods {
            let definition = self.runtime_method(method)?;
            ensure!(
                definition.name == ".ctor" && definition.flags & 0x1810 == 0x1800,
                "attribute entry does not name an instance constructor"
            );
        }
        Ok(methods)
    }
}

fn v29_attribute_prefix(data: &[u8]) -> Result<Vec<u32>> {
    let (&count, bytes) = data.split_first().context("empty attribute blob")?;
    // v29 uses a compressed count. This audited layout needs only the
    // canonical one-byte form; unsupported wider streams fail closed.
    ensure!(count < 0x80, "unsupported v29 attribute count encoding");
    let prefix = bytes.get(..usize::from(count)*4).context("truncated attribute constructor table")?;
    Ok(prefix.chunks_exact(4).map(|row| u32_at(row, 0)).collect())
}

#[cfg(test)]
#[test]
fn v29_attribute_prefix_keeps_ctor_order_and_rejects_truncation() -> Result<()> {
    assert_eq!(v29_attribute_prefix(&[2, 12, 0, 0, 0, 3, 0, 0, 0, 9, 8])?, [12, 3]);
    assert!(v29_attribute_prefix(&[2, 12, 0, 0, 0, 3, 0, 0]).is_err());
    assert!(v29_attribute_prefix(&[0xff, 0, 0, 0, 0]).is_err());
    assert!(v29_attribute_prefix(&[]).is_err());
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires installed SAMABAKE_ROOT"]
fn installed_v29_burst_attribute_constructor_table() -> Result<()> {
    let path = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let image = std::fs::read(path.join("GameAssembly.dll"))?;
    let mut bytes = std::fs::read(path.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory = super::player_directory::read(&mut bytes, &image)?.context("v29 native metadata directory")?;
    let metadata = directory.metadata(&bytes)?;
    let types = crate::types::RegisteredTypes::parse(&metadata, &image)?;
    let constructors = metadata.attribute_constructors_v29("Unity.Collections.dll", 0x06000059)?;
    assert_eq!(constructors.len(), 2);
    for (method, (image, ns, owner)) in constructors.iter().copied().zip([
        ("UnityEngine.CoreModule.dll", "AOT", "MonoPInvokeCallbackAttribute"),
        ("Unity.Burst.dll", "Unity.Burst", "BurstCompileAttribute"),
    ]) {
        let ctor = types.method_definition(method)?;
        assert_eq!((ctor.image, ctor.namespace, ctor.class, ctor.name), (image, ns, owner, ".ctor"));
    }
    assert!(metadata.attribute_constructors_v29("Unity.Collections.dll", 0x06000063)?.is_empty());
    for (rva, expected) in [
        (0x41a6538, "--burst-disable-compilation"),
        (0x41a6530, "--burst-force-sync-compilation"),
    ] {
        let crate::UsageIdentity::StringLiteral { index } =
            crate::RuntimeMetadata::describe(&types, rva)? else { anyhow::bail!("option is not a string literal") };
        assert_eq!(metadata.string_literal(index)?, expected);
    }
    Ok(())
}
