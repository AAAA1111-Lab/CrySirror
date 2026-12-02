use super::{
    json::{self, Json},
    read_bounded, simple_name, DeploymentLimits,
};
use crate::{Error, Result};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrameworkVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub prerelease: Option<String>,
}
impl FrameworkVersion {
    pub fn parse(text: &str) -> Result<Self> {
        let core = text.split_once('+').map_or(text, |p| p.0);
        let (number, prerelease) = core
            .split_once('-')
            .map_or((core, None), |(n, p)| (n, Some(p.to_string())));
        let parts = number.split('.').collect::<Vec<_>>();
        if parts.len() != 3
            || parts.iter().any(|p| {
                p.is_empty()
                    || p.len() > 1 && p.starts_with('0')
                    || !p.bytes().all(|c| c.is_ascii_digit())
            })
        {
            return Err(Error::BadImage(format!("invalid framework version {text}")));
        }
        if prerelease.as_ref().is_some_and(|p| {
            p.is_empty()
                || p.split('.').any(|s| {
                    s.is_empty() || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
        }) {
            return Err(Error::BadImage(format!(
                "invalid framework prerelease {text}"
            )));
        }
        let parse = |p: &str| {
            p.parse()
                .map_err(|_| Error::BadImage("framework version component overflow".into()))
        };
        Ok(Self {
            major: parse(parts[0])?,
            minor: parse(parts[1])?,
            patch: parse(parts[2])?,
            prerelease,
        })
    }
}
impl std::fmt::Display for FrameworkVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.prerelease {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}
impl Ord for FrameworkVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        let order =
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if order != Ordering::Equal {
            return order;
        }
        match (&self.prerelease, &other.prerelease) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => {
                let mut a = a.split('.');
                let mut b = b.split('.');
                loop {
                    match (a.next(), b.next()) {
                        (None, None) => return Ordering::Equal,
                        (None, Some(_)) => return Ordering::Less,
                        (Some(_), None) => return Ordering::Greater,
                        (Some(a), Some(b)) => {
                            let order = match (a.parse::<u64>(), b.parse::<u64>()) {
                                (Ok(a), Ok(b)) => a.cmp(&b),
                                (Ok(_), Err(_)) => Ordering::Less,
                                (Err(_), Ok(_)) => Ordering::Greater,
                                _ => a.cmp(b),
                            };
                            if order != Ordering::Equal {
                                return order;
                            }
                        }
                    }
                }
            }
        }
    }
}
impl PartialOrd for FrameworkVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RollForward {
    Disable,
    LatestPatch,
    #[default]
    Minor,
    LatestMinor,
    Major,
    LatestMajor,
}
impl RollForward {
    pub fn parse(text: &str) -> Result<Self> {
        match text.to_ascii_lowercase().as_str() {
            "disable" => Ok(Self::Disable),
            "latestpatch" => Ok(Self::LatestPatch),
            "minor" => Ok(Self::Minor),
            "latestminor" => Ok(Self::LatestMinor),
            "major" => Ok(Self::Major),
            "latestmajor" => Ok(Self::LatestMajor),
            _ => Err(Error::BadImage(format!(
                "unknown rollForward setting {text}"
            ))),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameworkRequest {
    pub name: String,
    pub version: FrameworkVersion,
    pub roll_forward: RollForward,
    pub apply_patches: bool,
}
impl FrameworkRequest {
    fn allows(&self, candidate: &FrameworkVersion, allow_prerelease: bool) -> bool {
        if candidate < &self.version {
            return false;
        }
        if candidate.prerelease.is_some() && self.version.prerelease.is_none() && !allow_prerelease
        {
            return false;
        }
        match self.roll_forward {
            RollForward::Disable => candidate == &self.version,
            RollForward::LatestPatch => {
                candidate.major == self.version.major && candidate.minor == self.version.minor
            }
            RollForward::Minor | RollForward::LatestMinor => candidate.major == self.version.major,
            RollForward::Major | RollForward::LatestMajor => true,
        }
    }
    pub fn select(
        &self,
        versions: &[FrameworkVersion],
        allow_prerelease: bool,
    ) -> Result<FrameworkVersion> {
        let mut compatible = versions
            .iter()
            .filter(|v| self.allows(v, allow_prerelease))
            .cloned()
            .collect::<Vec<_>>();
        compatible.sort();
        if compatible.is_empty() {
            return Err(Error::TypeLoad(format!(
                "no installed {} version satisfies {} with {:?}",
                self.name, self.version, self.roll_forward
            )));
        }
        if self.roll_forward == RollForward::Disable {
            return Ok(compatible.remove(0));
        }
        if !self.apply_patches && compatible.iter().any(|v| v == &self.version) {
            return Ok(self.version.clone());
        }
        let chosen = match self.roll_forward {
            RollForward::LatestMajor => compatible.last().unwrap().clone(),
            RollForward::LatestMinor => compatible.last().unwrap().clone(),
            RollForward::Minor | RollForward::Major | RollForward::LatestPatch => {
                let first = &compatible[0];
                compatible
                    .iter()
                    .filter(|v| v.major == first.major && v.minor == first.minor)
                    .last()
                    .unwrap()
                    .clone()
            }
            RollForward::Disable => unreachable!(),
        };
        Ok(chosen)
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuntimeConfiguration {
    pub tfm: Option<String>,
    pub frameworks: Vec<FrameworkRequest>,
    pub included_frameworks: Vec<FrameworkRequest>,
    pub additional_probing_paths: Vec<String>,
    pub properties: BTreeMap<String, Json>,
}
fn settings(value: &Json, base: (RollForward, bool)) -> Result<(RollForward, bool)> {
    let modern = value.text("rollForward")?;
    let patches = value.get("applyPatches")?.map(Json::boolean).transpose()?;
    let legacy = value
        .get("rollForwardOnNoCandidateFx")?
        .map(Json::unsigned)
        .transpose()?;
    if modern.is_some() && (patches.is_some() || legacy.is_some()) {
        return Err(Error::BadImage(
            "runtimeconfig cannot combine rollForward with applyPatches/rollForwardOnNoCandidateFx"
                .into(),
        ));
    }
    let mode = if let Some(modern) = modern {
        RollForward::parse(modern)?
    } else {
        match legacy {
            None => base.0,
            Some(0) => RollForward::LatestPatch,
            Some(1) => RollForward::Minor,
            Some(2) => RollForward::Major,
            _ => return Err(Error::BadImage("invalid rollForwardOnNoCandidateFx".into())),
        }
    };
    Ok((mode, patches.unwrap_or(base.1)))
}
impl RuntimeConfiguration {
    pub fn parse(bytes: &[u8], limits: &DeploymentLimits) -> Result<Self> {
        let root = json::parse(bytes, limits.max_config_bytes, limits.max_json_nodes)?;
        let options = root.required("runtimeOptions")?;
        if matches!(options, Json::Null) {
            return Ok(Self::default());
        }
        options.object()?;
        let defaults = settings(options, (RollForward::Minor, true))?;
        let mut config = Self {
            tfm: options.text("tfm")?.map(str::to_string),
            ..Self::default()
        };
        let request = |value: &Json, included: bool| -> Result<FrameworkRequest> {
            let name = value.required("name")?.string()?.to_string();
            simple_name(&name)?;
            let version = FrameworkVersion::parse(value.required("version")?.string()?)?;
            let (roll_forward, apply_patches) = if included {
                (RollForward::Disable, false)
            } else {
                settings(value, defaults)?
            };
            Ok(FrameworkRequest {
                name,
                version,
                roll_forward,
                apply_patches,
            })
        };
        if let Some(framework) = options.get("framework")? {
            config.frameworks.push(request(framework, false)?);
        }
        if let Some(frameworks) = options.get("frameworks")? {
            for value in frameworks.array()? {
                config.frameworks.push(request(value, false)?);
            }
        }
        if let Some(frameworks) = options.get("includedFrameworks")? {
            for value in frameworks.array()? {
                config.included_frameworks.push(request(value, true)?);
            }
        }
        if !config.frameworks.is_empty() && !config.included_frameworks.is_empty() {
            return Err(Error::BadImage(
                "runtimeconfig mixes framework and includedFrameworks".into(),
            ));
        }
        let mut names = HashSet::new();
        for framework in config.frameworks.iter().chain(&config.included_frameworks) {
            if !names.insert(&framework.name) {
                return Err(Error::BadImage("duplicate runtimeconfig framework".into()));
            }
        }
        if config.frameworks.len() + config.included_frameworks.len() > limits.max_frameworks {
            return Err(Error::ResourceLimit(
                "framework count limit exceeded".into(),
            ));
        }
        if let Some(paths) = options.get("additionalProbingPaths")? {
            match paths {
                Json::String(path) => config.additional_probing_paths.push(path.clone()),
                Json::Array(paths) => {
                    for path in paths {
                        config.additional_probing_paths.push(path.string()?.into());
                    }
                }
                _ => {
                    return Err(Error::BadImage(
                        "additionalProbingPaths must be a string or string array".into(),
                    ))
                }
            }
        }
        if let Some(properties) = options.get("configProperties")? {
            for (name, value) in properties.object()? {
                config.properties.insert(name.clone(), value.clone());
            }
        }
        Ok(config)
    }
    pub fn read(path: &Path, limits: &DeploymentLimits) -> Result<Self> {
        Self::parse(&read_bounded(path, limits.max_config_bytes)?, limits)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedFramework {
    pub name: String,
    pub version: FrameworkVersion,
    pub directory: PathBuf,
    pub configuration: RuntimeConfiguration,
}

pub(super) fn resolve_frameworks(
    configuration: &RuntimeConfiguration,
    roots: &[PathBuf],
    allow_prerelease: bool,
    limits: &DeploymentLimits,
) -> Result<Vec<ResolvedFramework>> {
    let mut requests: BTreeMap<String, Vec<FrameworkRequest>> = BTreeMap::new();
    for request in &configuration.frameworks {
        requests
            .entry(request.name.clone())
            .or_default()
            .push(request.clone());
    }
    let mut resolved: BTreeMap<String, ResolvedFramework> = BTreeMap::new();
    for _ in 0..limits.max_frameworks.saturating_mul(4).max(1) {
        if requests.len() > limits.max_frameworks {
            return Err(Error::ResourceLimit(
                "framework dependency graph exceeds limit".into(),
            ));
        }
        let mut changed = false;
        for (name, constraints) in requests.clone() {
            let mut available = BTreeMap::new();
            let mut directory_count = 0;
            for root in roots {
                let directory = root.join("shared").join(&name);
                if !directory.is_dir() {
                    continue;
                }
                for entry in std::fs::read_dir(&directory)? {
                    let entry = entry?;
                    directory_count += 1;
                    if directory_count > limits.max_probe_entries {
                        return Err(Error::ResourceLimit(
                            "installed framework directory count exceeds limit".into(),
                        ));
                    }
                    if !entry.file_type()?.is_dir() {
                        continue;
                    }
                    if let Some(text) = entry.file_name().to_str() {
                        if let Ok(version) = FrameworkVersion::parse(text) {
                            available.entry(version).or_insert(entry.path());
                        }
                    }
                }
            }
            let representative = constraints
                .iter()
                .max_by(|a, b| a.version.cmp(&b.version))
                .unwrap();
            let candidates = available
                .keys()
                .filter(|v| constraints.iter().all(|r| r.allows(v, allow_prerelease)))
                .cloned()
                .collect::<Vec<_>>();
            let version = representative.select(&candidates, allow_prerelease)?;
            if resolved
                .get(&name)
                .is_some_and(|old| old.version == version)
            {
                continue;
            }
            let directory = std::fs::canonicalize(&available[&version])?;
            let config_path = directory.join(format!("{name}.runtimeconfig.json"));
            let child = if config_path.is_file() {
                RuntimeConfiguration::read(&config_path, limits)?
            } else {
                RuntimeConfiguration::default()
            };
            for request in &child.frameworks {
                let list = requests.entry(request.name.clone()).or_default();
                if !list.contains(request) {
                    list.push(request.clone());
                }
            }
            resolved.insert(
                name.clone(),
                ResolvedFramework {
                    name,
                    version,
                    directory,
                    configuration: child,
                },
            );
            changed = true;
        }
        if !changed {
            return Ok(resolved.into_values().collect());
        }
    }
    Err(Error::TypeLoad(
        "framework dependency resolution did not converge".into(),
    ))
}
