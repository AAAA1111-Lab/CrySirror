// SPDX-License-Identifier: MPL-2.0
//! Bounded ERIS loose-source adapter using the native CrySirror host.
#![forbid(unsafe_code)]
mod design;
mod source;
mod vm;

use anyhow::{Result, ensure};
use crysirror_core::{state::ClientId, vm::VmAdapter};
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use source::{is_eris_bootstrap, project_folder};
pub const ENGINE_ID: &str = "yuris";
pub const CANVAS: [u32; 2] = [800, 600];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub root: String,
    pub scripts: Vec<String>,
    pub font: String,
}
impl Config {
    pub fn validate(&self) -> Result<()> {
        source::relative(&self.root)?;
        ensure!(
            !self.scripts.is_empty() && self.scripts.len() <= 128,
            "ERIS scenario count"
        );
        let prefix = format!("{}/script/UserScript/", self.root);
        let mut seen = std::collections::BTreeSet::new();
        for p in &self.scripts {
            source::relative(p)?;
            ensure!(
                p.strip_prefix(&prefix).is_some_and(
                    |name| !name.contains('/') && name.to_ascii_lowercase().ends_with(".txt")
                ) && seen.insert(p.to_ascii_lowercase()),
                "unsupported or duplicate ERIS loose scenario path"
            );
        }
        ensure!(
            !self.font.is_empty()
                && self.font.len() <= 128
                && !self.font.chars().any(char::is_control),
            "ERIS font alias"
        );
        Ok(())
    }
}
struct Factory;
impl VmFactory for Factory {
    fn create(&self, client: ClientId, spec: &ClientSpec) -> Result<Box<dyn VmAdapter>> {
        ensure!(
            spec.program.is_empty(),
            "ERIS requires original scenario source"
        );
        Ok(Box::new(vm::Runtime::new(
            client,
            serde_json::from_value(spec.config.clone())?,
        )?))
    }
}
pub fn register(registry: &mut AdapterRegistry) -> Result<()> {
    registry.register(ENGINE_ID, Arc::new(Factory))
}
