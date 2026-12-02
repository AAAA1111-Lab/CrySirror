// SPDX-License-Identifier: MPL-2.0
//! Per-player UnityEngine.Object identities and the display subsystem state used
//! by HDRP. Native calls receive guest handles, never pointers into the host.
use crate::types::RegisteredTypes;
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RenderPipelineAsset {
    pub serialized_file: String,
    pub path_id: i64,
    pub assembly: String,
    pub namespace: String,
    pub class: String,
}

/// One display instance supplied by a host XR provider. A display can exist
/// before it starts running, so enumeration includes every registered instance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct XrDisplay {
    pub id: u64,
    pub disable_legacy_renderer: bool,
    pub srgb: bool,
    pub texture_layout: i32,
}

#[derive(Default)]
pub(crate) struct UnityObjects {
    assets: HashMap<(String, i64), i32>,
    objects: Vec<AssetObject>,
    active: Option<i32>,
    displays: Vec<XrDisplay>,
    subsystem_classes: SubsystemClasses,
    pub(super) object_offset: Option<i32>,
    pub(super) hdrp: Option<HdrpStatics>,
}
// Class registrations outlive individual instances. A provider may register
// before Unity constructs its managed class map, or after the first query.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum ProviderClass {
    XrDisplay,
}

#[derive(Default)]
struct SubsystemClasses {
    pending: Vec<ProviderClass>,
    registered: Vec<ProviderClass>,
    scripting_classes: HashMap<ProviderClass, u32>,
    display_type: Option<u32>,
}

impl SubsystemClasses {
    fn register(&mut self, class: ProviderClass) {
        if self.pending.contains(&class) || self.registered.contains(&class) {
            return;
        }
        if let Some(display_type) = self.display_type {
            self.registered.push(class);
            self.scripting_classes.insert(class, display_type);
        } else {
            self.pending.push(class);
        }
    }

    fn construct(&mut self, display_type: u32) {
        self.display_type = Some(display_type);
        self.registered.append(&mut self.pending);
        for class in &self.registered {
            match class {
                ProviderClass::XrDisplay => self.scripting_classes.insert(*class, display_type),
            };
        }
    }
}
struct AssetObject {
    type_def: u32,
    alive: bool,
}

#[derive(Debug, Default)]
pub(crate) struct HdrpStatics {
    // Initialized by XRSystem..cctor. customLayout is a nullable delegate.
    pub(super) custom_layout: Option<u64>,
    pub(super) display_list: Vec<u64>,
}

pub(crate) fn derives(types: &RegisteredTypes, mut class: u32, base: u32) -> Result<bool> {
    for _ in 0..256 {
        if class == base {
            return Ok(true);
        }
        let parent = types.metadata.parent_type(class)?;
        if parent == u32::MAX {
            return Ok(false);
        }
        class = types.class_definition(parent)?;
    }
    anyhow::bail!("invalid or cyclic Unity class inheritance")
}
impl UnityObjects {
    pub(crate) fn set_pipeline(
        &mut self,
        types: &RegisteredTypes,
        asset: Option<RenderPipelineAsset>,
    ) -> Result<()> {
        let Some(asset) = asset else {
            self.active = Some(0);
            return Ok(());
        };
        ensure!(
            !asset.serialized_file.is_empty() && asset.path_id != 0,
            "invalid Unity serialized object identity"
        );
        let owner = types
            .metadata
            .named_type(&asset.assembly, &asset.namespace, &asset.class)?;
        let expected = types.metadata.named_type(
            "UnityEngine.CoreModule.dll",
            "UnityEngine.Rendering",
            "RenderPipelineAsset",
        )?;
        ensure!(
            derives(types, owner, expected)?,
            "serialized graphics-settings object is not a RenderPipelineAsset"
        );
        let key = (asset.serialized_file, asset.path_id);
        let handle = if let Some(&handle) = self.assets.get(&key) {
            let object = self.object(handle)?;
            ensure!(
                object.type_def == owner && object.alive,
                "pipeline identity no longer denotes the same live asset"
            );
            handle
        } else {
            ensure!(self.objects.len() < 65536, "too many Unity object handles");
            self.objects.try_reserve(1)?;
            self.assets.try_reserve(1)?;
            let handle = i32::try_from(self.objects.len() + 1)?;
            self.objects.push(AssetObject {
                type_def: owner,
                alive: true,
            });
            self.assets.insert(key, handle);
            handle
        };
        self.active = Some(handle);
        Ok(())
    }
    fn object(&self, handle: i32) -> Result<&AssetObject> {
        let index = usize::try_from(handle)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .context("invalid Unity object handle")?;
        self.objects
            .get(index)
            .context("unknown Unity object handle")
    }
    pub(crate) fn pipeline(&self) -> Result<i32> {
        self.active.context("GraphicsSettings.currentRenderPipeline needs the selected player GraphicsSettings and QualitySettings")
    }
    pub(crate) fn equal(&self, a: i32, b: i32) -> Result<bool> {
        let left = if a != 0 { Some(self.object(a)?) } else { None };
        let right = if b != 0 { Some(self.object(b)?) } else { None };
        Ok(match (left, right) {
            (None, None) => true,
            (Some(x), None) | (None, Some(x)) => !x.alive,
            (Some(_), Some(_)) => a == b,
        })
    }
    pub(crate) fn set_displays(&mut self, displays: Vec<XrDisplay>) -> Result<()> {
        ensure!(displays.len() <= 256, "too many XR display instances");
        let mut ids = std::collections::HashSet::new();
        ensure!(
            displays.iter().all(|d| d.id != 0 && ids.insert(d.id)),
            "invalid or duplicate XR subsystem identity"
        );
        if !displays.is_empty() {
            self.subsystem_classes.register(ProviderClass::XrDisplay);
        }
        self.displays = displays;
        Ok(())
    }
    pub(crate) fn displays(&self) -> &[XrDisplay] {
        &self.displays
    }
    pub(crate) fn construct_subsystem_class_map(&mut self, display_type: u32) {
        self.subsystem_classes.construct(display_type);
    }

    pub(crate) fn configure_hdrp_displays(&mut self, display_type: u32) {
        let hdrp = self.hdrp.get_or_insert_with(Default::default);
        hdrp.display_list.clear();
        // XRDisplaySubsystem inherits IntegratedSubsystem. Only providers
        // mapped to this concrete managed type contribute instances.
        if self
            .subsystem_classes
            .scripting_classes
            .get(&ProviderClass::XrDisplay)
            == Some(&display_type)
        {
            for display in &mut self.displays {
                hdrp.display_list.push(display.id);
                display.disable_legacy_renderer = true;
                display.srgb = true;
                display.texture_layout = 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripting_class_map_publishes_pending_and_accepts_late_providers() {
        let mut pending = SubsystemClasses::default();
        pending.register(ProviderClass::XrDisplay);
        pending.register(ProviderClass::XrDisplay);
        assert_eq!(pending.pending, &[ProviderClass::XrDisplay]);
        assert!(pending.scripting_classes.is_empty());
        pending.construct(5964);
        assert!(pending.pending.is_empty());
        assert_eq!(pending.registered, &[ProviderClass::XrDisplay]);
        assert_eq!(pending.scripting_classes[&ProviderClass::XrDisplay], 5964);

        let mut late = SubsystemClasses::default();
        late.construct(5964);
        assert!(late.registered.is_empty() && late.scripting_classes.is_empty());
        late.register(ProviderClass::XrDisplay);
        late.register(ProviderClass::XrDisplay);
        assert_eq!(late.registered, pending.registered);
        assert_eq!(late.scripting_classes, pending.scripting_classes);
    }
}
