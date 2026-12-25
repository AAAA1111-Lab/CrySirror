//! SystemData.dat (6D5904 load at script construction, 6D5ABC write): the
//! svar calculator bank plus the flog/llog read logs and read-line marks.
//!
//! Native writes it before each dat save/load and on shutdown (6E1304).
//! This host has no synchronous shutdown hook for a VM, so a changed state
//! is also written at most every two seconds. The file holds a tagged
//! CrySirror body. Original IMOSYSDATA12 files are read only.
use super::*;
use crysirror_core::service::ClientStorage;

pub(super) const FILE: &str = "SystemData.dat";
const TAG: &[u8; 16] = b"CrySirrorQLIEsd\0";
const VERSION: u32 = 1;
const LIMIT: u64 = 32 * 1024 * 1024;
const PERIOD_MS: u64 = 2000;

/// Native 508FAC/50786C writes GameData\System\config.txt at shutdown; the
/// user copy lives in the save capability, the installation stays read-only.
const CONFIG: &str = "GameData/System/Config.txt";
/// (cfg property, config key) pairs read by the cfg loader.
pub(super) const CONFIG_KEYS: &[(&str, &str)] = &[
    ("fs", "FullScreen"),
    ("il", "Interlace"),
    ("fps", "FPSLimit"),
    ("fdm", "FullScreenDispMode"),
    ("sb", "StreamLength"),
    ("cs", "CacheSize"),
    ("blt", "BitBltMode"),
    ("gim", "GraphicIntegerMode"),
    ("sfs", "ScriptFrameSkip"),
    ("ms", "MessageSpeed"),
    ("mtw", "AutoPlayWaitTime"),
    ("mcw", "AutoPlayClickTime"),
];
#[derive(Default)]
pub(super) struct State {
    pub config: Option<String>,
    boot_started: bool,
    config_boot: Option<Task<Option<Vec<u8>>>>,
    shipped_config_boot: Option<Task<Option<Vec<u8>>>>,
    user_config_bytes: Option<Vec<u8>>,
    shipped_config_bytes: Option<Vec<u8>>,
    config_written: Option<u64>,
    config_write: Option<Task<()>>,
    boot: Option<Task<Option<Vec<u8>>>>,
    boot_bytes: Option<Vec<u8>>,
    overlay_boot: Option<Task<Option<(String, Vec<u8>)>>>,
    overlay_bytes: Option<(String, Vec<u8>)>,
    pub loaded: bool,
    pub(super) foreign: bool,
    pub(super) overlay_active: bool,
    write: Option<Task<()>>,
    written: Option<u64>,
    checked_at: Option<u64>,
}
#[cfg(test)]
impl State {
    pub(super) fn with_boot_tasks(
        data: Task<Option<Vec<u8>>>,
        config: Task<Option<Vec<u8>>>,
    ) -> Self {
        Self { boot_started: true, boot: Some(data), config_boot: Some(config), ..Self::default() }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Log {
    locked: bool,
    lines: Vec<String>,
    table: BTreeMap<String, String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    version: u32,
    shared: serde_json::Value,
    flog: Option<Log>,
    llog: Option<Log>,
    read_lines: Vec<(String, usize)>,
}
/// Collect lowercased base names of `svar` variables statically declared in
/// config scripts (paths containing a `config` / `config_*` segment) or inside
/// a `ConfigValueInit` label block.
pub(super) fn collect_config_svar_names(
    programs: &BTreeMap<String, Arc<crate::program::Program>>,
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for (path, program) in programs {
        let norm = path.replace('\\', "/").to_ascii_lowercase();
        let is_config_path = norm
            .split('/')
            .any(|seg| seg == "config" || seg.starts_with("config_"));
        if is_config_path {
            for ins in &program.code {
                if ins.op.eq_ignore_ascii_case("svar") && ins.args.len() >= 2 {
                    for decl in &ins.args[1..] {
                        let base = decl
                            .split('[')
                            .next()
                            .unwrap_or(decl)
                            .trim()
                            .to_ascii_lowercase();
                        if !base.is_empty() {
                            names.insert(base);
                        }
                    }
                }
            }
            continue;
        }
        // Fallback for scripts that inline ConfigValueInit outside a config/ directory.
        let mut label_pcs: Vec<usize> = program.labels.values().copied().collect();
        label_pcs.sort_unstable();
        label_pcs.dedup();
        for (label, &start_pc) in &program.labels {
            if !label.contains("configvalueinit") {
                continue;
            }
            let end_pc = label_pcs
                .iter()
                .copied()
                .find(|&pc| pc > start_pc)
                .unwrap_or(program.code.len());
            for ins in program.code.get(start_pc..end_pc).into_iter().flatten() {
                if ins.op.eq_ignore_ascii_case("svar") && ins.args.len() >= 2 {
                    for decl in &ins.args[1..] {
                        let base = decl
                            .split('[')
                            .next()
                            .unwrap_or(decl)
                            .trim()
                            .to_ascii_lowercase();
                        if !base.is_empty() {
                            names.insert(base);
                        }
                    }
                }
            }
        }
    }
    names
}

fn is_protected_progress_svar(base: &str) -> bool {
    let bare = base.strip_prefix('#').unwrap_or(base);
    bare == "runcount"
        || bare.contains("clear")
        || bare.contains("open")
        || bare.contains("unlock")
        || bare.starts_with("systemvoiceenable")
}

fn is_generic_setting_svar(base: &str) -> bool {
    let bare = base.strip_prefix('#').unwrap_or(base);
    bare.ends_with("volume")
        || bare.contains("volume_")
        || bare.ends_with("_vol")
        || bare.ends_with("mute")
        || bare.contains("mute_")
        || bare.starts_with("autoplay")
        || (bare.starts_with("autosave") && !bare.ends_with("filecount"))
        || bare.starts_with("mousegesture")
        || bare.starts_with("swipeenable")
        || (bare.starts_with("config")
            && (bare.contains("page") || bare.contains("scroll") || bare.contains("select")))
        || matches!(
            bare,
            "skipmode"
                | "keepskip"
                | "keepskipmodevalue"
                | "keepautoplay"
                | "keepautomodevalue"
                | "clickvoicestop"
                | "effectspeed"
                | "syseffectspeed"
                | "readtextcolor"
                | "selectedcolor"
                | "displaylocation"
                | "displaymusic"
                | "cursorautomove"
                | "cursorhidetime"
                | "interfacehide"
                | "interfacedesign"
                | "spacemode"
                | "sceneskipmenu"
                | "sceneskiplogenable"
                | "logjumpenable"
                | "logjumpinterval"
                | "voicescrollindex"
                | "backupconfigscroll"
                | "musicvoiceplayvolumedown"
        )
}

fn should_exclude_pc_svar(base: &str, config_svars: &BTreeSet<String>) -> bool {
    if is_protected_progress_svar(base) {
        return false;
    }
    config_svars.contains(base) || is_generic_setting_svar(base)
}

/// Remove game-setting `svar` entries decoded from a PC `SystemData.dat` so
/// local settings (or `ValueDefault.txt` defaults) are preserved.
fn filter_native_settings(
    native: &mut super::native_system_data::NativeSystemData,
    config_svars: &BTreeSet<String>,
) -> usize {
    let before = native.values.len();
    native.values.retain(|key, _| {
        let base = key.split('[').next().unwrap_or(key);
        !should_exclude_pc_svar(base, config_svars)
    });
    native
        .arrays
        .retain(|name, _| !should_exclude_pc_svar(name, config_svars));
    native
        .array_types
        .retain(|name, _| !should_exclude_pc_svar(name, config_svars));
    native
        .array_shapes
        .retain(|name, _| !should_exclude_pc_svar(name, config_svars));
    before.saturating_sub(native.values.len())
}

fn native_body(bytes: &[u8], key: u32, config_svars: &BTreeSet<String>) -> Result<Body> {
    let mut native = super::native_system_data::decode(bytes, key)?;
    filter_native_settings(&mut native, config_svars);
    let log = |entries: Vec<(String, i32)>| {
        let mut table = BTreeMap::new();
        for (name, value) in entries {
            let name = name.to_ascii_lowercase();
            if name.contains('\\') {
                table.insert(name.replace('\\', "/"), value.to_string());
            }
            table.insert(name, value.to_string());
        }
        Log { locked: false, lines: Vec::new(), table }
    };
    Ok(Body {
        version: VERSION,
        shared: serde_json::json!({
            "values": native.values, "arrays": native.arrays,
            "array_types": native.array_types, "array_shapes": native.array_shapes,
        }),
        flog: Some(log(native.flog)),
        llog: Some(log(native.llog)),
        read_lines: Vec::new(),
    })
}

pub(super) fn read(
    storage: Arc<dyn ClientStorage>,
    cancel: &crysirror_tasks::Cancellation,
    key: u32,
    config_svars: &BTreeSet<String>,
) -> Result<Option<Vec<u8>>> {
    for file in [FILE, "systemdata.dat"] {
        if let Some(local) = read_file(storage.clone(), file, cancel)? {
            return Ok(Some(local));
        }
    }
    // Seed a new local profile once from the installed PC data. The asset
    // capability cannot be a destination for any subsequent writes.
    for name in ["pcsavedata/SystemData.dat", "pcsavedata/systemdata.dat"] {
        cancel.check()?;
        let reader = match storage.open_asset(&VfsPath::new(Mount::Asset, name)?) {
            Ok(reader) => reader,
            Err(Error::NotFound) => continue,
            Err(e) => return Err(e.into()),
        };
        let bytes = crysirror_resource::read_all(reader.as_ref(), LIMIT)?;
        if super::native_system_data::is_native_system_data(&bytes) {
            cancel.check()?;
            let mut tagged = TAG.to_vec();
            serde_json::to_writer(&mut tagged, &native_body(&bytes, key, config_svars)?)?;
            ensure!(tagged.len() as u64 <= LIMIT, "QLIE imported SystemData byte budget");
            return Ok(Some(tagged));
        }
    }
    Ok(None)
}
pub(super) fn exists(storage: &dyn ClientStorage) -> Result<bool> {
    for name in [FILE, "systemdata.dat"] {
        if let Some(info) = storage.metadata(Mount::Save, name)? {
            return Ok(!info.is_directory);
        }
    }
    for name in ["pcsavedata/SystemData.dat", "pcsavedata/systemdata.dat"] {
        match storage.open_asset(&VfsPath::new(Mount::Asset, name)?) {
            Ok(reader) => {
                let mut header = [0; 28];
                let mut n = 0;
                while n < header.len() {
                    let count = reader.read_at(n as u64, &mut header[n..])?;
                    if count == 0 { break; }
                    n += count;
                }
                if super::native_system_data::is_native_system_data(&header[..n]) {
                    return Ok(true);
                }
            }
            Err(Error::NotFound) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(false)
}

/// Never replace or remove an imported PC file with a private-format body.
pub(super) fn check_destination(storage: &dyn ClientStorage, path: &VfsPath) -> Result<()> {
    if storage.metadata(path.mount(), path.relative())?.is_some() {
        let reader = storage.open_read(path)?;
        let mut prefix = [0; TAG.len()];
        let mut n = 0;
        while n < prefix.len() {
            let count = reader.read_at(n as u64, &mut prefix[n..])?;
            ensure!(count != 0, "QLIE protected SystemData destination");
            n += count;
        }
        ensure!(&prefix == TAG, "QLIE protected SystemData destination");
    }
    Ok(())
}
pub(super) fn read_file(
    storage: Arc<dyn ClientStorage>,
    file: &str,
    cancel: &crysirror_tasks::Cancellation,
) -> Result<Option<Vec<u8>>> {
    cancel.check()?;
    let Some(info) = storage.metadata(Mount::Save, file)? else {
        return Ok(None);
    };
    ensure!(
        !info.is_directory && info.size.is_none_or(|n| n <= LIMIT),
        "QLIE user data byte budget/type"
    );
    let reader = storage.open_read(&VfsPath::new(Mount::Save, file)?)?;
    Ok(Some(crysirror_resource::read_all(reader.as_ref(), LIMIT)?))
}
fn read_shipped_config(
    storage: Arc<dyn ClientStorage>,
    cancel: &crysirror_tasks::Cancellation,
) -> Result<Option<Vec<u8>>> {
    const TEXT_LIMIT: u64 = crate::program::TEXT_LIMIT as u64;
    const CANDIDATES: &[&str] = &[
        "GameData/System/config.txt",
        "GameData/System/Config.txt",
        "gamedata/system/config.txt",
        "System/config.txt",
        "System/Config.txt",
        "system/config.txt",
    ];
    for &rel in CANDIDATES {
        cancel.check()?;
        let path = VfsPath::new(Mount::Asset, rel)?;
        match storage.open_asset(&path) {
            Ok(reader) => {
                if reader.len()? <= TEXT_LIMIT {
                    return Ok(Some(crysirror_resource::read_all(reader.as_ref(), TEXT_LIMIT)?));
                }
            }
            Err(Error::NotFound) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    let find_ci = |dir: &str, target: &str| -> Result<Option<String>> {
        cancel.check()?;
        match storage.list(Mount::Asset, dir) {
            Ok(entries) => Ok(entries
                .into_iter()
                .find(|name| name.eq_ignore_ascii_case(target))),
            Err(Error::NotFound | Error::Unsupported(_)) => Ok(None),
            Err(e) => Err(e.into()),
        }
    };
    let mut resolved = None;
    if let Some(gd) = find_ci("", "gamedata")? {
        if let Some(sys) = find_ci(&gd, "system")? {
            let dir = format!("{gd}/{sys}");
            if let Some(cfg) = find_ci(&dir, "config.txt")? {
                resolved = Some(format!("{dir}/{cfg}"));
            }
        }
    }
    if resolved.is_none() {
        if let Some(sys) = find_ci("", "system")? {
            if let Some(cfg) = find_ci(&sys, "config.txt")? {
                resolved = Some(format!("{sys}/{cfg}"));
            }
        }
    }
    if let Some(rel) = resolved {
        cancel.check()?;
        let path = VfsPath::new(Mount::Asset, &rel)?;
        match storage.open_asset(&path) {
            Ok(reader) if reader.len()? <= TEXT_LIMIT => {
                return Ok(Some(crysirror_resource::read_all(reader.as_ref(), TEXT_LIMIT)?));
            }
            Ok(_) | Err(Error::NotFound) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(None)
}
fn read_native_overlay_file(
    path: std::path::PathBuf,
    cancel: &crysirror_tasks::Cancellation,
) -> Result<Option<(String, Vec<u8>)>> {
    use std::io::Read as _;
    cancel.check()?;
    let file = match std::fs::File::open(&path) {
        Ok(f) => f,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            log::warn!(
                "QLIE native SystemData overlay unreadable ({}): {error}",
                path.display()
            );
            return Ok(None);
        }
    };
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        log::warn!(
            "QLIE native SystemData overlay exceeds {} bytes ({}), ignored",
            LIMIT,
            path.display()
        );
        return Ok(None);
    }
    Ok(Some((path.display().to_string(), bytes)))
}
fn shipped_text(bytes: Option<&[u8]>, has_user_config: bool) -> Result<Option<String>> {
    let Some(bytes) = bytes else { return Ok(None) };
    match crate::program::decode_text(bytes) {
        Ok(text) => Ok(Some(text)),
        Err(error) if has_user_config => {
            log::warn!("QLIE ignoring invalid shipped config, keeping user settings: {error:#}");
            Ok(None)
        }
        Err(error) => Err(error.context("QLIE shipped config encoding")),
    }
}

fn parse_config_kv(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect()
}
fn is_unseeded_font0_stub(user_text: &str, shipped_text: &str) -> bool {
    let user = parse_config_kv(user_text);
    if user.contains_key("font[0].name") {
        return false;
    }
    let int_of = |map: &BTreeMap<String, String>, key: &str, default: i32| {
        map.get(key)
            .and_then(|v| crate::expression::parse_integer(v))
            .unwrap_or(default)
    };
    if int_of(&user, "font[0].style", 0) != 0
        || int_of(&user, "font[0].stylecolor", 0) != 0
        || int_of(&user, "font[0].aa", 1) != 1
    {
        return false;
    }
    let shipped = parse_config_kv(shipped_text);
    shipped.contains_key("font[0].name")
        || int_of(&shipped, "font[0].style", 0) != 0
        || int_of(&shipped, "font[0].stylecolor", 0) != 0
        || int_of(&shipped, "font[0].aa", 1) != 1
}
fn merge_shipped_into_unseeded_config(user_text: &str, shipped_text: &str) -> String {
    let mut user_values = BTreeMap::new();
    for line in user_text.lines() {
        if let Some((key, value)) = line.split_once('=') {
            let lower = key.trim().to_ascii_lowercase();
            // Backfill unseeded Font[0] defaults from the shipped config.
            if matches!(
                lower.as_str(),
                "font[0].style" | "font[0].stylecolor" | "font[0].aa"
            ) || (lower == "font[0].il" && crate::expression::parse_integer(value.trim()) == Some(0)) {
                continue;
            }
            user_values.insert(lower, (key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    let mut lines = Vec::new();
    for line in shipped_text.lines() {
        if let Some((key, _)) = line.split_once('=') {
            let lower = key.trim().to_ascii_lowercase();
            if let Some((name, value)) = user_values.remove(&lower) {
                lines.push(format!("{name}={value}"));
                continue;
            }
        }
        lines.push(line.to_owned());
    }
    lines.extend(
        user_values
            .into_values()
            .map(|(name, value)| format!("{name}={value}")),
    );
    lines.join("\r\n")
}
fn digest(bytes: &[u8]) -> u64 {
    // FNV-1a; only detects whether a rewrite is needed.
    bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3))
}
impl QlieVm {
    /// Returns true once SystemData has been applied (or is absent).
    pub(super) fn poll_system_data_boot(
        &mut self,
        h: &mut dyn HostServices,
        m: &mut Machine,
    ) -> Result<bool> {
        if self.system_data.loaded {
            return Ok(true);
        }
        if !self.system_data.boot_started {
            self.system_data.boot_started = true;
            let storage = h.storage(self.client)?;
            let config = storage.clone();
            let shipped_config = storage.clone();
            let key = self.save_key();
            let config_svars = collect_config_svar_names(&m.programs);
            if let Some(path) = self.config.pc_system_data_path.clone() {
                self.system_data.overlay_boot = Some(
                    self.pool
                        .spawn(move |cancel| read_native_overlay_file(path, &cancel))?,
                );
            }
            self.system_data.boot = Some(
                self.pool
                    .spawn(move |cancel| read(storage, &cancel, key, &config_svars))?,
            );
            self.system_data.config_boot =
                Some(self.pool.spawn(move |cancel| read_file(config, CONFIG, &cancel))?);
            self.system_data.shipped_config_boot = Some(
                self.pool
                    .spawn(move |cancel| read_shipped_config(shipped_config, &cancel))?,
            );
        }
        if let Some(task) = self.system_data.config_boot.as_mut() {
            if let Some(bytes) = task.try_take()? {
                self.system_data.config_boot = None;
                self.system_data.user_config_bytes = bytes;
            }
        }
        if let Some(task) = self.system_data.shipped_config_boot.as_mut() {
            if let Some(bytes) = task.try_take()? {
                self.system_data.shipped_config_boot = None;
                self.system_data.shipped_config_bytes = bytes;
            }
        }
        if let Some(task) = self.system_data.boot.as_mut() {
            if let Some(bytes) = task.try_take()? {
                self.system_data.boot = None;
                self.system_data.boot_bytes = bytes;
            }
        }
        if let Some(task) = self.system_data.overlay_boot.as_mut() {
            if let Some(res) = task.try_take()? {
                self.system_data.overlay_boot = None;
                self.system_data.overlay_bytes = res;
            }
        }
        if self.system_data.config_boot.is_some()
            || self.system_data.shipped_config_boot.is_some()
            || self.system_data.boot.is_some()
            || self.system_data.overlay_boot.is_some()
        {
            return Ok(false);
        }
        let user_config = if let Some(bytes) = self.system_data.user_config_bytes.take() {
            // TStrings.SaveToFile writes UTF-16LE with a byte-order mark.
            ensure!(bytes.len() % 2 == 0, "QLIE truncated user config");
            let units = bytes
                .strip_prefix(&[0xff, 0xfe])
                .context("QLIE user config encoding")?
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>();
            Some((String::from_utf16(&units)?, digest(&bytes)))
        } else {
            None
        };
        let shipped_config = shipped_text(
            self.system_data.shipped_config_bytes.take().as_deref(),
            user_config.is_some(),
        )?;
        match (user_config, shipped_config) {
            (Some((user_text, user_hash)), Some(shipped_text)) => {
                if is_unseeded_font0_stub(&user_text, &shipped_text) {
                    self.system_data.config =
                        Some(merge_shipped_into_unseeded_config(&user_text, &shipped_text));
                    self.system_data.config_written = None;
                } else {
                    self.system_data.config = Some(user_text);
                    self.system_data.config_written = Some(user_hash);
                }
            }
            (Some((user_text, user_hash)), None) => {
                self.system_data.config = Some(user_text);
                self.system_data.config_written = Some(user_hash);
            }
            (None, Some(shipped_text)) => {
                self.system_data.config = Some(shipped_text);
                self.system_data.config_written = None;
            }
            (None, None) => {}
        }
        self.system_data.loaded = true;
        if let Some(bytes) = self.system_data.boot_bytes.take() {
            self.apply_system_data(h, m, &bytes)?;
        }
        if let Some((source, native_bytes)) = self.system_data.overlay_bytes.take() {
            self.apply_native_system_data_overlay(h, m, &source, &native_bytes)?;
        }
        Ok(true)
    }
    /// Overlay native IMOSYSDATA12 state in memory from `pcsavedata/SystemData.dat`.
    /// Failure logs a warning and continues without aborting.
    pub(super) fn apply_native_system_data_overlay(
        &mut self,
        h: &mut dyn HostServices,
        m: &mut Machine,
        source: &str,
        bytes: &[u8],
    ) -> Result<bool> {
        let key = self.save_key();
        let mut native = match super::native_system_data::decode(bytes, key) {
            Ok(data) => data,
            Err(error) => {
                let message = format!(
                    "QLIE native SystemData overlay ignored ({source}): {error:#}"
                );
                h.append_log(self.client, &message)?;
                log::warn!("{message}");
                return Ok(false);
            }
        };
        let config_svars = collect_config_svar_names(&m.programs);
        let filtered_count = filter_native_settings(&mut native, &config_svars);
        let svar_count = native.values.len();
        let flog_count = native.flog.len();
        let llog_count = native.llog.len();
        m.overlay_shared_bank(
            native.values,
            native.arrays,
            native.array_types,
            native.array_shapes,
        )?;
        for (name, entries) in [("flog", native.flog), ("llog", native.llog)] {
            if entries.is_empty() {
                continue;
            }
            ensure!(entries.len() <= 1_000_000, "QLIE SystemData overlay log budget");
            if !self.objects.contains_key(name) {
                let layer = self.allocate_layer()?;
                self.objects.insert(
                    name.into(),
                    Object {
                        kind: name.into(),
                        layer,
                        gain: 1.,
                        ..Default::default()
                    },
                );
            }
            let o = self.objects.get_mut(name).unwrap();
            for (raw_key, val) in entries {
                let v = val.to_string();
                let lower = raw_key.to_ascii_lowercase();
                o.table.insert(lower.clone(), v.clone());
                if lower.contains('\\') {
                    o.table.insert(lower.replace('\\', "/"), v.clone());
                }
                if !lower.is_ascii() {
                    for alt in [
                        crate::program::gbk_filename(&lower),
                        crate::program::sjis_filename(&lower),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        if alt.contains('\\') {
                            o.table.insert(alt.replace('\\', "/"), v.clone());
                        }
                        o.table.insert(alt, v.clone());
                    }
                }
            }
        }
        self.system_data.overlay_active = true;
        let message = format!(
            "QLIE in-memory native SystemData overlay loaded from {source} (svar={svar_count}, filtered_settings={filtered_count}, flog={flog_count}, llog={llog_count}; saves untouched)"
        );
        h.append_log(self.client, &message)?;
        log::info!("{message}");
        Ok(true)
    }
    /// 6D5904 body: shared calculator bank, flog/llog and read lines.
    /// Unrecognized data is left untouched. Decode and validate before committing.
    pub(super) fn apply_system_data(
        &mut self,
        h: &mut dyn HostServices,
        m: &mut Machine,
        bytes: &[u8],
    ) -> Result<bool> {
        let native = super::native_system_data::is_native_system_data(bytes);
        let body: Body = if native {
            let config_svars = collect_config_svar_names(&m.programs);
            native_body(bytes, self.save_key(), &config_svars)?
        } else if let Some(json) = bytes.strip_prefix(TAG.as_slice()) {
            serde_json::from_slice(json).context("QLIE SystemData body")?
        } else {
            self.system_data.foreign = true;
            let message = "QLIE unrecognized SystemData format, file left unchanged";
            h.append_log(self.client, message)?;
            eprintln!("CrySirror: {message}");
            return Ok(false);
        };
        ensure!(body.version == VERSION, "unsupported QLIE SystemData version");
        ensure!(body.read_lines.len() <= 1_000_000, "QLIE SystemData read-line budget");
        let mut needed = 0;
        for (name, log) in [("flog", &body.flog), ("llog", &body.llog)] {
            if let Some(log) = log {
                ensure!(log.lines.len() <= 65536 && log.table.len() <= 1_000_000, "QLIE SystemData log budget");
                needed += u32::from(!self.objects.contains_key(name));
            }
        }
        self.next_layer.checked_add(needed).context("QLIE layer identity exhausted")?;
        m.restore_shared_bank(body.shared)?;
        self.system_data.foreign |= native;
        for (name, log) in [("flog", body.flog), ("llog", body.llog)] {
            let Some(log) = log else { continue };
            let o = self.objects.entry(name.into()).or_insert_with(|| {
                let layer = self.next_layer;
                self.next_layer += 1;
                Object { kind: name.into(), layer, gain: 1., ..Default::default() }
            });
            o.locked = log.locked;
            o.lines = log.lines;
            o.table = log.table;
        }
        self.read_lines = body.read_lines.into_iter().collect();
        self.system_data.written = Some(digest(bytes));
        Ok(true)
    }
    /// 50786C Name=Value text: the base file with the cfg-owned keys replaced.
    fn config_bytes(&self) -> Option<Vec<u8>> {
        let cfg = self.objects.get("cfg").filter(|o| o.properties.contains_key("native/config_loaded"))?;
        let mut values = BTreeMap::new();
        for (property, key) in CONFIG_KEYS {
            if let Some(v) = cfg.properties.get(*property).and_then(|v| v.first()) {
                values.insert(key.to_ascii_lowercase(), (key.to_string(), v.text()));
            }
        }
        for (property, key, _) in super::cfg_settings::INT_SETTINGS {
            if let Some(v) = cfg.properties.get(*property).and_then(|v| v.first()) {
                values.insert(key.to_ascii_lowercase(), (key.to_string(), v.text()));
            }
        }
        if let Some(v) = cfg.properties.get("bgi").and_then(|v| v.first()) {
            values.insert("bgimagefilename".into(), ("BGImageFilename".into(), v.text()));
        }
        // 50786C writes Font[i].IL and clears the legacy Font[i].ILRate.
        let mut dropped = Vec::new();
        for i in 0..16 {
            if let Some(v) = cfg.properties.get(&format!("fil/{i}")).and_then(|v| v.first()) {
                let key = format!("Font[{i}].IL");
                values.insert(key.to_ascii_lowercase(), (key, v.text()));
                dropped.push(format!("font[{i}].ilrate"));
            }
        }
        for i in 0..4 {
            let key = if i == 0 { "MessageAlpha".to_owned() } else { format!("MessageAlpha{i}") };
            if let Some(v) = cfg.properties.get(&format!("ma/{i}")).and_then(|v| v.first()) {
                values.insert(key.to_ascii_lowercase(), (key, v.text()));
            }
        }
        for i in 0..16 {
            for (suffix, property) in [("Style", "fst2"), ("StyleColor", "fsc2"), ("AA", "faa2"), ("Name", "fn2")] {
                let key = format!("Font[{i}].{suffix}");
                if let Some(v) = cfg.properties.get(&format!("{property}/{i}")).and_then(|v| v.first()) {
                    values.insert(key.to_ascii_lowercase(), (key, v.text()));
                }
            }
        }
        let mut lines = Vec::new();
        for line in self.system_data.config.as_deref().unwrap_or("").lines() {
            if let Some((key, _)) = line.split_once('=') {
                if dropped.contains(&key.trim().to_ascii_lowercase()) {
                    continue;
                }
                if let Some((name, value)) = values.remove(&key.trim().to_ascii_lowercase()) {
                    lines.push(format!("{name}={value}"));
                    continue;
                }
            }
            lines.push(line.to_owned());
        }
        lines.extend(values.into_values().map(|(name, value)| format!("{name}={value}")));
        let mut out = vec![0xff, 0xfe];
        for unit in lines.join("\r\n").encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        Some(out)
    }
    pub(super) fn system_data_bytes(&self, m: &Machine) -> Result<Vec<u8>> {
        let log = |name: &str| {
            self.objects.get(name).map(|o| Log {
                locked: o.locked,
                lines: o.lines.clone(),
                table: o.table.clone(),
            })
        };
        let body = Body {
            version: VERSION,
            shared: m.shared_bank_state()?,
            flog: log("flog"),
            llog: log("llog"),
            read_lines: self.read_lines.iter().cloned().collect(),
        };
        let mut out = TAG.to_vec();
        out.extend_from_slice(&serde_json::to_vec(&body)?);
        ensure!(out.len() as u64 <= LIMIT, "QLIE SystemData byte budget");
        Ok(out)
    }
    /// Native save/load points (6D5ABC) force a write; otherwise a changed
    /// state is written periodically. Writes are ordered on one worker slot.
    pub(super) fn persist_system_data(
        &mut self,
        h: &mut dyn HostServices,
        m: &Machine,
        force: bool,
    ) -> Result<()> {
        if !self.system_data.loaded {
            return Ok(());
        }
        let skip_system_data = self.system_data.foreign || self.system_data.overlay_active;
        if !skip_system_data {
            if let Some(task) = self.system_data.write.as_mut() {
                if task.try_take()?.is_none() {
                    return Ok(());
                }
                self.system_data.write = None;
            }
        }
        let now = h.now_ms();
        if !force
            && self
                .system_data
                .checked_at
                .is_some_and(|t| now.saturating_sub(t) < PERIOD_MS)
        {
            return Ok(());
        }
        self.system_data.checked_at = Some(now);
        if let Some(config) = self.config_bytes() {
            let hash = digest(&config);
            if self.system_data.config_written != Some(hash) {
                self.system_data.config_written = Some(hash);
                let storage = h.storage(self.client)?;
                // A newer write supersedes (and cancels) an unfinished older one.
                self.system_data.config_write = Some(self.pool.spawn(move |cancel| {
                    cancel.check()?;
                    storage.write_atomic(&VfsPath::new(Mount::Save, CONFIG)?, &config)?;
                    Ok(())
                })?);
            }
        }
        if skip_system_data {
            return Ok(());
        }
        let started = std::time::Instant::now();
        let bytes = self.system_data_bytes(m)?;
        let hash = digest(&bytes);
        if self.system_data.written == Some(hash) {
            return Ok(());
        }
        self.system_data.written = Some(hash);
        // The periodic encode runs whether or not the bank changed; its pacing
        // line is evidence of what that encode costs, so it is only worth
        // recording when the body actually differs from the written file (an
        // unchanged beat would log forever).
        super::save_state::log_pacing_frame("system_data", started);
        let storage = h.storage(self.client)?;
        self.system_data.write = Some(self.pool.spawn(move |cancel| {
            cancel.check()?;
            let path = VfsPath::new(Mount::Save, FILE)?;
            check_destination(storage.as_ref(), &path)?;
            storage.write_atomic(&path, &bytes)?;
            Ok(())
        })?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::{Result as CoreResult, service::{AssetReader, MemoryAssetReader, StorageMetadata}};
    struct Profile {
        local: Option<Vec<u8>>,
        pc: Vec<u8>,
    }
    impl ClientStorage for Profile {
        fn read(&self, p: &VfsPath) -> CoreResult<Vec<u8>> {
            match (p.mount(),p.relative()) {
                (Mount::Asset,"pcsavedata/SystemData.dat") => Ok(self.pc.clone()),
                (Mount::Save,FILE) => self.local.clone().ok_or(Error::NotFound),
                _ => Err(Error::NotFound),
            }
        }
        fn open_read(&self,p:&VfsPath) -> CoreResult<Arc<dyn AssetReader>> {
            Ok(Arc::new(MemoryAssetReader(self.read(p)?.into())))
        }
        fn metadata(&self,mount:Mount,path:&str)->CoreResult<Option<StorageMetadata>> {
            Ok(self.read(&VfsPath::new(mount,path)?).ok().map(|v|StorageMetadata{
                is_directory:false,size:Some(v.len() as u64),created_ms:None,modified_ms:None,accessed_ms:None,
            }))
        }
        fn write_atomic(&self,_:&VfsPath,_:&[u8])->CoreResult<()>{panic!("import wrote to disk")}
        fn remove(&self,_:&VfsPath)->CoreResult<()>{panic!("import removed a file")}
        fn list(&self,_:Mount,_:&str)->CoreResult<Vec<String>>{Ok(vec![])}
    }

    #[test]
    fn original_data_only_seeds_empty_profile_and_is_never_a_write_target() {
        let pc = super::super::native_system_data::build_test_unicode_envelope(
            &[], &[("Map\\Secret", 9)], &[], 42,
        );
        let cancel = crysirror_tasks::Cancellation::default();
        let source = Arc::new(Profile {local:None,pc:pc.clone()});
        assert!(exists(source.as_ref()).unwrap());
        let seed = read(source, &cancel, 42, &BTreeSet::new()).unwrap().unwrap();
        let data: Body = serde_json::from_slice(seed.strip_prefix(TAG.as_slice()).unwrap()).unwrap();
        assert_eq!(data.flog.unwrap().table["map/secret"], "9");
        let path = VfsPath::new(Mount::Save,FILE).unwrap();
        let existing = Arc::new(Profile {local:Some(seed.clone()),pc:vec![1,2,3]});
        assert_eq!(read(existing.clone(), &cancel, 42, &BTreeSet::new()).unwrap().unwrap(), seed);
        check_destination(existing.as_ref(),&path).unwrap();
        let protected = Profile { local:Some(pc),pc:vec![] };
        assert!(check_destination(&protected,&path).is_err());
    }

    struct ConfigStorage {
        shipped_path: String,
        shipped_bytes: Vec<u8>,
        dirs: BTreeMap<String, Vec<String>>,
    }
    impl ClientStorage for ConfigStorage {
        fn read(&self, p: &VfsPath) -> CoreResult<Vec<u8>> {
            if p.mount() == Mount::Asset && p.relative() == self.shipped_path {
                Ok(self.shipped_bytes.clone())
            } else {
                Err(Error::NotFound)
            }
        }
        fn open_read(&self, p: &VfsPath) -> CoreResult<Arc<dyn AssetReader>> {
            Ok(Arc::new(MemoryAssetReader(self.read(p)?.into())))
        }
        fn metadata(&self, mount: Mount, path: &str) -> CoreResult<Option<StorageMetadata>> {
            Ok(self.read(&VfsPath::new(mount, path)?).ok().map(|v| StorageMetadata {
                is_directory: false,
                size: Some(v.len() as u64),
                created_ms: None,
                modified_ms: None,
                accessed_ms: None,
            }))
        }
        fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> CoreResult<()> {
            panic!("shipped config read must not write")
        }
        fn remove(&self, _: &VfsPath) -> CoreResult<()> {
            panic!("shipped config read must not remove")
        }
        fn list(&self, mount: Mount, dir: &str) -> CoreResult<Vec<String>> {
            if mount != Mount::Asset {
                return Ok(vec![]);
            }
            Ok(self.dirs.get(dir).cloned().unwrap_or_default())
        }
    }

    fn utf16le_bom(text: &str) -> Vec<u8> {
        let mut out = vec![0xff, 0xfe];
        for unit in text.encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out
    }

    #[test]
    fn shipped_config_reads_standard_and_mixed_case_asset_paths() {
        let cancel = crysirror_tasks::Cancellation::default();
        let body = utf16le_bom("Font[0].Name=Sans\r\nFont[0].Style=13\r\nFont[0].StyleColor=$204060\r\nFont[0].AA=3\r\n");

        let direct = Arc::new(ConfigStorage {
            shipped_path: "GameData/System/config.txt".into(),
            shipped_bytes: body.clone(),
            dirs: BTreeMap::new(),
        });
        assert_eq!(read_shipped_config(direct, &cancel).unwrap().as_deref(), Some(body.as_slice()));

        let mixed = Arc::new(ConfigStorage {
            shipped_path: "GAMEDATA/system/CONFIG.TXT".into(),
            shipped_bytes: body.clone(),
            dirs: BTreeMap::from([
                ("".into(), vec!["GAMEDATA".into()]),
                ("GAMEDATA".into(), vec!["system".into()]),
                ("GAMEDATA/system".into(), vec!["CONFIG.TXT".into()]),
            ]),
        });
        assert_eq!(read_shipped_config(mixed, &cancel).unwrap().as_deref(), Some(body.as_slice()));
    }

    #[test]
    fn malformed_shipped_config_cannot_block_an_existing_profile() {
        let invalid = [0xff, 0xfe, 0x41];
        assert!(shipped_text(Some(&invalid), true).unwrap().is_none());
        assert!(shipped_text(Some(&invalid), false).is_err());
    }

    #[test]
    fn backfill_preserves_custom_font_il() {
        let user = "Font[0].AA=1\r\nFont[0].Style=0\r\nFont[0].StyleColor=0\r\nFont[0].IL=42\r\n";
        let shipped = "Font[0].Name=Sans\r\nFont[0].IL=75\r\n";
        let result = if is_unseeded_font0_stub(user, shipped) {
            merge_shipped_into_unseeded_config(user, shipped)
        } else { user.to_owned() };
        assert_eq!(parse_config_kv(&result)["font[0].il"], "42");
    }

    #[test]
    fn unseeded_user_config_backfills_shipped_font0_while_preserving_user_settings() {
        let shipped = "MessageSpeed=10\r\nFont[0].Name=Sans\r\nFont[0].Style=13\r\nFont[0].StyleColor=$204060\r\nFont[0].AA=3\r\nFont[0].IL=75\r\n";
        let unseeded_user = "MessageSpeed=5\r\nFont[0].AA=1\r\nFont[0].IL=0\r\nFont[0].Style=0\r\nFont[0].StyleColor=0\r\n";

        assert!(is_unseeded_font0_stub(unseeded_user, shipped));
        let merged = merge_shipped_into_unseeded_config(unseeded_user, shipped);
        let kv = parse_config_kv(&merged);
        assert_eq!(kv.get("messagespeed").map(String::as_str), Some("5"));
        assert_eq!(kv.get("font[0].name").map(String::as_str), Some("Sans"));
        assert_eq!(kv.get("font[0].style").map(String::as_str), Some("13"));
        assert_eq!(kv.get("font[0].stylecolor").map(String::as_str), Some("$204060"));
        assert_eq!(kv.get("font[0].aa").map(String::as_str), Some("3"));
        assert_eq!(kv.get("font[0].il").map(String::as_str), Some("75"));

        // Once Font[0].Name is recorded, even an explicit Style=0 is respected.
        let customized_user = "MessageSpeed=5\r\nFont[0].Name=Sans\r\nFont[0].Style=0\r\nFont[0].StyleColor=0\r\nFont[0].AA=1\r\n";
        assert!(!is_unseeded_font0_stub(customized_user, shipped));
    }

    #[test]
    fn collect_config_svars_finds_config_paths_and_inlined_init_blocks() {
        let mut programs = BTreeMap::new();
        programs.insert(
            "script/config/value.s".into(),
            Arc::new(
                crate::program::Program::parse_text(
                    "script/config/value.s",
                    "@@!ConfigValueInit\n\t\\svar,int,#CustomSlider,#CustomArray[4]\n",
                )
                .unwrap(),
            ),
        );
        programs.insert(
            "startup.s".into(),
            Arc::new(
                crate::program::Program::parse_text(
                    "startup.s",
                    "@@Top\n\t\\svar,int,#RunCount\n@@!ConfigValueInit\n\t\\svar,int,#InlinedOpt\n@@Other\n\t\\svar,int,#StoryProgress\n",
                )
                .unwrap(),
            ),
        );
        programs.insert(
            "scenario/value.s".into(),
            Arc::new(
                crate::program::Program::parse_text(
                    "scenario/value.s",
                    "@@Init\n\t\\svar,int,#ClearFlag_A,#RouteFlag\n",
                )
                .unwrap(),
            ),
        );

        let svars = collect_config_svar_names(&programs);
        assert!(svars.contains("#customslider"));
        assert!(svars.contains("#customarray"));
        assert!(svars.contains("#inlinedopt"));
        assert!(!svars.contains("#runcount"));
        assert!(!svars.contains("#storyprogress"));
        assert!(!svars.contains("#clearflag_a"));
        assert!(!svars.contains("#routeflag"));
    }

    #[test]
    fn pc_import_filters_settings_while_preserving_progress_and_unlocks() {
        let config_svars = BTreeSet::from([
            "#customslider".to_owned(),
            "#customarray".to_owned(),
            "#clearflag_in_cfg".to_owned(),
        ]);
        let mut native = super::super::native_system_data::NativeSystemData {
            values: BTreeMap::from([
                ("#customslider".into(), Value::Int(80)),
                ("#customarray[0]".into(), Value::Int(1)),
                ("#customarray[1]".into(), Value::Int(2)),
                ("#mastervolume".into(), Value::Int(100)),
                ("#skipmode".into(), Value::Int(1)),
                ("#autoplayvoicewait".into(), Value::Int(1)),
                ("#clearflag_in_cfg".into(), Value::Int(1)),
                ("#spopenflag".into(), Value::Int(1)),
                ("#systemvoiceenable_hero".into(), Value::Int(1)),
                ("#runcount".into(), Value::Int(12)),
                ("#customroute".into(), Value::Int(3)),
            ]),
            arrays: BTreeMap::from([("#customarray".into(), 2)]),
            array_types: BTreeMap::from([
                ("#customslider".into(), "int".into()),
                ("#customarray".into(), "int".into()),
                ("#customroute".into(), "int".into()),
            ]),
            array_shapes: BTreeMap::from([("#customarray".into(), vec![2])]),
            flog: Vec::new(),
            llog: Vec::new(),
        };

        let removed = filter_native_settings(&mut native, &config_svars);
        assert_eq!(removed, 6);
        assert!(!native.values.contains_key("#customslider"));
        assert!(!native.values.contains_key("#customarray[0]"));
        assert!(!native.values.contains_key("#customarray[1]"));
        assert!(!native.arrays.contains_key("#customarray"));
        assert!(!native.array_types.contains_key("#customarray"));
        assert!(!native.array_shapes.contains_key("#customarray"));
        assert!(!native.values.contains_key("#mastervolume"));
        assert!(!native.values.contains_key("#skipmode"));
        assert!(!native.values.contains_key("#autoplayvoicewait"));

        assert_eq!(native.values["#clearflag_in_cfg"].integer().unwrap(), 1);
        assert_eq!(native.values["#spopenflag"].integer().unwrap(), 1);
        assert_eq!(native.values["#systemvoiceenable_hero"].integer().unwrap(), 1);
        assert_eq!(native.values["#runcount"].integer().unwrap(), 12);
        assert_eq!(native.values["#customroute"].integer().unwrap(), 3);
    }

    #[test]
    fn explicit_pc_system_data_path_reads_staged_native_file() {
        let cancel = crysirror_tasks::Cancellation::default();
        let pc = super::super::native_system_data::build_test_unicode_envelope(
            &[],
            &[("Map\\Gallery", 1)],
            &[],
            77,
        );
        let dir = std::env::temp_dir().join(format!(
            "crysirror-qlie-pc-sysdata-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("SystemData.dat");
        std::fs::write(&file, &pc).unwrap();
        let (source, bytes) = read_native_overlay_file(file.clone(), &cancel)
            .unwrap()
            .expect("staged file loaded");
        assert!(source.contains("SystemData.dat"));
        assert_eq!(bytes, pc);
        let missing = read_native_overlay_file(dir.join("missing.dat"), &cancel).unwrap();
        assert!(missing.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
