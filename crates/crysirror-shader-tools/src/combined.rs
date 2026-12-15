// SPDX-License-Identifier: MPL-2.0
//! GLSL needs a separate combined texture unit for each image/sampler pair.
//! Keep aliases private to translation. Both units refer to the original
//! texture in the console bind group, with their own sampler bindings.
use anyhow::{Context, Result, ensure};
use naga::{Expression, Module, ResourceBinding};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Aliases(BTreeMap<ResourceBinding, ResourceBinding>);

impl Aliases {
    pub fn original(&self, binding: ResourceBinding) -> ResourceBinding {
        self.0.get(&binding).copied().unwrap_or(binding)
    }
}

pub fn split(module: &mut Module) -> Result<Aliases> {
    let globals = &mut module.global_variables;
    let mut occupied: BTreeSet<_> = globals.iter().filter_map(|(_, g)| g.binding).collect();
    let mut aliases = Aliases::default();
    let mut first = BTreeMap::new();
    let mut pairs = BTreeMap::new();
    for function in module
        .functions
        .iter_mut()
        .map(|(_, f)| f)
        .chain(module.entry_points.iter_mut().map(|e| &mut e.function))
    {
        let mut replacements = BTreeMap::new();
        for (_, expr) in function.expressions.iter() {
            let Expression::ImageSample { image, sampler, .. } = *expr else {
                continue;
            };
            let (Expression::GlobalVariable(tex), Expression::GlobalVariable(samp)) =
                (&function.expressions[image], &function.expressions[sampler])
            else {
                // Indirect accesses remain subject to Naga's pairing check.
                continue;
            };
            let target = if first.entry(*tex).or_insert(*samp) == samp {
                *tex
            } else if let Some(&id) = pairs.get(&(*tex, *samp)) {
                id
            } else {
                let mut copy = globals[*tex].clone();
                let binding = copy.binding.context("sampled image without binding")?;
                let mut id = binding;
                while occupied.contains(&id) {
                    id.binding = id
                        .binding
                        .checked_add(1)
                        .context("texture alias binding overflow")?;
                }
                occupied.insert(id);
                aliases.0.insert(id, binding);
                copy.binding = Some(id);
                copy.name = None;
                let handle = globals.append(copy, naga::Span::UNDEFINED);
                pairs.insert((*tex, *samp), handle);
                handle
            };
            ensure!(
                replacements
                    .insert(image, target)
                    .is_none_or(|prev| prev == target),
                "a shared image expression is used with different samplers"
            );
        }
        for (handle, target) in replacements {
            function.expressions[handle] = Expression::GlobalVariable(target);
        }
    }
    Ok(aliases)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUAL: &str = r#"
        override scale: f32 = 0.5;
        @group(0) @binding(7) var img: texture_2d<f32>;
        @group(0) @binding(8) var clamp_s: sampler;
        @group(1) @binding(5) var repeat_s: sampler;
        fn fog(uv: vec2f) -> vec4f {
            return textureSampleLevel(img, clamp_s, uv, 0.);
        }
        @fragment fn fs_main() -> @location(0) vec4f {
            let uv = vec2f(1.1, 0.4);
            return fog(uv) + textureSampleLevel(img, repeat_s, uv, 0.)
              + textureSampleLevel(img, repeat_s, uv * scale, 0.) + textureLoad(img, vec2i(0), 0);
        }
    "#;

    #[test]
    fn split_uses_two_units_but_only_one_host_image() -> Result<()> {
        let module = naga::front::wgsl::parse_str(DUAL)?;
        let dir = std::env::temp_dir().join(format!("combined-samplers-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let result = crate::export_switch(&dir, "dual", &module);
        let _ = std::fs::remove_file(dir.join("dual.glsl"));
        let _ = std::fs::remove_dir(dir);
        let manifest = result?;
        let textures: Vec<_> = manifest["bindings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["kind"] == "texture")
            .collect();
        assert_eq!(textures.len(), 2);
        assert_ne!(textures[0]["slot"], textures[1]["slot"]);
        let pairs = manifest["combined_samplers"].as_array().unwrap();
        assert_eq!(pairs.len(), 2);
        for sampler in [[0, 8], [1, 5]] {
            assert!(
                pairs
                    .iter()
                    .any(|p| p["texture"] == serde_json::json!([0, 7])
                        && p["sampler"] == serde_json::json!(sampler))
            );
        }
        Ok(())
    }
}
