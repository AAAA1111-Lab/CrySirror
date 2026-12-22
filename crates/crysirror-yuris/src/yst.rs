// SPDX-License-Identifier: MPL-2.0
//! Native standalone loose YST subset. ERIS is a separate profile.
use super::{
    source,
    yst_input::Controls,
    yst_pointer::{Coverage, HitValue, Pointer},
    yst_raster::BitmapEdit,
    yst_syntax as syn,
    yst_ui::{Dialog, MenuDecl, Menus},
};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    Error,
    image_processing::{ImageJob, ImageProcessState},
    path::{Mount, VfsPath},
    service::{
        CivilTime, CivilTimeQuery, CivilTimeState, ClientStorage, HostServices, InputFrame,
        SessionSeedQuery, SessionSeedSource, SessionSeedState, StorageWrite, StorageWriteState,
        buttons,
    },
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_runtime::{model::ClientSpec, runtime::VmFactory};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::mpsc,
};

pub const YST_ENGINE_ID: &str = "yuris-yst";
pub const YST_PROJECT_CONFIG: &str = "config/projectconfig.txt";
pub const YST_SYSTEM_SOURCE: &str = "script/system.yst";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct YstConfig {
    pub scripts: Vec<String>,
    pub canvas: [u32; 2],
    pub sound: bool,
    /// Asset directory of a compiled `ysbin` project, instead of sources.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compiled: Option<String>,
}

impl YstConfig {
    pub fn validate(&self) -> Result<()> {
        if let Some(dir) = &self.compiled {
            source::relative(dir)?;
            ensure!(self.scripts.is_empty(), "compiled YU-RIS project lists sources");
            ensure!(
                self.canvas.iter().all(|v| (1..=8192).contains(v)),
                "YU-RIS canvas bounds"
            );
            return Ok(());
        }
        ensure!((1..=128).contains(&self.scripts.len()), "YST script count");
        ensure!(
            self.canvas == [0, 0] || self.canvas.iter().all(|v| (1..=8192).contains(v)),
            "YST canvas bounds"
        );
        let mut seen = BTreeSet::new();
        for path in &self.scripts {
            source::relative(path)?;
            ensure!(
                path.starts_with("script/")
                    && path.to_ascii_lowercase().ends_with(".yst")
                    && path.split('/').count() <= 8
                    && seen.insert(path.to_ascii_lowercase()),
                "duplicate or unsupported YST script path"
            );
        }
        ensure!(
            seen.contains(YST_SYSTEM_SOURCE),
            "missing YST system source"
        );
        Ok(())
    }
}

pub fn yst_project_settings(config: &[u8], system: &[u8]) -> Result<Option<([u32; 2], bool)>> {
    let code = source::decode(system)?;
    if !code
        .lines()
        .map(source::line_code)
        .map(str::trim)
        .any(|s| s.eq_ignore_ascii_case("#SYSTEM_START"))
    {
        return Ok(None);
    }
    let mut canvas = None;
    let mut sound = None;
    for line in source::decode(config)?
        .lines()
        .map(source::line_code)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (name, args, rest) = syn::command(line)?.context("YST SYSTEMMODE declaration")?;
        ensure!(
            name.eq_ignore_ascii_case("SYSTEMMODE") && rest.is_empty(),
            "expected YST SYSTEMMODE declaration"
        );
        let args = syn::args(args)?;
        for (k, v) in &args {
            match k.as_str() {
                "RX" => {
                    let w = v.parse::<u32>()?;
                    let h = args
                        .get("RY")
                        .context("YST canvas height")?
                        .parse::<u32>()?;
                    ensure!(
                        (w == 0 && h == 0) || ((1..=8192).contains(&w) && (1..=8192).contains(&h)),
                        "unsupported YST canvas ({w}, {h})"
                    );
                    ensure!(canvas.replace([w, h]).is_none(), "duplicate YST canvas");
                }
                "RY" => ensure!(args.contains_key("RX"), "YST canvas width"),
                "SOUND" => {
                    ensure!(
                        matches!(v.as_str(), "0" | "1"),
                        "unsupported YST audio option"
                    );
                    ensure!(
                        sound.replace(v == "1").is_none(),
                        "duplicate YST audio option"
                    );
                }
                // Authoring/thread configuration or native window title. The
                // CrySirror launcher still owns threading and window admission.
                "DEBUGMODE" | "TITLEBAR" | "THREAD" => {}
                _ => bail!("unsupported YST project option {k}"),
            }
        }
    }
    Ok(canvas.map(|size| (size, sound.unwrap_or(true))))
}

pub(super) struct Factory;
impl VmFactory for Factory {
    fn create(&self, client: ClientId, spec: &ClientSpec) -> Result<Box<dyn VmAdapter>> {
        ensure!(
            spec.program.is_empty(),
            "YST opens only original loose source"
        );
        let config: YstConfig = serde_json::from_value(spec.config.clone())?;
        config.validate()?;
        Ok(Box::new(Runtime::new(client, config)))
    }
}

#[derive(Clone)]
struct Line {
    path: String,
    number: usize,
    op: Op,
}

#[derive(Clone)]
enum Op {
    Label,
    Native(String, String),
    Assign(String),
    Text(String),
    SourceEnd,
    ErisReturn(String),
}

#[derive(Default)]
struct Program {
    code: Vec<Line>,
    labels: BTreeMap<String, usize>,
    pairs: BTreeMap<usize, usize>,
    branch_next: BTreeMap<usize, usize>,
    if_continue: BTreeMap<usize, usize>,
    inline_click: bool,
    macros: syn::Macros,
    loop_end: BTreeMap<usize, usize>,
    globals: Vec<Line>,
    compiled: bool,
    entry: usize,
    /// IFBREAK pc to its enclosing IFEND pcs, innermost first.
    if_break: BTreeMap<usize, Vec<usize>>,
}

impl Program {
    fn load_compiled(storage: &dyn ClientStorage, dir: &str) -> Result<Self> {
        let mut bytes_left: usize = 256 * 1024 * 1024;
        let mut read = |name: &str| -> Result<Option<Vec<u8>>> {
            let path = VfsPath::new(Mount::Asset, &format!("{dir}/{name}"))?;
            if !storage.exists(&path) {
                return Ok(None);
            }
            let reader = storage.open_asset(&path)?;
            let n = usize::try_from(reader.len()?)?;
            ensure!(n <= bytes_left.min(64 * 1024 * 1024), "YBN size budget");
            bytes_left -= n;
            let mut bytes = vec![0; n];
            let mut at = 0;
            while at < n {
                let got = reader.read_at(at as u64, &mut bytes[at..])?;
                ensure!(got > 0 && got <= n - at, "incomplete YBN read");
                at += got;
            }
            Ok(Some(bytes))
        };
        let project = super::ybn::project(&mut read)?;
        let mut p = Self { compiled: true, ..Self::default() };
        for line in &project.globals {
            p.statements("ysbin/ysv.ybn", 0, line, true)?;
        }
        for (path, lines) in project.scripts {
            for (number, stmt) in lines {
                match stmt {
                    super::ybn::Stmt::Code(code) => p
                        .statements(&path, number, &code, false)
                        .with_context(|| {
                            let shown: String = code.chars().take(160).collect();
                            format!("lowered {path}:{number}: {shown}")
                        })?,
                    super::ybn::Stmt::Text(text) => {
                        p.push(Line { path: path.clone(), number, op: Op::Text(text) }, false)?
                    }
                }
            }
        }
        // Like loose sources, compiled projects enter at SYSTEM_START; a
        // project without it starts at compiled script 0.
        let entry = p.labels.get("SYSTEM_START").copied().unwrap_or(0);
        p.link_from(entry)?;
        Ok(p)
    }
    fn load(storage: &dyn ClientStorage, config: &YstConfig) -> Result<Self> {
        if let Some(dir) = &config.compiled {
            return Self::load_compiled(storage, dir);
        }
        let mut p = Self::default();
        let mut bytes_left = 2 * 1024 * 1024;
        let mut sources = Vec::new();
        for path in &config.scripts {
            let reader = storage.open_asset(&VfsPath::new(Mount::Asset, path)?)?;
            let n = usize::try_from(reader.len()?)?;
            ensure!(n <= bytes_left.min(256 * 1024), "YST source size budget");
            bytes_left -= n;
            let mut bytes = vec![0; n];
            let mut read = 0;
            while read < n {
                let got = reader.read_at(read as u64, &mut bytes[read..])?;
                ensure!(got > 0 && got <= n - read, "incomplete YST source read");
                read += got;
            }
            let text = source::decode(&bytes).with_context(|| format!("YST source {path}"))?;
            if path
                .rsplit('/')
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("macro.yst"))
            {
                p.add(path, &text)?;
            } else {
                sources.push((path, text));
            }
        }
        for (path, text) in sources {
            p.add(path, &text)?;
            if config.canvas == [0, 0] && !path.eq_ignore_ascii_case("script/global.yst") {
                p.code.push(Line {
                    path: path.to_owned(),
                    number: text.lines().count(),
                    op: Op::SourceEnd,
                });
            }
        }
        p.link("SYSTEM_START")?;
        Ok(p)
    }
    fn add(&mut self, path: &str, text: &str) -> Result<()> {
        if path
            .rsplit('/')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("macro.yst"))
        {
            self.macros.read(text)?;
            self.inline_click = self.macros.is_click();
            return Ok(());
        }
        let global = path.eq_ignore_ascii_case("script/global.yst");
        for (idx, source) in text.lines().enumerate() {
            let original = super::source::line_code(source).trim();
            // Standalone source-level braces delimit structured authoring
            // blocks; the YST IF/LOOP opcodes still determine execution.
            if matches!(original, "{" | "}") {
                continue;
            }
            let expanded = self
                .macros
                .expand(original)
                .with_context(|| format!("YST macro {path}:{}", idx + 1))?;
            let source = expanded.as_deref().unwrap_or(original);
            self.statements(path, idx + 1, source, global)?;
        }
        Ok(())
    }
    fn statements(&mut self, path: &str, number: usize, mut source: &str, global: bool) -> Result<()> {
        {
            while !source.is_empty() {
                let op;
                if let Some(label) = source.strip_prefix('#') {
                    let label = label.trim_start_matches('=').trim();
                    ensure!(
                        !label.is_empty() && label.chars().count() <= 128 && !global,
                        "invalid YST label"
                    );
                    let label = self.label_key(syn::value(label));
                    ensure!(
                        self.labels.insert(label.clone(), self.code.len()).is_none(),
                        "duplicate YST label {label}"
                    );
                    op = Op::Label;
                    source = "";
                } else if let Some(label) = source
                    .strip_prefix(r"\ERIS.ON(")
                    .and_then(|v| v.strip_suffix(')'))
                {
                    op = Op::ErisReturn(crate::source::string(label.trim()).to_owned());
                    source = "";
                } else if let Some((name, args, tail)) = syn::command(source)? {
                    op = Op::Native(name.to_ascii_uppercase(), args.into());
                    source = tail.strip_prefix(';').map(str::trim_start).unwrap_or(tail);
                } else if source.starts_with(['@', '$']) {
                    let (assignment, tail) = syn::assignment(source)?;
                    op = Op::Assign(assignment.into());
                    source = tail;
                } else {
                    op = Op::Text(source.into());
                    source = "";
                }
                self.push(Line { path: path.into(), number, op }, global)?;
            }
        }
        Ok(())
    }
    /// Loose sources match labels case-insensitively. The original engine
    /// compares compiled label names exactly.
    fn label_key(&self, name: &str) -> String {
        if self.compiled {
            name.to_owned()
        } else {
            name.to_ascii_uppercase()
        }
    }
    fn push(&mut self, line: Line, global: bool) -> Result<()> {
        // Loose authoring sources and compiled ysbin projects differ in size.
        let budget = if self.compiled { 1 << 21 } else { 32768 };
        ensure!(
            self.code.len() + self.globals.len() <= budget,
            "YST line budget"
        );
        if global {
            self.globals.push(line);
        } else {
            self.code.push(line);
        }
        Ok(())
    }
    fn link(&mut self, entry: &str) -> Result<()> {
        let pc = *self
            .labels
            .get(entry)
            .with_context(|| format!("missing YST entry label {entry}"))?;
        self.link_from(pc)
    }
    fn link_from(&mut self, entry: usize) -> Result<()> {
        ensure!(entry < self.code.len().max(1), "YST entry outside program");
        self.entry = entry;
        let mut open_if = Vec::new();
        let mut loops = Vec::new();
        let mut breaks: Vec<Vec<usize>> = Vec::new();
        for (pc, line) in self.code.iter().enumerate() {
            // SOMETIMES subsection labels are placed in loops, so only the
            // original block boundaries, not labels, terminate scoping here.
            let Op::Native(name, _) = &line.op else {
                continue;
            };
            match name.as_str() {
                "IF" => {
                    open_if.push(vec![pc]);
                    breaks.push(Vec::new());
                }
                "IFBREAK" => {
                    ensure!(!breaks.is_empty(), "YST IFBREAK outside IF");
                    for level in &mut breaks {
                        level.push(pc);
                    }
                }
                "ELSE" => {
                    let chain = open_if.last_mut().context("YST ELSE outside IF")?;
                    let previous = *chain.last().unwrap();
                    ensure!(
                        chain.len() == 1
                            || matches!(&self.code[previous].op, Op::Native(_, cond) if !cond.is_empty()),
                        "YST ELSE after unconditional alternative"
                    );
                    chain.push(pc);
                }
                "IFEND" => {
                    let chain = open_if.pop().context("YST IFEND outside IF")?;
                    for b in breaks.pop().unwrap_or_default() {
                        self.if_break.entry(b).or_default().push(pc);
                    }
                    for (i, marker) in chain.iter().copied().enumerate() {
                        self.branch_next
                            .insert(marker, chain.get(i + 1).copied().unwrap_or(pc));
                        if i != 0 {
                            self.pairs.insert(marker, pc + 1);
                        }
                    }
                }
                "IFCONTINUE" => {
                    let chain = open_if.last().context("YST IFCONTINUE outside IF")?;
                    self.if_continue.insert(pc, chain[0]);
                }
                "LOOP" => loops.push(pc),
                "LOOPEND" => {
                    let start = loops.pop().context("YST LOOPEND outside LOOP")?;
                    self.pairs.insert(pc, start);
                    self.loop_end.insert(start, pc);
                }
                _ => {}
            }
        }
        ensure!(open_if.is_empty() && loops.is_empty(), "unclosed YST block");
        Ok(())
    }
}

#[derive(Clone)]
struct Layer {
    asset: Option<String>,
    solid: Option<[u8; 4]>,
    rect: [i32; 4],
    order: i32,
    explicit_order: bool,
    opacity: u16,
    transition: LayerTransition,
    blend: &'static str,
    shown: bool,
    rotate_deg: f64,
    clip_rotation: bool,
    text: Option<(String, String, i32)>,
}
impl Layer {
    fn new(order: i32) -> Self {
        Self {
            asset: None,
            solid: None,
            rect: [0, 0, 1, 1],
            order,
            explicit_order: false,
            opacity: 256,
            transition: LayerTransition::default(),
            blend: "normal",
            shown: true,
            rotate_deg: 0.,
            clip_rotation: false,
            text: None,
        }
    }
}

#[derive(Clone, Copy)]
struct LayerTransition {
    phase: u16,
    precision: u16,
    rule: Option<u32>,
}
impl Default for LayerTransition {
    fn default() -> Self {
        Self {
            phase: 256,
            precision: 0,
            rule: None,
        }
    }
}
impl LayerTransition {
    fn render_opacity(self, layer_opacity: u16) -> u32 {
        let phase = if self.rule.is_some() && self.precision > 0 {
            256
        } else {
            self.phase
        };
        u32::from(layer_opacity) * u32::from(phase) * 255 / 65_536
    }
}

#[derive(Clone, Copy)]
struct Repeat {
    start: usize,
    end: usize,
    call_depth: usize,
    counter: u32,
    count: Option<u32>,
}

#[derive(Clone)]
struct TextSpan {
    font: String,
    size: i32,
    color: [u8; 4],
    content: String,
}

#[derive(Clone, Copy)]
struct TextReveal {
    started: u64,
    delay_ms: u64,
    before: usize,
    count: usize,
    visible: usize,
    inline_click: bool,
}
impl TextReveal {
    fn at(self, now: u64, skip: bool) -> usize {
        if skip {
            self.count
        } else {
            self.count
                .min((now.saturating_sub(self.started) / self.delay_ms) as usize + 1)
        }
    }
}

struct Text {
    layer: u32,
    size: i32,
    font: String,
    color: [u8; 4],
    spans: Vec<TextSpan>,
    published_spans: usize,
    glyph_wait_ms: u64,
    reveal: Option<TextReveal>,
    auto_click: bool,
    auto_page: bool,
    auto_return: bool,
    clear_next: bool,
    content: String,
    source_text: String,
}
impl Default for Text {
    fn default() -> Self {
        Self {
            layer: 0,
            size: 24,
            font: "default".into(),
            color: [255; 4],
            spans: Vec::new(),
            published_spans: 0,
            glyph_wait_ms: 0,
            reveal: None,
            auto_click: false,
            auto_page: false,
            auto_return: false,
            clear_next: false,
            content: String::new(),
            source_text: String::new(),
        }
    }
}

fn rendered_glyphs(text: &str) -> usize {
    text.chars().filter(|c| !c.is_control()).count()
}

fn glyph_prefix(text: &str, left: &mut usize) -> usize {
    for (i, c) in text.char_indices() {
        if !c.is_control() {
            if *left == 0 {
                return i;
            }
            *left -= 1;
        }
    }
    text.len()
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum TaskId {
    Number(i32),
    Name(String),
}

/// Native position data is intentionally opaque to script text operations.
#[derive(Clone)]
struct ScriptPosition {
    pc: usize,
    repeats: Vec<Repeat>,
    calls: Vec<CallFrame>,
}
enum ScriptString {
    Text(String),
    Array(Vec<String>, Vec<usize>),
    Position(ScriptPosition),
}

#[derive(Clone, Default)]
struct CallFrame {
    return_pc: usize,
    ints: [f64; 8],
    strings: [String; 8],
}

struct NumericArray {
    values: Vec<syn::Value>,
    float: bool,
    /// Declared extents; element selectors are flattened row-major.
    dims: Vec<usize>,
}

/// Elements across all declared numeric or string arrays of one scope.
const ARRAY_ELEMENTS: usize = 1 << 20;

fn flat_index(dims: &[usize], selector: &[usize]) -> Option<usize> {
    if selector.len() != dims.len() {
        return None;
    }
    selector
        .iter()
        .zip(dims)
        .try_fold(0usize, |at, (&i, &n)| (i < n).then(|| at * n + i))
}

#[derive(Default)]
struct Fiber {
    pc: usize,
    nums: BTreeMap<String, syn::Value>,
    arrays: BTreeMap<String, NumericArray>,
    strings: BTreeMap<String, ScriptString>,
    returns: [Option<String>; 8],
    return_ints: [Option<i32>; 8],
    repeats: Vec<Repeat>,
    calls: Vec<CallFrame>,
    last: String,
    text_tail: Option<String>,
    line: usize,
    wait_us: Option<u64>,
    wait_cursor_us: Option<u64>,
    click: bool,
    done: bool,
    priority: i32,
}

pub(crate) struct Runtime {
    embedded: Option<Embedded>,
    id: ClientId,
    config: YstConfig,
    boot: Option<mpsc::Receiver<Result<Program>>>,
    program: Option<Program>,
    init: usize,
    globals: BTreeMap<String, syn::Value>,
    global_arrays: BTreeMap<String, NumericArray>,
    shared_strings: BTreeMap<String, ScriptString>,
    current: Fiber,
    current_id: Option<TaskId>,
    suspended_system: Option<Fiber>,
    tasks: BTreeMap<TaskId, Fiber>,
    menus: Menus,
    menu_code: i32,
    dialog: Option<Dialog>,
    ids: BTreeMap<String, u32>,
    layers: BTreeMap<u32, Layer>,
    published: BTreeSet<u32>,
    dirty: BTreeSet<u32>,
    text: Text,
    fps: u32,
    input: u64,
    mouse_enabled: bool,
    keyboard_enabled: bool,
    controller_enabled: bool,
    controls: Controls,
    controls_next: bool,
    seed: Option<Box<dyn SessionSeedQuery>>,
    random: Option<u64>,
    civil_request: Option<Box<dyn CivilTimeQuery>>,
    civil_sample: Option<CivilTime>,
    pointer: Pointer,
    coverage: Coverage,
    bitmap: Option<(u32, Layer, ImageJob)>,
    owned_bitmaps: BTreeSet<String>,
    save_write: Option<Box<dyn StorageWrite>>,
    #[cfg(not(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32")))]
    flash: Option<FlashMovie>,
    host_os: Option<String>,
    monitor_window: bool,
    monitor_immediate_close: bool,
    halt: bool,
    start_ms: Option<u64>,
    now: u64,
}

#[cfg(not(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32")))]
const FLASH_LAYER: u32 = 0xf1a5_0000;

#[cfg(not(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32")))]
struct FlashMovie {
    player: crysirror_bgi_integrated::flash::InlineSwf,
    rect: [i32; 4],
    last_tick: Option<u64>,
    shown: bool,
}

struct Embedded {
    asset_root: String,
    locals: BTreeMap<u16, i32>,
    returned: Option<String>,
}

impl Runtime {
    #[cfg(not(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32")))]
    fn flash_command(&mut self, name: &str, raw: &str, host: &mut dyn HostServices) -> Result<()> {
        ensure!(
            self.current_id.is_none(),
            "YST FLASH commands require SYSTEM"
        );
        let a = syn::args(raw)?;
        match name {
            "FLASH" => {
                only(&a, &["FILE", "X", "Y", "SX", "SY", "PLAY"])?;
                let asset = self.string_expr(a.get("FILE").context("YST FLASH needs FILE")?)?;
                source::relative(&asset)?;
                ensure!(
                    asset.to_ascii_lowercase().ends_with(".swf"),
                    "YST FLASH needs a loose SWF"
                );
                let x = a
                    .get("X")
                    .map(|v| self.integer(v, -8192, 8192))
                    .transpose()?
                    .unwrap_or(0);
                let y = a
                    .get("Y")
                    .map(|v| self.integer(v, -8192, 8192))
                    .transpose()?
                    .unwrap_or(0);
                let w = a
                    .get("SX")
                    .map(|v| self.integer(v, 1, 8192))
                    .transpose()?
                    .unwrap_or(self.config.canvas[0] as i32);
                let h = a
                    .get("SY")
                    .map(|v| self.integer(v, 1, 8192))
                    .transpose()?
                    .unwrap_or(self.config.canvas[1] as i32);
                let autoplay = a
                    .get("PLAY")
                    .map(|v| self.integer(v, 0, 1))
                    .transpose()?
                    .unwrap_or(0)
                    == 1;
                self.end_flash(host)?;
                let path = VfsPath::new(Mount::Asset, &asset)?;
                let storage = host.storage(self.id)?;
                ensure!(
                    storage.metadata(Mount::Asset, &asset)?.is_some(),
                    "missing YST SWF: {asset}"
                );
                let player =
                    crysirror_bgi_integrated::flash::InlineSwf::start(storage, path, autoplay)?;
                self.flash = Some(FlashMovie {
                    player,
                    rect: [x, y, w, h],
                    last_tick: None,
                    shown: false,
                });
                Ok(())
            }
            "FLASHEND" => {
                only(&a, &[])?;
                self.end_flash(host)
            }
            "FLASHINFO" => {
                let keys = ["PLAY", "FRAME", "TOTALFRAME", "X", "Y", "SX", "SY"];
                only(
                    &a,
                    &["PLAY", "FRAME", "TOTALFRAME", "X", "Y", "SX", "SY", "LET"],
                )?;
                let mut fields = keys.into_iter().filter(|key| a.contains_key(*key));
                let field = fields.next().context("missing YST FLASHINFO field")?;
                ensure!(fields.next().is_none(), "multiple YST FLASHINFO fields");
                self.arg(&a, field, 1, 1)?;
                let film = self.flash.as_ref().context("YST FLASHINFO without movie")?;
                let value = match field {
                    "PLAY" => i32::from(film.player.position.playing),
                    "FRAME" => i32::from(film.player.position.frame),
                    "TOTALFRAME" => {
                        i32::from(film.player.total_frames().context("pending SWF timeline")?)
                    }
                    "X" => film.rect[0],
                    "Y" => film.rect[1],
                    "SX" => film.rect[2],
                    "SY" => film.rect[3],
                    _ => unreachable!(),
                };
                self.write_value(
                    a.get("LET").context("missing YST FLASHINFO LET")?,
                    f64::from(value),
                )
            }
            _ => unreachable!(),
        }
    }
    #[cfg(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32"))]
    fn flash_command(&mut self, _: &str, _: &str, _: &mut dyn HostServices) -> Result<()> {
        bail!("YST embedded Flash is not supported on this target")
    }
    #[cfg(not(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32")))]
    fn end_flash(&mut self, host: &mut dyn HostServices) -> Result<()> {
        if self.flash.take().is_some_and(|film| film.shown) {
            self.layers.remove(&FLASH_LAYER);
            self.dirty.insert(FLASH_LAYER);
            host.release_surface(self.id, FLASH_LAYER)?;
        }
        Ok(())
    }
    fn flash_pending(&self) -> bool {
        #[cfg(not(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32")))]
        return self.flash.as_ref().is_some_and(|film| !film.shown);
        #[cfg(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32"))]
        false
    }
    fn flash_tick(&mut self, host: &mut dyn HostServices) -> Result<bool> {
        #[cfg(not(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32")))]
        {
            let Some(film) = self.flash.as_mut() else {
                return Ok(false);
            };
            let frame = film.player.poll()?;
            let now = self.now;
            let delta = film.last_tick.map_or(17, |last| now.saturating_sub(last));
            let playing = film.player.position.playing;
            if (!film.shown && frame.is_none() || playing)
                && delta > 0
                && film.player.tick(delta)?
            {
                film.last_tick = Some(now);
            }
            if let Some(frame) = frame {
                let path = host.present_surface(
                    self.id,
                    FLASH_LAYER,
                    frame.size[0],
                    frame.size[1],
                    &frame.rgba,
                )?;
                if self.config.sound && !frame.pcm.is_empty() {
                    host.submit_pcm(
                        self.id,
                        crysirror_bgi_integrated::flash::InlineSwf::SAMPLE_RATE,
                        &frame.pcm,
                    )?;
                }
                if !film.shown {
                    film.shown = true;
                    let mut layer = Layer::new(i32::MAX);
                    layer.rect = film.rect;
                    layer.asset = Some(path.relative().to_owned());
                    self.insert(FLASH_LAYER, layer)?;
                }
            }
            return Ok(playing);
        }
        #[cfg(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32"))]
        {
            let _ = host;
            Ok(false)
        }
    }
    fn new(id: ClientId, config: YstConfig) -> Self {
        Self {
            id,
            config,
            embedded: None,
            boot: None,
            program: None,
            init: 0,
            globals: BTreeMap::new(),
            global_arrays: BTreeMap::new(),
            shared_strings: BTreeMap::new(),
            current: Fiber {
                priority: 100,
                ..Default::default()
            },
            current_id: None,
            suspended_system: None,
            tasks: BTreeMap::new(),
            menus: Menus::default(),
            menu_code: 0,
            dialog: None,
            ids: BTreeMap::new(),
            layers: BTreeMap::new(),
            published: BTreeSet::new(),
            dirty: BTreeSet::new(),
            text: Text::default(),
            fps: 60,
            input: ADVANCE,
            mouse_enabled: true,
            keyboard_enabled: true,
            controller_enabled: true,
            controls: Controls::default(),
            controls_next: true,
            seed: None,
            random: None,
            civil_request: None,
            civil_sample: None,
            pointer: Pointer::default(),
            coverage: Coverage::default(),
            bitmap: None,
            owned_bitmaps: BTreeSet::new(),
            save_write: None,
            #[cfg(not(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32")))]
            flash: None,
            host_os: None,
            monitor_window: false,
            monitor_immediate_close: false,
            halt: false,
            start_ms: None,
            now: 0,
        }
    }
    pub(crate) fn for_eris(
        host: &mut dyn HostServices,
        client: ClientId,
        root: &str,
        entry: &str,
        locals: BTreeMap<u16, i32>,
    ) -> Result<Self> {
        let storage = host.storage(client)?;
        let dir = format!("{root}/script/UserScript");
        let mut program = Program::default();
        let mut remaining = 256 * 1024;
        for name in storage.list(Mount::Asset, &dir)? {
            if !name.to_ascii_lowercase().ends_with(".yst") {
                continue;
            }
            let path = format!("{dir}/{name}");
            let input = storage.open_asset(&VfsPath::new(Mount::Asset, &path)?)?;
            let len = usize::try_from(input.len()?)?;
            ensure!(len > 0 && len <= remaining, "embedded YST source budget");
            remaining -= len;
            let mut data = vec![0; len];
            let mut pos = 0;
            while pos < len {
                let n = input.read_at(pos as u64, &mut data[pos..])?;
                ensure!(n > 0 && n <= len - pos, "short embedded YST read");
                pos += n;
            }
            program.add(&path, &source::decode(&data)?)?;
            program.code.push(Line {
                path,
                number: 0,
                op: Op::SourceEnd,
            });
        }
        let entry = source::normalize(entry);
        program.link(&entry)?;
        let mut vm = Self::new(
            client,
            YstConfig {
                scripts: vec![],
                canvas: crate::CANVAS,
                sound: true,
                compiled: None,
            },
        );
        vm.current.pc = program.labels[&entry];
        vm.program = Some(program);
        vm.embedded = Some(Embedded {
            asset_root: root.into(),
            locals,
            returned: None,
        });
        Ok(vm)
    }

    pub(crate) fn step_eris(
        &mut self,
        host: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<(VmYield, Option<(String, BTreeMap<u16, i32>)>)> {
        let y = self.run(host, input, budget)?;
        let scope = self.embedded.as_mut().context("YST is not embedded")?;
        if let Some(label) = scope.returned.take() {
            // A normal return must not leave any owned drawing resources behind.
            ensure!(
                self.published.is_empty() && self.layers.is_empty(),
                "YST return with live layers"
            );
            return Ok((y, Some((label, std::mem::take(&mut scope.locals)))));
        }
        ensure!(!self.halt, "embedded YST halted without ERIS.ON");
        Ok((y, None))
    }

    fn boot(&mut self, host: &mut dyn HostServices) -> Result<()> {
        if let Some(receiver) = &self.boot {
            match receiver.try_recv() {
                Ok(found) => {
                    let p = found?;
                    self.current.pc = p.entry;
                    self.program = Some(p);
                    self.boot = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => bail!("YST source worker stopped"),
            }
        } else {
            self.host_os = host.host_information().ok().map(|info| info.os_name);
            let storage = host.storage(self.id)?;
            let cfg = self.config.clone();
            let (tx, rx) = mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("crysirror-yst-source".into())
                .spawn(move || {
                    let _ = tx.send(Program::load(storage.as_ref(), &cfg));
                })?;
            self.boot = Some(rx);
        }
        Ok(())
    }
    fn expr(&self, raw: &str) -> Result<(f64, bool)> {
        self.value(raw).map(|v| (v.f64(), v.is_float()))
    }
    /// Exact evaluation: integers keep all 64 bits.
    fn value(&self, raw: &str) -> Result<syn::Value> {
        syn::expr(raw, |name, index| {
            // These describe CrySirror's virtual canvas, per-project sound
            // admission and writable save capability, not Windows APIs.
            let digital = |value: Option<i32>| {
                value
                    .map(|v| (f64::from(v), false))
                    .with_context(|| format!("unsupported YST input variable @{name}"))
            };
            match (name, index) {
                (name, []) if name.starts_with("_KEY_") => digital(self.controls.key(name)),
                ("_PAD_UP", [n]) => digital(self.controls.pad(*n, 17)),
                ("_PAD_DOWN", [n]) => digital(self.controls.pad(*n, 18)),
                ("_PAD_LEFT", [n]) => digital(self.controls.pad(*n, 19)),
                ("_PAD_RIGHT", [n]) => digital(self.controls.pad(*n, 20)),
                ("_PAD_BUTTON", [n, m]) if (0..17).contains(m) => {
                    digital(self.controls.pad(*n, *m as usize))
                }
                (name, _) if name.starts_with("_PAD_") => {
                    bail!("unsupported YST pad selector @{name}")
                }
                ("_PINT", [index]) if (1..=8).contains(index) => Ok((
                    self.current
                        .calls
                        .last()
                        .context("YST parameter outside GOSUB")?
                        .ints[*index as usize - 1],
                    false,
                )),
                ("_RINT", [index @ 1..=8]) => Ok((
                    f64::from(
                        self.current.return_ints[*index as usize - 1]
                            .context("unbound YST result integer")?,
                    ),
                    false,
                )),
                ("_SCREEN_COLOR", []) => Ok((32., false)),
                ("_OS_SOUND", []) => Ok((f64::from(u8::from(self.config.sound)), false)),
                ("_OS_VERSION", []) => {
                    let os = self.host_os.as_deref().context("YST host OS unavailable")?;
                    ensure!(os != "windows", "YST Windows OS version not attested");
                    // None of the pre-Vista Windows variants queried by this
                    // legacy script applies to an identified non-Windows host.
                    // Official @_OS_VERSION uses 255 for other systems.
                    Ok((255., false))
                }

                ("_INP", [code]) => digital(self.controls.code(*code)),
                // CrySirror runs projects in release mode.
                ("_DEBUGMODE", []) => Ok((0., false)),
                ("_MEDIA_READONLY", []) => Ok((0., false)),
                ("_MOUSE_X", []) => Ok((f64::from(self.pointer.point[0]), false)),
                ("_MOUSE_Y", []) => Ok((f64::from(self.pointer.point[1]), false)),
                ("_MOUSE_L", []) => Ok((f64::from(self.pointer.left), false)),
                ("_MOUSE_R", []) => Ok((f64::from(self.pointer.right), false)),
                ("_MOUSELAST", []) => Ok((f64::from(self.pointer.last_button), false)),
                ("_KEYLAST", []) => Ok((f64::from(self.controls.last_key()), false)),

                ("_MENUCODE", []) => Ok((f64::from(self.menu_code), false)),
                ("_PAI", []) => Ok((std::f64::consts::PI, true)),
                ("_LC", []) => Ok((
                    f64::from(
                        self.current
                            .repeats
                            .last()
                            .context("YST @_LC outside loop")?
                            .counter,
                    ),
                    false,
                )),
                ("_TIME", [0, index]) => {
                    let t = self
                        .civil_sample
                        .context("YST host time sample unavailable")?;
                    Ok((f64::from(Self::civil_field(t, *index)?), false))
                }
                ("_OS_TIME", [0 | 1]) => Ok((
                    self.now.saturating_sub(self.start_ms.unwrap_or(self.now)) as f64,
                    false,
                )),
                (_, []) => {
                    return self
                        .current
                        .nums
                        .get(name)
                        .or_else(|| self.globals.get(name))
                        .copied()
                        .with_context(|| format!("unbound YST variable @{name}"));
                }
                (_, selector) => {
                    let array = self
                        .current
                        .arrays
                        .get(name)
                        .or_else(|| self.global_arrays.get(name))
                        .with_context(|| format!("unbound YST array @{name}"))?;
                    let selector = selector
                        .iter()
                        .map(|&i| usize::try_from(i))
                        .collect::<Result<Vec<_>, _>>()?;
                    let value = flat_index(&array.dims, &selector)
                        .and_then(|i| array.values.get(i))
                        .with_context(|| {
                            format!("YST array index out of bounds: @{name}{selector:?}")
                        })?;
                    return Ok(*value);
                }
            }
            .map(|(v, float)| syn::Value::from_pair(v, float))
        })
    }
    fn n(&self, raw: &str) -> Result<f64> {
        if raw.trim_start().starts_with(['$', '"']) {
            let mut quote = false;
            let mut nesting = 0;
            for (i, ch) in raw.char_indices() {
                if ch == '"' {
                    quote = !quote;
                    continue;
                }
                if quote {
                    continue;
                }
                if ch == '(' {
                    nesting += 1;
                } else if ch == ')' {
                    nesting -= 1;
                }
                if nesting == 0 && (raw[i..].starts_with("==") || raw[i..].starts_with("!=")) {
                    let left = self.string_expr(&raw[..i])?;
                    let right = self.string_expr(&raw[i + 2..])?;
                    return Ok(f64::from(u8::from((left == right) == (ch == '='))));
                }
            }
            bail!("unsupported YST string comparison")
        }
        Ok(self.expr(raw)?.0)
    }
    fn integer(&self, raw: &str, min: i32, max: i32) -> Result<i32> {
        let x = if raw.trim_start().starts_with(['$', '"']) {
            self.n(raw)? as i64
        } else {
            self.value(raw)?.int()
        };
        ensure!(
            (i64::from(min)..=i64::from(max)).contains(&x),
            "YST argument out of range: {raw}"
        );
        Ok(x as i32)
    }
    fn variable(raw: &str) -> Result<String> {
        let var = raw
            .trim()
            .strip_prefix('@')
            .context("expected YST numeric variable")?;
        ensure!(
            !var.is_empty()
                && var.len() <= 64
                && !var.starts_with('_')
                && var.split('.').all(|part| {
                    !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                }),
            "unsupported YST numeric variable {raw}"
        );
        Ok(var.to_ascii_uppercase())
    }
    fn write(
        &mut self,
        variable: String,
        value: f64,
        hint: Option<bool>,
        global: bool,
    ) -> Result<()> {
        ensure!(value.is_finite(), "YST variable value range");
        self.write_num(variable, syn::Value::Flt(value), hint, global)
    }
    fn write_num(
        &mut self,
        variable: String,
        value: syn::Value,
        hint: Option<bool>,
        global: bool,
    ) -> Result<()> {
        if variable == "_MENUCODE" {
            ensure!(
                hint.is_none() && value.f64() == 0.,
                "YST may only clear the pending menu code"
            );
            self.menu_code = 0;
            return Ok(());
        }
        let dest = if global
            || (hint.is_none()
                && !self.current.nums.contains_key(&variable)
                && self.globals.contains_key(&variable))
        {
            &mut self.globals
        } else {
            &mut self.current.nums
        };
        let float = hint
            .or_else(|| dest.get(&variable).map(|v| v.is_float()))
            .context("YST assignment to undeclared variable")?;
        ensure!(
            dest.len() < 65_536 || dest.contains_key(&variable),
            "YST variable budget"
        );
        dest.insert(variable, value.as_type(float));
        Ok(())
    }
    /// `left op= rhs` for the nine YU-RIS assignment operators.
    fn compound(&self, left: &str, op: &str, rhs: &str) -> Result<syn::Value> {
        let value = self.value(rhs)?;
        if op.is_empty() {
            return Ok(value);
        }
        self.value(left)?.binary(value, op)
    }
    fn assign_array(
        &mut self,
        left: &str,
        rhs: Option<&str>,
        op: &str,
        declare: Option<bool>,
        global: bool,
    ) -> Result<()> {
        let (name, index) = self.array_target(left)?;
        ensure!(
            op.is_empty() || declare.is_none(),
            "YST compound array declaration"
        );
        let value = match rhs {
            Some(rhs) => self.compound(left, op, rhs)?,
            None => syn::Value::Int(0),
        };
        ensure!(
            declare.is_some() || rhs.is_some(),
            "missing YST array assignment value"
        );
        self.write_array_num(name, index, value, declare, global)
    }
    /// Comma-separated element selectors or declared extents.
    fn selectors(&self, raw: &str) -> Result<Vec<usize>> {
        let mut out = Vec::new();
        let (mut depth, mut quoted, mut start) = (0i32, false, 0);
        for (i, c) in raw.char_indices().chain([(raw.len(), ',')]) {
            match c {
                '"' => quoted = !quoted,
                '(' if !quoted => depth += 1,
                ')' if !quoted => depth -= 1,
                ',' if !quoted && depth == 0 => {
                    ensure!(out.len() < 8, "YST array dimension budget");
                    out.push(self.integer(&raw[start..i], 0, ARRAY_ELEMENTS as i32)? as usize);
                    start = i + 1;
                }
                _ => {}
            }
        }
        Ok(out)
    }
    fn array_target(&self, raw: &str) -> Result<(String, Vec<usize>)> {
        let (name, selector) = raw
            .trim()
            .split_once('(')
            .context("missing YST array selector")?;
        let selector = selector
            .strip_suffix(')')
            .context("unclosed YST array selector")?;
        Ok((Self::variable(name)?, self.selectors(selector)?))
    }
    fn write_value(&mut self, raw: &str, value: f64) -> Result<()> {
        if raw.contains('(') {
            let (name, index) = self.array_target(raw)?;
            self.write_array(name, index, value, None, false)
        } else {
            self.write(Self::variable(raw)?, value, None, false)
        }
    }
    fn write_array(
        &mut self,
        name: String,
        index: Vec<usize>,
        value: f64,
        declare: Option<bool>,
        global: bool,
    ) -> Result<()> {
        ensure!(value.is_finite(), "YST array value range");
        self.write_array_num(name, index, syn::Value::Flt(value), declare, global)
    }
    fn write_array_num(
        &mut self,
        name: String,
        index: Vec<usize>,
        value: syn::Value,
        declare: Option<bool>,
        global: bool,
    ) -> Result<()> {
        let dest = if global
            || (declare.is_none()
                && !self.current.arrays.contains_key(&name)
                && self.global_arrays.contains_key(&name))
        {
            &mut self.global_arrays
        } else {
            &mut self.current.arrays
        };
        if let Some(float) = declare {
            let prior = dest.get(&name).map_or(0, |a| a.values.len());
            let allocated = dest.values().map(|a| a.values.len()).sum::<usize>() - prior;
            let len = index.iter().try_fold(1usize, |n, &d| n.checked_mul(d)).unwrap_or(0);
            ensure!(
                len > 0 && allocated + len <= ARRAY_ELEMENTS,
                "YST array allocation budget"
            );
            dest.insert(
                name,
                NumericArray {
                    values: vec![value.as_type(float); len],
                    float,
                    dims: index,
                },
            );
        } else {
            let array = dest
                .get_mut(&name)
                .with_context(|| format!("unbound YST array @{name}"))?;
            let float = array.float;
            let slot = flat_index(&array.dims, &index)
                .and_then(|i| array.values.get_mut(i))
                .with_context(|| format!("YST array index out of bounds: @{name}{index:?}"))?;
            *slot = value.as_type(float);
        }
        Ok(())
    }
    fn assign(&mut self, raw: &str, declare: Option<bool>, global: bool) -> Result<()> {
        let Some((left, rhs)) = raw.split_once('=') else {
            if raw.contains('(') {
                return self.assign_array(raw, None, "", declare, global);
            }
            return self.write(Self::variable(raw)?, 0., declare, global);
        };
        let trimmed = left.trim_end();
        let (left, math) = ["+", "-", "*", "/", "%", "&", "|", "^"]
            .into_iter()
            .find_map(|op| trimmed.strip_suffix(op).map(|l| (l, op)))
            .unwrap_or((left, ""));
        if self.embedded.is_some() && left.trim().starts_with("@L.I(") {
            ensure!(
                !global && declare.is_none() && math.is_empty(),
                "unsupported ERIS local write"
            );
            let key = source::legacy_local(left.trim())?;
            let value = self.integer(rhs, i32::MIN, i32::MAX)?;
            let locals = &mut self.embedded.as_mut().unwrap().locals;
            ensure!(
                locals.len() < 4096 || locals.contains_key(&key),
                "ERIS local bank budget"
            );
            locals.insert(key, value);
            return Ok(());
        }
        if left.contains('(') {
            return self.assign_array(left, Some(rhs), math, declare, global);
        }
        let name = if left.trim().eq_ignore_ascii_case("@_MENUCODE") {
            "_MENUCODE".into()
        } else {
            Self::variable(left)?
        };
        let next = if rhs.trim_start().starts_with(['$', '"']) {
            syn::Value::Flt(self.n(rhs)?)
        } else {
            self.compound(left, math, rhs)?
        };
        self.write_num(name, next, declare, global)
    }
    fn string_name(raw: &str) -> Result<String> {
        let var = raw
            .trim()
            .strip_prefix('$')
            .context("expected YST string variable")?;
        ensure!(
            !var.is_empty()
                && var.len() <= 64
                && var.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
            "unsupported YST string variable {raw}"
        );
        Ok(var.to_ascii_uppercase())
    }
    fn read_string(&self, name: &str) -> Result<&ScriptString> {
        self.current
            .strings
            .get(name)
            .or_else(|| self.shared_strings.get(name))
            .with_context(|| format!("unbound YST string ${name}"))
    }
    fn string_expr(&self, raw: &str) -> Result<String> {
        let mut out = String::new();
        let mut quote = false;
        let mut depth = 0i32;
        let mut start = 0;
        // `$_CHR(n)` yields one byte; consecutive bytes form CP932 text.
        let mut bytes: Vec<u8> = Vec::new();
        let flush = |out: &mut String, bytes: &mut Vec<u8>| -> Result<()> {
            if !bytes.is_empty() {
                out.push_str(&source::decode(bytes).context("YST $_CHR byte sequence")?);
                bytes.clear();
            }
            Ok(())
        };
        let plus = raw
            .char_indices()
            .filter_map(|(i, c)| {
                match c {
                    '"' => quote = !quote,
                    '(' if !quote => depth += 1,
                    ')' if !quote => depth -= 1,
                    _ => {}
                }
                (c == '+' && !quote && depth == 0).then_some(i)
            })
            .chain(std::iter::once(raw.len()));
        for i in plus {
            let piece = raw[start..i].trim();
            if let Some(code) = piece
                .strip_prefix("$_CHR(")
                .and_then(|p| p.strip_suffix(')'))
            {
                bytes.push(self.integer(code, 0, 255)? as u8);
                start = i + 1;
                continue;
            }
            flush(&mut out, &mut bytes)?;
            if piece.starts_with('"') {
                let text = piece
                    .strip_prefix('"')
                    .and_then(|p| p.strip_suffix('"'))
                    .context("unsupported YST string literal")?;
                ensure!(
                    !text.contains('"'),
                    "unexpected quote inside YST string literal"
                );
                out.push_str(text);
            } else if let Some(numeric) = piece.strip_prefix('$').filter(|v| v.starts_with('@')) {
                // 0.276 sample 009 renders FLASHINFO's integer frame counts
                // through the original $@NAME decimal-text conversion.
                Self::variable(numeric)?;
                let (value, float) = self.expr(numeric)?;
                ensure!(
                    !float
                        && value.is_finite()
                        && value.fract() == 0.
                        && (i32::MIN as f64..=i32::MAX as f64).contains(&value),
                    "unsupported YST non-integer string conversion {piece}"
                );
                out.push_str(&(value as i32).to_string());
            } else {
                if let Some(index) = piece
                    .strip_prefix("$_RSTR(")
                    .and_then(|s| s.strip_suffix(')'))
                {
                    let slot = self.integer(index, 1, 8)? as usize - 1;
                    out.push_str(
                        self.current.returns[slot]
                            .as_deref()
                            .context("unbound YST result string")?,
                    );
                    ensure!(out.len() <= 8192, "YST string budget");
                    start = i + 1;
                    continue;
                }
                if let Some(index) = piece
                    .strip_prefix("$_PSTR(")
                    .and_then(|s| s.strip_suffix(')'))
                {
                    let slot = self.integer(index, 1, 8)? as usize - 1;
                    out.push_str(
                        &self
                            .current
                            .calls
                            .last()
                            .context("YST string parameter outside GOSUB")?
                            .strings[slot],
                    );
                    ensure!(out.len() <= 8192, "YST string budget");
                    start = i + 1;
                    continue;
                }
                if piece.contains('(') {
                    let (name, slot) = self.string_array_target(piece)?;
                    let ScriptString::Array(values, dims) = self.read_string(&name)? else {
                        bail!("unbound YST string array")
                    };
                    out.push_str(
                        flat_index(dims, &slot)
                            .and_then(|i| values.get(i))
                            .context("YST string array index out of bounds")?,
                    );
                    ensure!(out.len() <= 8192, "YST string budget");
                    start = i + 1;
                    continue;
                }
                let name = Self::string_name(piece)?;
                if name == "_TEXT" {
                    out.push_str(&self.text.source_text);
                } else {
                    let ScriptString::Text(text) = self.read_string(&name)? else {
                        bail!("YST script position is not displayable text");
                    };
                    out.push_str(text);
                }
            }
            ensure!(out.len() <= 65_536, "YST string budget");
            start = i + 1;
        }
        flush(&mut out, &mut bytes)?;
        Ok(out)
    }
    fn put_string(&mut self, raw: &str, text: String, declare: bool, global: bool) -> Result<()> {
        self.put_string_value(raw, ScriptString::Text(text), declare, global)
    }
    fn put_string_value(
        &mut self,
        raw: &str,
        value: ScriptString,
        declare: bool,
        global: bool,
    ) -> Result<()> {
        let name = Self::string_name(raw)?;
        ensure!(
            !name.starts_with('_') && !matches!(&value, ScriptString::Text(s) if s.len() > 8192),
            "YST string assignment budget"
        );
        let dest = if global
            || (!declare
                && !self.current.strings.contains_key(&name)
                && self.shared_strings.contains_key(&name))
        {
            &mut self.shared_strings
        } else {
            &mut self.current.strings
        };
        ensure!(
            dest.contains_key(&name) || (declare && dest.len() < 256),
            "unbound YST string ${name}"
        );
        dest.insert(name, value);
        Ok(())
    }
    fn string_array_target(&self, raw: &str) -> Result<(String, Vec<usize>)> {
        let (name, selector) = raw
            .trim()
            .split_once('(')
            .context("expected YST string array")?;
        let selector = selector
            .strip_suffix(')')
            .context("unclosed YST string array selector")?;
        Ok((Self::string_name(name)?, self.selectors(selector)?))
    }
    fn assign_string(&mut self, raw: &str, declare: bool, global: bool) -> Result<()> {
        let (name, rhs) = raw
            .split_once('=')
            .map_or((raw, None), |(name, rhs)| (name, Some(rhs)));
        let value = rhs
            .map(|rhs| self.string_expr(rhs))
            .transpose()?
            .unwrap_or_default();
        ensure!(
            rhs.is_some() || declare,
            "missing YST string assignment value"
        );
        if name.contains('(') {
            let (name, slot) = self.string_array_target(name)?;
            ensure!(!name.starts_with('_'), "reserved YST string array");
            let dest = if global
                || (!declare
                    && !self.current.strings.contains_key(&name)
                    && self.shared_strings.contains_key(&name))
            {
                &mut self.shared_strings
            } else {
                &mut self.current.strings
            };
            if declare {
                let allocated: usize = dest
                    .iter()
                    .filter_map(|(k, v)| match v {
                        ScriptString::Array(a, _) if k != &name => Some(a.len()),
                        _ => None,
                    })
                    .sum();
                let len = slot.iter().try_fold(1usize, |n, &d| n.checked_mul(d)).unwrap_or(0);
                ensure!(
                    len > 0
                        && allocated + len <= ARRAY_ELEMENTS / 4
                        && (dest.len() < 4096 || dest.contains_key(&name))
                        && value.len().saturating_mul(len) <= 1 << 22,
                    "YST declared string array budget"
                );
                dest.insert(name, ScriptString::Array(vec![value; len], slot));
            } else {
                let Some(ScriptString::Array(a, dims)) = dest.get_mut(&name) else {
                    bail!("unbound YST string array ${name}")
                };
                let at = flat_index(dims, &slot);
                ensure!(
                    at.and_then(|i| a.get(i))
                        .is_some_and(|old| a.iter().map(String::len).sum::<usize>() - old.len()
                            + value.len()
                            <= 1 << 22),
                    "YST string array index or budget"
                );
                a[at.unwrap()] = value;
            }
            return Ok(());
        }
        self.put_string(name, value, declare, global)
    }
    fn layer_id(&mut self, args: &syn::Args, index: &str, name: &str) -> Result<u32> {
        match (args.get(index), args.get(name)) {
            (Some(no), None) => Ok(self.integer(no, 1, 16_777_215)? as u32),
            (no, Some(id)) => {
                let mut id = syn::value(id).to_ascii_uppercase();
                ensure!(!id.chars().any(char::is_control), "invalid YST layer name");
                if let Some(no) = no {
                    id.push('\0');
                    id.push_str(&self.integer(no, 1, 16_777_215)?.to_string());
                }
                ensure!(!id.is_empty() && id.len() <= 128, "YST invalid named layer");
                if let Some(no) = self.ids.get(&id) {
                    return Ok(*no);
                }
                ensure!(self.ids.len() < 512, "YST named layer budget");
                let no = 16_777_216 + self.ids.len() as u32;
                self.ids.insert(id, no);
                Ok(no)
            }
            _ => bail!("YST expects exactly one {index} or {name}"),
        }
    }
    fn asset(&self, host: &mut dyn HostServices, name: &str) -> Result<(String, [i32; 2])> {
        source::relative(name)?;
        let storage = host.storage(self.id)?;
        for ext in ["", ".png", ".jpg", ".bmp", ".gif"] {
            let key = match &self.embedded {
                Some(scope) => format!("{}/{name}{ext}", scope.asset_root),
                None => format!("{name}{ext}"),
            };
            if storage.metadata(Mount::Asset, &key)?.is_some() {
                let size = host.image_size(self.id, &key)?;
                ensure!(
                    size.iter().all(|v| (1..=8192).contains(v)),
                    "YST image bounds"
                );
                return Ok((key, size.map(|v| v as i32)));
            }
        }
        bail!("missing YST image: {name}")
    }
    fn insert(&mut self, id: u32, l: Layer) -> Result<()> {
        ensure!(
            self.layers.len() < 512 || self.layers.contains_key(&id),
            "YST live layer budget"
        );
        self.layers.insert(id, l);
        self.dirty.insert(id);
        self.dirty.extend(
            self.layers
                .iter()
                .filter_map(|(other, layer)| (layer.transition.rule == Some(id)).then_some(*other)),
        );
        Ok(())
    }
    fn publish(&mut self, host: &mut dyn HostServices) -> Result<()> {
        let mut ops = vec![];
        let spans = if let Some(reveal) = self.text.reveal {
            let mut remaining = reveal.before + reveal.visible;
            Some(
                self.text
                    .spans
                    .iter()
                    .filter_map(|span| {
                        let end = glyph_prefix(&span.content, &mut remaining);
                        (end > 0).then(|| {
                            let mut visible = span.clone();
                            visible.content.truncate(end);
                            visible
                        })
                    })
                    .collect::<Vec<_>>(),
            )
        } else {
            None
        };
        let spans = spans.as_deref().unwrap_or(&self.text.spans);
        if self.dirty.contains(&self.text.layer) {
            const SPAN_BASE: u32 = 32_000_000;
            let count = spans.len().saturating_sub(1);
            if count > 0 {
                let l = self
                    .layers
                    .get(&self.text.layer)
                    .context("YST styled text layer missing")?;
                let origin_x = l.rect[0] as f32;
                let origin_y = l.rect[1] as f32;
                let (mut x, mut y) = (origin_x, origin_y);
                let mut line_height = 0.0_f32;
                let font_service = host.text_measurement(self.id)?;
                for (index, span) in spans.iter().enumerate() {
                    if index > 0 {
                        let rect = [
                            x,
                            y,
                            (l.rect[2] as f32 - (x - origin_x)).max(1.),
                            (l.rect[3] as f32 - (y - origin_y)).max(1.),
                        ];
                        ops.push(json!({"op":"put","layer":{
                            "id":SPAN_BASE+index as u32,"rect":rect,"order":[l.order,index],
                            "opacity":u32::from(l.opacity)*255/256,"visible":l.shown,
                            "paint":{"kind":"text","text":span.content,
                                     "font":span.font,"size":span.size,"color":span.color}
                        }}));
                    }
                    if index < count {
                        let mut lines = span.content.split('\n').peekable();
                        while let Some(fragment) = lines.next() {
                            if fragment.is_empty() && lines.peek().is_none() {
                                break;
                            }
                            let metrics = font_service.measure_simple(
                                &span.font,
                                span.size as f32,
                                fragment,
                            )?;
                            line_height = line_height.max(metrics.line_height);
                            if lines.peek().is_some() {
                                x = origin_x;
                                y += line_height;
                                line_height = 0.;
                            } else {
                                x += metrics.advance;
                            }
                        }
                    }
                }
            }
            for index in count + 1..=self.text.published_spans {
                ops.push(json!({"op":"remove","id":SPAN_BASE+index as u32}));
            }
            self.text.published_spans = count;
        }
        for id in std::mem::take(&mut self.dirty) {
            let Some(l) = self.layers.get(&id) else {
                if self.published.remove(&id) {
                    ops.push(json!({"op":"remove","id":id}));
                }
                continue;
            };
            let paint = if let Some(span) = spans.first().filter(|_| id == self.text.layer) {
                json!({"kind":"text","text":span.content,"font":span.font,"size":span.size,"color":span.color})
            } else if let Some((text, font, size)) = &l.text {
                json!({"kind":"text","text":text,"font":font,"size":size,"color":[255,255,255,255]})
            } else if let Some(asset) = &l.asset {
                json!({"kind":"image","asset":asset})
            } else if let Some(color) = l.solid {
                json!({"kind":"solid","color":color})
            } else {
                if self.published.remove(&id) {
                    ops.push(json!({"op":"remove","id":id}));
                }
                continue;
            };
            let opacity = l.transition.render_opacity(l.opacity);
            let mut layer = json!({"id":id,"rect":l.rect,"order":[l.order,0],"paint":paint,"blend":l.blend,"visible":l.shown,"opacity":opacity});
            if let Some(rule_id) = l.transition.rule.filter(|_| l.transition.precision != 0) {
                let rule = self
                    .layers
                    .get(&rule_id)
                    .context("YST missing transition rule layer")?;
                let asset = rule
                    .asset
                    .as_ref()
                    .context("YST transition rule is not a loose image")?;
                ensure!(
                    rule.rect
                        == [
                            0,
                            0,
                            self.config.canvas[0] as i32,
                            self.config.canvas[1] as i32
                        ]
                        && rule.rotate_deg == 0.
                        && host.image_size(self.id, asset)? == self.config.canvas,
                    "YST transition needs a canvas-sized untransformed source rule"
                );
                // Use the owner's layer mask, not a global previous-frame
                // transition. T is directly script-controlled every frame.
                layer["filter"] = json!({"mask":{
                    "asset":asset, "channel":"red", "coverage":{
                        "progress":f32::from(l.transition.phase)/256.,
                        "feather":1.-f32::from(l.transition.precision)/256.,
                        "canvas":self.config.canvas
                    }
                }});
            }
            if l.rotate_deg != 0. {
                layer["transform"] = json!({"pivot_x":l.rect[2] as f64/2.,"pivot_y":l.rect[3] as f64/2.,"rotate":l.rotate_deg.to_radians()});
                if l.clip_rotation {
                    layer["viewport_clip"] = json!(l.rect);
                }
            }
            ops.push(json!({"op":"put","layer":layer}));
            self.published.insert(id);
        }
        if !ops.is_empty() {
            host.submit_engine(self.id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
            let expired = self
                .owned_bitmaps
                .iter()
                .filter(|path| {
                    !self
                        .layers
                        .values()
                        .any(|layer| layer.asset.as_ref() == Some(*path))
                })
                .cloned()
                .collect::<Vec<_>>();
            for path in expired {
                host.release_image_resource(self.id, &path)?;
                self.owned_bitmaps.remove(&path);
            }
        }
        Ok(())
    }
    fn canvas_layer(&mut self, raw: &str, host: &mut dyn HostServices) -> Result<()> {
        let a = syn::args(raw)?;
        let id = self.layer_id(&a, "NO", "ID")?;
        let mut l = self
            .layers
            .get(&id)
            .cloned()
            .unwrap_or_else(|| Layer::new(id.min(i32::MAX as u32) as i32));
        if let Some(file) = a.get("FILE") {
            l.solid = None;
            let file = if file.trim_start().starts_with('$') {
                self.string_expr(file)?
            } else {
                syn::value(file).to_owned()
            };
            if file.is_empty() {
                l.asset = None;
            } else {
                let (path, size) = self.asset(host, &file)?;
                l.asset = Some(path);
                l.rect[2..].copy_from_slice(&size);
            }
            l.rotate_deg = 0.;
            l.clip_rotation = false;
            l.text = None;
        }
        for (k, v) in a {
            match k.as_str() {
                "NO" | "ID" | "FILE" => {}
                "X" => l.rect[0] = self.integer(&v, -8192, 8192)?,
                "Y" => l.rect[1] = self.integer(&v, -8192, 8192)?,
                "X+" | "X-" | "Y+" | "Y-" => {
                    let component = usize::from(k.starts_with('Y'));
                    let delta = self.integer(&v, -8192, 8192)?;
                    let sign = if k.ends_with('+') { 1 } else { -1 };
                    let next = l.rect[component] + sign * delta;
                    ensure!(
                        (-8192..=8192).contains(&next),
                        "YST relative layer position range"
                    );
                    l.rect[component] = next;
                }
                "T" => l.transition.phase = self.integer(&v, 0, 256)? as u16,
                "T+" | "T-" => {
                    let delta = self.integer(&v, -256, 256)?;
                    let sign = if k.ends_with('+') { 1 } else { -1 };
                    l.transition.phase =
                        (i32::from(l.transition.phase) + sign * delta).clamp(0, 256) as u16;
                }
                "TA" => l.transition.precision = self.integer(&v, 0, 256)? as u16,
                "TNO" => {
                    let rule = self.integer(&v, 0, 16_777_215)? as u32;
                    ensure!(rule != id, "YST layer cannot use its own rule");
                    l.transition.rule = (rule != 0).then_some(rule);
                }
                "MODE" => {
                    l.blend = match self.integer(&v, 0, 5)? {
                        0 => "normal",
                        1 => "add",
                        2 => "subtract",
                        3 => "multiply",
                        5 => "screen",
                        _ => bail!("unsupported YST CG blend mode {v}"),
                    }
                }
                "SX" => l.rect[2] = self.integer(&v, 1, 8192)?,
                "SY" => l.rect[3] = self.integer(&v, 1, 8192)?,
                "Z" => {
                    l.order = self.integer(&v, -16_777_216, 16_777_216)?;
                    l.explicit_order = true;
                }
                "A" => l.opacity = self.integer(&v, 0, 256)? as u16,
                "A+" | "A-" => {
                    let delta = self.integer(&v, -256, 256)?;
                    let sign = if k.ends_with('+') { 1 } else { -1 };
                    l.opacity = (i32::from(l.opacity) + sign * delta).clamp(0, 256) as u16;
                }
                "E" => l.shown = self.integer(&v, 0, 1)? != 0,
                _ => bail!("unsupported YST CG option {k}"),
            }
        }
        self.insert(id, l)
    }
    fn canvas_info(
        &mut self,
        mut a: syn::Args,
        legacy: bool,
        host: &mut dyn HostServices,
    ) -> Result<()> {
        if legacy {
            // The 0.203 release notice documents only the old RGB=1/MODE=1
            // query as equivalent to the new CGINFO ONMOUSE color probe.
            only(&a, &["NO", "ID", "MODE", "RGB", "X", "Y", "LET"])?;
            ensure!(
                a.contains_key("MODE") && a.contains_key("RGB"),
                "missing YST CGCOLOR mode or RGB selector"
            );
            self.arg(&a, "MODE", 1, 1)?;
            self.arg(&a, "RGB", 1, 1)?;
            a.remove("MODE");
            a.remove("RGB");
            let x = a.remove("X").context("missing YST CGCOLOR X")?;
            let y = a.remove("Y").context("missing YST CGCOLOR Y")?;
            a.insert("ONMOUSE".to_owned(), "1".to_owned());
            a.insert("SET".to_owned(), x);
            a.insert("SET2".to_owned(), y);
        }
        only(
            &a,
            &[
                "NO", "ID", "SX", "SY", "EXIST", "ONMOUSE", "ONMOUSE2", "SET", "SET2", "LET",
            ],
        )?;
        let dest = a.get("LET").context("missing YST CGINFO destination")?;
        let id = self.layer_id(&a, "NO", "ID")?;
        if a.contains_key("EXIST") {
            only(&a, &["NO", "ID", "EXIST", "LET"])?;
            self.arg(&a, "EXIST", 1, 1)?;
            return self.write_value(dest, f64::from(u8::from(self.layers.contains_key(&id))));
        }
        let l = self.layers.get(&id).context("missing YST CGINFO layer")?;
        let mut modes = ["SX", "SY", "ONMOUSE", "ONMOUSE2"]
            .into_iter()
            .filter(|k| a.contains_key(*k));
        let mode = modes.next().context("missing YST CGINFO mode")?;
        ensure!(modes.next().is_none(), "multiple YST CGINFO modes");
        self.arg(&a, mode, 1, 1)?;
        if let "SX" | "SY" = mode {
            ensure!(
                !a.contains_key("SET") && !a.contains_key("SET2"),
                "unexpected YST coordinate"
            );
            let component = if mode == "SX" { 2 } else { 3 };
            return self.write_value(dest, f64::from(l.rect[component]));
        }
        let [x, y] = match (a.get("SET"), a.get("SET2")) {
            (Some(x), Some(y)) => [
                self.integer(x, -16_777_216, 16_777_216)?,
                self.integer(y, -16_777_216, 16_777_216)?,
            ],
            (None, None) => self.pointer.point,
            _ => bail!("incomplete YST CGINFO point"),
        };
        ensure!(l.rotate_deg == 0., "YST CGINFO coverage on rotated layers");
        let x = x.saturating_sub(l.rect[0]);
        let y = y.saturating_sub(l.rect[1]);
        let kind = if mode == "ONMOUSE" {
            HitValue::Color
        } else {
            HitValue::Alpha
        };
        if x < 0 || y < 0 || x >= l.rect[2] || y >= l.rect[3] {
            self.write_value(dest, -1.)?;
        } else if let Some([r, g, b, alpha]) = l.solid {
            let sample = if mode == "ONMOUSE2" {
                i32::from(alpha)
            } else if alpha == 0 {
                -1
            } else {
                i32::from_be_bytes([0, r, g, b])
            };
            self.write_value(dest, f64::from(sample))?;
        } else {
            let asset = l.asset.as_ref().context("YST CGINFO has no source image")?;
            let size = host.image_size(self.id, asset)?;
            ensure!(
                size == [l.rect[2] as u32, l.rect[3] as u32],
                "YST CGINFO coverage on resized layers"
            );
            if let Some((dest, result)) = self.coverage.query(
                host,
                self.id,
                asset,
                dest.to_owned(),
                [x as u32, y as u32],
                kind,
            )? {
                self.write_value(&dest, f64::from(result))?;
            }
        }
        Ok(())
    }
    fn canvas_edit(&mut self, raw: &str, host: &mut dyn HostServices, at: usize) -> Result<()> {
        let a = syn::args(raw)?;
        let id = self.layer_id(&a, "NO", "ID")?;
        let src = self
            .layers
            .get(&id)
            .cloned()
            .context("unbound YST CG source")?;
        let dst = if a.contains_key("NO2") || a.contains_key("ID2") {
            self.layer_id(&a, "NO2", "ID2")?
        } else {
            id
        };
        let mut l = if dst == id {
            src.clone()
        } else {
            self.layers
                .get(&dst)
                .cloned()
                .unwrap_or_else(|| Layer::new(dst as i32))
        };
        if a.contains_key("RECTPAINT") || a.contains_key("RECTPAINT3") {
            only(&a, &["NO", "ID", "RECTPAINT", "RECTPAINT3", "SET"])?;
            let clear = a.contains_key("RECTPAINT3");
            ensure!(
                src.asset.is_none() && (clear || src.text.is_none()),
                "YST paint requires a standalone color or text canvas"
            );
            if clear {
                ensure!(
                    !a.contains_key("RECTPAINT"),
                    "multiple YST painting operations"
                );
                self.arg(&a, "RECTPAINT3", 1, 1)?;
                self.arg(&a, "SET", 0, 0)?;
                // The script clears the canvas pixels before painting each
                // frame-counter label; remove the previous text backing too.
                l.text = None;
                l.solid = Some([0; 4]);
            } else {
                self.arg(&a, "RECTPAINT", 1, 1)?;
                let [_, r, g, b] = self.arg(&a, "SET", 0, 0xffffff)?.to_be_bytes();
                l.solid = Some([r, g, b, 255]);
            }
            return self.insert(dst, l);
        }
        if a.contains_key("SWAP") {
            only(&a, &["NO", "ID", "NO2", "ID2", "SWAP"])?;
            self.arg(&a, "SWAP", 1, 1)?;
            ensure!(
                dst != id && self.layers.contains_key(&dst),
                "YST SWAP requires two distinct existing layers"
            );
            let mut src = src;
            // A default numeric-ID draw order belongs to the target slot;
            // an authored Z attribute follows its layer data.
            if !src.explicit_order {
                src.order = dst as i32;
            }
            if !l.explicit_order {
                l.order = id as i32;
            }
            self.insert(id, l)?;
            return self.insert(dst, src);
        }
        if a.contains_key("COPY") {
            only(&a, &["NO", "ID", "NO2", "ID2", "COPY"])?;
            self.arg(&a, "COPY", 1, 1)?;
            let mut src = src;
            if !src.explicit_order {
                src.order = dst as i32;
            }
            return self.insert(dst, src);
        }
        if let Some(operation) = [
            "SAIDO",
            "MEIDO",
            "AKARUSA",
            "REVERSE",
            "MONO",
            "MOSAIC",
            "DIFFUSION",
            "BLUR",
            "HORIZONTAL",
            "VERTICAL",
        ]
        .into_iter()
        .find(|key| a.contains_key(*key))
        {
            let mut keys = vec!["NO", "ID", "NO2", "ID2", operation];
            if !matches!(operation, "REVERSE" | "HORIZONTAL" | "VERTICAL") {
                keys.push("SET");
            }
            only(&a, &keys)?;
            self.arg(&a, operation, 1, 1)?;
            let edit = match operation {
                "SAIDO" => BitmapEdit::Saturation(self.arg(&a, "SET", 0, 256)?),
                "MEIDO" => {
                    let [_, r, g, b] = self.arg(&a, "SET", 0, 0xffffff)?.to_be_bytes();
                    BitmapEdit::Lightness([r, g, b].map(i32::from))
                }
                "AKARUSA" => BitmapEdit::Brightness(self.arg(&a, "SET", 0, 256)?),
                "MONO" => BitmapEdit::Monochrome(self.arg(&a, "SET", 0, 256)?),
                "MOSAIC" => BitmapEdit::Mosaic(self.arg(&a, "SET", 1, 1024)? as u16),
                "BLUR" => BitmapEdit::Blur(self.arg(&a, "SET", 0, 1024)?),
                "DIFFUSION" => {
                    let radius = self.arg(&a, "SET", 0, 1024)? as u16;
                    let Some(state) = self.random.as_mut() else {
                        self.seed = Some(
                            host.begin_session_seed(self.id, SessionSeedSource::Os { words: 2 })?,
                        );
                        self.current.pc = at;
                        return Ok(());
                    };
                    BitmapEdit::Diffusion {
                        radius,
                        seed: Self::random_word(state) as u32,
                    }
                }
                "HORIZONTAL" | "VERTICAL" => BitmapEdit::Flip {
                    horizontal: operation == "HORIZONTAL",
                },
                _ => BitmapEdit::Reverse,
            };
            ensure!(
                self.bitmap.is_none() && src.rotate_deg == 0.,
                "YST bitmap operation busy or transformed"
            );
            let asset = src
                .asset
                .as_deref()
                .context("YST raster source is not an image")?;
            let size = [u32::try_from(src.rect[2])?, u32::try_from(src.rect[3])?];
            let job = edit.begin(
                host,
                self.id,
                asset,
                size,
                self.owned_bitmaps.contains(asset),
            )?;
            l.rect[2..].copy_from_slice(&src.rect[2..]);
            l.solid = None;
            l.text = None;
            self.bitmap = Some((dst, l, job));
            return Ok(());
        }
        if a.contains_key("COPY2") {
            only(&a, &["NO", "ID", "NO2", "ID2", "COPY2"])?;
            self.arg(&a, "COPY2", 1, 1)?;
            ensure!(
                src.text.is_none() && src.rotate_deg == 0.,
                "YST COPY2 requires a plain image layer"
            );
            l.asset = src.asset;
            l.solid = src.solid;
            l.rect[2..].copy_from_slice(&src.rect[2..]);
            l.text = None;
            return self.insert(dst, l);
        }
        if a.contains_key("TEXT") {
            only(&a, &["ID", "NO", "TEXT", "SETSTR"])?;
            self.arg(&a, "TEXT", 1, 1)?;
            ensure!(
                src.asset.is_none(),
                "YST CGACT TEXT over an image is not supported"
            );
            l.text = Some((
                self.string_expr(a.get("SETSTR").context("missing YST CGACT text")?)?,
                self.text.font.clone(),
                self.text.size,
            ));
            return self.insert(dst, l);
        }
        match (
            a.contains_key("SIZE") || a.contains_key("SIZE2"),
            a.contains_key("ROTATION"),
            a.contains_key("RECTPAINT2"),
        ) {
            (true, false, false) => {
                let mode = if a.contains_key("SIZE2") {
                    "SIZE2"
                } else {
                    "SIZE"
                };
                only(&a, &["NO", "NO2", "ID", "ID2", mode, "SX", "SY"])?;
                self.arg(&a, mode, 1, 1)?;
                l.asset = src.asset;
                l.rect[2] = self.arg(&a, "SX", 1, 8192)?;
                l.rect[3] = self.arg(&a, "SY", 1, 8192)?;
                l.rotate_deg = 0.;
                l.clip_rotation = false;
            }
            (false, true, false) => {
                only(&a, &["NO", "NO2", "ID", "ID2", "ROTATION", "SET"])?;
                ensure!(
                    self.arg(&a, "ROTATION", 1, 1)? == 1
                        && src.asset.is_some()
                        && (dst == id || src.rotate_deg == 0.),
                    "unsupported YST ROTATION mode or source"
                );
                l.asset = src.asset;
                l.rect[2..].copy_from_slice(&src.rect[2..]);
                l.rotate_deg = self
                    .n(a.get("SET").context("missing YST angle")?)?
                    .rem_euclid(360.);
                l.clip_rotation = true;
            }
            (false, false, true) => {
                only(&a, &["NO", "ID", "RECTPAINT2", "SET"])?;
                ensure!(
                    self.arg(&a, "RECTPAINT2", 1, 1)? == 1
                        && self.arg(&a, "SET", 0, 0)? == 0
                        && src.asset.is_none(),
                    "unsupported alpha fill on YST layer"
                );
                // Empty transparent surfaces have no drawable backing.
            }
            _ => bail!("unsupported YST CGACT mode"),
        }
        self.insert(dst, l)
    }
    fn arg(&self, args: &syn::Args, key: &str, min: i32, max: i32) -> Result<i32> {
        self.integer(
            args.get(key)
                .with_context(|| format!("missing YST argument {key}"))?,
            min,
            max,
        )
    }
    fn civil_field(t: CivilTime, index: i64) -> Result<i32> {
        // Selectors used by the original date/time tutorial. Other fields
        // require version-specific documentation; they are not invented.
        Ok(i32::from(match index {
            1 => t.month,
            2 => t.day,
            4 => t.hour,
            5 => t.minute,
            6 => t.second,
            _ => bail!("unsupported YST local time selector {index}"),
        }))
    }
    fn prepare_civil_text(&mut self, line: &str, host: &mut dyn HostServices) -> Result<bool> {
        // Only numeric interpolation asks this bounded YST profile to
        // consult local time. No retained timestamp can leak across lines.
        self.civil_sample = None;
        let needs_civil = line
            .split("_[")
            .skip(1)
            .filter_map(|part| part.split_once(']').map(|(expr, _)| expr))
            .any(|expr| {
                expr.as_bytes()
                    .windows(7)
                    .any(|w| w.eq_ignore_ascii_case(b"@_TIME("))
            });
        if !needs_civil {
            return Ok(true);
        }
        ensure!(
            self.current_id.is_none(),
            "YST host time in a background task"
        );
        if self.civil_request.is_none() {
            let q = host.begin_civil_time(self.id)?;
            ensure!(q.client() == self.id, "foreign YST civil query");
            self.civil_request = Some(q);
        }
        match self.civil_request.as_mut().unwrap().poll()? {
            CivilTimeState::Pending => Ok(false),
            CivilTimeState::Failed(msg) => bail!("YST host local time: {msg}"),
            CivilTimeState::Ready(t) => {
                ensure!(t.client == self.id, "foreign YST civil time");
                self.civil_request = None;
                self.civil_sample = Some(t);
                Ok(true)
            }
        }
    }
    fn say(&mut self, line: &str) -> Result<()> {
        if self.text.clear_next {
            self.text.content.clear();
            self.text.spans.clear();
            self.text.clear_next = false;
        }
        let before = if self.text.glyph_wait_ms > 0 {
            rendered_glyphs(&self.text.content)
        } else {
            0
        };
        let mut tail = line;
        let mut s = String::new();
        let mut inline_click = false;
        loop {
            let inline_font = tail
                .as_bytes()
                .windows(5)
                .position(|w| w.eq_ignore_ascii_case(b"FONT["));
            let next = tail
                .find(r"_[")
                .into_iter()
                .chain(tail.find('\\'))
                .chain(inline_font)
                .min();
            let Some(i) = next else {
                s.push_str(tail);
                break;
            };
            s.push_str(&tail[..i]);
            tail = &tail[i..];
            if inline_font == Some(i) {
                let (raw, after) = tail[5..]
                    .split_once(']')
                    .context("unclosed YST inline FONT")?;
                let args = syn::args(raw)?;
                // Colour-only inline states preserve the native line metrics.
                // Mixed faces/sizes need an explicit shared baseline policy.
                only(&args, &["COLOR"])?;
                let [_, r, g, b] = self.arg(&args, "COLOR", 0, 0xffffff)?.to_be_bytes();
                self.text.content.push_str(&s);
                self.append_span(&s)?;
                s.clear();
                self.text.color = [r, g, b, 255];
                tail = after;
            } else if let Some(after) = tail.strip_prefix(r"\r") {
                s.push('\n');
                tail = after;
            } else if let Some(after) = tail.strip_prefix(r"\c")
                && self.program.as_ref().is_some_and(|p| p.inline_click)
                && after
                    .bytes()
                    .next()
                    .is_none_or(|c| !c.is_ascii_alphabetic())
            {
                self.current.text_tail = Some(after.to_owned());
                inline_click = true;
                break;
            } else if let Some(after) = tail.strip_prefix("_[") {
                let (expr, after) = after
                    .split_once(']')
                    .context("unclosed YST numeric interpolation")?;
                if expr.trim_start().starts_with('$') {
                    s.push_str(&self.string_expr(expr)?);
                } else {
                    s.push_str(&self.n(expr)?.to_string());
                }
                tail = after;
            } else {
                bail!("unsupported YST inline text command {tail}");
            }
        }
        self.text.content.push_str(&s);
        self.text.source_text = self.text.content.clone();
        if !inline_click && self.text.auto_return {
            self.text.content.push('\n');
        }
        if !inline_click && self.text.auto_return {
            s.push('\n');
        }
        self.append_span(&s)?;
        ensure!(
            self.text.content.chars().count() <= 1024,
            "YST text page budget"
        );
        ensure!(
            self.layers.contains_key(&self.text.layer),
            "YST text target is missing"
        );
        self.dirty.insert(self.text.layer);
        let delay_ms = self.text.glyph_wait_ms;
        if delay_ms > 0 {
            ensure!(
                self.current_id.is_none(),
                "paced YST dialogue from a background task"
            );
            let count = rendered_glyphs(&self.text.content) - before;
            if count > 1 {
                self.text.reveal = Some(TextReveal {
                    started: self.now,
                    delay_ms,
                    before,
                    count,
                    visible: 1,
                    inline_click,
                });
                return Ok(());
            }
        }
        self.finish_text(inline_click);
        Ok(())
    }
    fn finish_text(&mut self, inline_click: bool) {
        if inline_click {
            self.current.click = true;
        } else if self.text.auto_click {
            self.current.click = true;
            self.text.clear_next = self.text.auto_page;
        } else {
            self.current.wait_us = Some(self.now.saturating_mul(1000).saturating_add(1));
        }
    }
    fn append_span(&mut self, s: &str) -> Result<()> {
        if let Some(last) = self.text.spans.last_mut().filter(|t| {
            t.font == self.text.font && t.size == self.text.size && t.color == self.text.color
        }) {
            last.content.push_str(s);
        } else if !s.is_empty() {
            ensure!(self.text.spans.len() < 16, "YST styled text budget");
            self.text.spans.push(TextSpan {
                font: self.text.font.clone(),
                size: self.text.size,
                color: self.text.color,
                content: s.into(),
            });
        }
        Ok(())
    }
    fn text_mode(&mut self, raw: &str) -> Result<()> {
        let a = syn::args(raw)?;
        if a.contains_key("NO") || a.contains_key("ID") {
            self.text.layer = self.layer_id(&a, "NO", "ID")?;
        }
        for (key, val) in a {
            match key.as_str() {
                "ID" | "NO" => {}
                "PAGE" => {
                    self.integer(&val, 1, 1)?;
                    self.text.content.clear();
                    self.text.source_text.clear();
                    self.text.spans.clear();
                    self.text.clear_next = false;
                    self.dirty.insert(self.text.layer);
                }
                "CLICK" => {
                    self.integer(&val, 1, 1)?;
                    self.current.click = true;
                }
                "RETURN" => {
                    self.integer(&val, 1, 1)?;
                    ensure!(
                        self.text.content.chars().count() < 1024,
                        "YST text page budget"
                    );
                    self.text.content.push('\n');
                    self.text.source_text = self.text.content.clone();
                    self.append_span("\n")?;
                    self.dirty.insert(self.text.layer);
                }
                "AUTOCLICK" => self.text.auto_click = self.integer(&val, 0, 1)? != 0,
                "AUTOPAGE" => self.text.auto_page = self.integer(&val, 0, 1)? != 0,
                "AUTORETURN" => self.text.auto_return = self.integer(&val, 0, 1)? != 0,
                "OUTPUTMODE" => {
                    self.integer(&val, 1, 1)?;
                }
                "WAIT" => self.text.glyph_wait_ms = self.integer(&val, 0, 1000)? as u64,
                _ => bail!("unsupported YST TEXT option {key}"),
            }
        }
        Ok(())
    }
    fn save_id(raw: &str) -> Result<VfsPath> {
        let id = syn::value(raw);
        ensure!(
            !id.is_empty()
                && id.len() <= 64
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'),
            "YST save id"
        );
        // Native-only schema, deliberately isolated from legacy .sd blobs.
        Ok(VfsPath::new(
            Mount::Save,
            &format!("crysirror-yst-numeric-v1-{}.json", id.to_ascii_lowercase()),
        )?)
    }
    fn save_values(
        storage: &dyn ClientStorage,
        path: &VfsPath,
    ) -> Result<Option<BTreeMap<u16, i32>>> {
        let Some(meta) = storage.metadata(Mount::Save, path.relative())? else {
            return Ok(None);
        };
        const MAX: u64 = 8192;
        ensure!(
            !meta.is_directory && meta.size.is_some_and(|n| (1..=MAX).contains(&n)),
            "YST native save size"
        );
        let reader = storage.open_read(path)?;
        let len = reader.len()?;
        ensure!((1..=MAX).contains(&len), "YST native save stream limit");
        let mut bytes = vec![0; len as usize];
        let mut offset = 0;
        while offset < bytes.len() {
            let n = reader.read_at(offset as u64, &mut bytes[offset..])?;
            ensure!(
                n > 0 && n <= bytes.len() - offset,
                "incomplete YST native save read"
            );
            offset += n;
        }
        let values: BTreeMap<u16, i32> = serde_json::from_slice(&bytes)?;
        ensure!(
            values.keys().all(|i| (1..=256).contains(i)),
            "invalid YST native save index"
        );
        Ok(Some(values))
    }
    fn process_save(&mut self, name: &str, raw: &str, host: &mut dyn HostServices) -> Result<()> {
        ensure!(
            self.current_id.is_none(),
            "YST native saves from a background task"
        );
        let a = syn::args(raw)?;
        let file = a.get("FILE").context("missing YST save path")?;
        let storage = host.storage(self.id)?;
        if name == "FILEINFO" {
            only(&a, &["FILE", "EXIST", "LET"])?;
            self.arg(&a, "EXIST", 1, 1)?;
            let id = syn::value(file)
                .strip_prefix("save/")
                .and_then(|v| v.strip_suffix(".sd"))
                .context("YST FILEINFO outside native save index")?;
            let path = Self::save_id(id)?;
            let exists = storage
                .metadata(Mount::Save, path.relative())?
                .is_some_and(|v| !v.is_directory);
            return self.write(
                Self::variable(a.get("LET").context("missing YST FILEINFO destination")?)?,
                f64::from(u8::from(exists)),
                None,
                false,
            );
        }
        only(
            &a,
            if name == "SAVE" {
                &["FILE", "DNO", "SET"]
            } else {
                &["FILE", "DNO", "LET"]
            },
        )?;
        let path = Self::save_id(file)?;
        let index = self.arg(&a, "DNO", 1, 256)? as u16;
        let mut values = Self::save_values(storage.as_ref(), &path)?.unwrap_or_default();
        if name == "SAVE" {
            let value = self.arg(&a, "SET", i32::MIN, i32::MAX)?;
            values.insert(index, value);
            self.save_write =
                Some(storage.begin_write_atomic(&path, serde_json::to_vec(&values)?.into())?);
            Ok(())
        } else {
            let value = values.get(&index).context("missing YST native save slot")?;
            self.write(
                Self::variable(a.get("LET").context("missing YST LOAD destination")?)?,
                f64::from(*value),
                None,
                false,
            )
        }
    }
    fn run(
        &mut self,
        host: &mut dyn HostServices,
        mut input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        self.now = host.now_ms();
        self.start_ms.get_or_insert(self.now);
        if self.halt {
            return Ok(VmYield::Halted);
        }
        let mut consumed = host.ui_input_owned(self.id).unwrap_or(false);
        if let Some(dialog) = &self.dialog {
            let Some(result) = dialog.poll(host, self.id)? else {
                return Ok(VmYield::WaitForInput);
            };
            let dialog = self.dialog.take().unwrap();
            if let Some(var) = dialog.destination {
                if let Some(id) = dialog.from_task {
                    let task = self.tasks.get_mut(&id).context("missing YST dialog task")?;
                    std::mem::swap(&mut self.current, task);
                    let res = self.write(var, f64::from(result), None, false);
                    let task = self.tasks.get_mut(&id).unwrap();
                    std::mem::swap(&mut self.current, task);
                    res?;
                } else {
                    self.write(var, f64::from(result), None, false)?;
                }
            }
            // A modal result consumed this input edge.
            input.buttons_pressed = 0;
            consumed = true;
        }
        let sources = match host.input_sources(self.id) {
            Ok(o) => Some(o.sources),
            Err(Error::Unsupported(_)) => None,
            Err(e) => return Err(e.into()),
        };
        self.controls.observe(
            input,
            sources.as_ref(),
            self.keyboard_enabled,
            self.controller_enabled,
            consumed,
        );
        if let Some(seed) = &mut self.seed {
            match seed.poll()? {
                SessionSeedState::Pending => return Ok(VmYield::BudgetExhausted),
                SessionSeedState::Ready(material) => {
                    ensure!(
                        material.client == self.id && material.words.len() == 2,
                        "wrong YST RNG seed"
                    );
                    self.random =
                        Some(u64::from(material.words[0]) | u64::from(material.words[1]) << 32);
                    self.seed = None;
                }
                SessionSeedState::Failed(msg) => bail!("YST RNG seed: {msg}"),
                SessionSeedState::Cancelled => bail!("YST RNG seed cancelled"),
            }
        }
        if let Some(save) = &mut self.save_write {
            match save.poll()? {
                StorageWriteState::Pending => return Ok(VmYield::BudgetExhausted),
                StorageWriteState::Ready => self.save_write = None,
                StorageWriteState::Failed(error) => bail!("YST native save: {error}"),
            }
        }
        let flash_playing = self.flash_tick(host).context("YST embedded Flash")?;
        if self.flash_pending() {
            return Ok(VmYield::BudgetExhausted);
        }
        self.menus.poll(host, self.id)?;
        if self.menu_code == 0 {
            self.menu_code = self.menus.next().unwrap_or(0);
        }
        if let Some((_, _, job)) = &mut self.bitmap {
            match job.poll()? {
                ImageProcessState::Pending => return Ok(VmYield::BudgetExhausted),
                ImageProcessState::Failed(error) => bail!("YST raster: {error}"),
                ImageProcessState::Ready(image) => {
                    let (id, mut layer, _) = self.bitmap.take().unwrap();
                    let result = host.publish_image_resource(self.id, id, image)?;
                    let path = result.path.relative().to_owned();
                    layer.asset = Some(path.clone());
                    self.owned_bitmaps.insert(path);
                    self.insert(id, layer)?;
                }
            }
        }
        let resuming_coverage = self.coverage.pending();
        if resuming_coverage {
            let Some((dest, alpha)) = self.coverage.poll()? else {
                return Ok(VmYield::BudgetExhausted);
            };
            self.write_value(&dest, f64::from(alpha))?;
        }
        if !resuming_coverage {
            self.pointer.sample(input, self.mouse_enabled);
        }
        let mut order = self
            .tasks
            .iter()
            .map(|(k, f)| (f.priority, Some(k.clone())))
            .collect::<Vec<_>>();
        order.push((100, None));
        order.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let share = budget.min(2048) / order.len() as u32;
        if share == 0 {
            return Ok(VmYield::BudgetExhausted);
        }
        let mut next = VmYield::WaitForInput;
        for (_, id) in order {
            let result = if let Some(id) = id {
                let Some(task) = self.tasks.remove(&id) else {
                    continue;
                };
                self.suspended_system = Some(std::mem::replace(&mut self.current, task));
                self.current_id = Some(id.clone());
                let result = self.run_fiber(host, InputFrame::default(), share);
                let task =
                    std::mem::replace(&mut self.current, self.suspended_system.take().unwrap());
                self.current_id = None;
                if !task.done {
                    self.tasks.insert(id, task);
                }
                result?
            } else {
                self.run_fiber(host, input, share)?
            };
            next = match (next, result) {
                (VmYield::BudgetExhausted, _) | (_, VmYield::BudgetExhausted) => {
                    VmYield::BudgetExhausted
                }
                (VmYield::WaitUntil(a), VmYield::WaitUntil(b)) => VmYield::WaitUntil(a.min(b)),
                (VmYield::WaitUntil(a), _) | (_, VmYield::WaitUntil(a)) => VmYield::WaitUntil(a),
                _ => VmYield::WaitForInput,
            };
            if self.halt
                || self.dialog.is_some()
                || self.coverage.pending()
                || self.bitmap.is_some()
                || self.seed.is_some()
                || self.civil_request.is_some()
                || self.save_write.is_some()
                || self.flash_pending()
            {
                break;
            }
        }
        self.publish(host)?;
        Ok(if self.halt {
            VmYield::Halted
        } else if self.dialog.is_some() {
            VmYield::WaitForInput
        } else if std::iter::once(&self.current)
            .chain(self.tasks.values())
            .any(|f| !f.click && f.wait_us.is_none())
        {
            // A task created during this pass was not in its priority list.
            // A position write can also wake a fiber that already ran.
            VmYield::BudgetExhausted
        } else if flash_playing {
            let wake = self.now.saturating_add(1);
            match next {
                VmYield::WaitUntil(at) => VmYield::WaitUntil(wake.min(at)),
                _ => VmYield::WaitUntil(wake),
            }
        } else {
            next
        })
    }
    fn run_fiber(
        &mut self,
        host: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        if self.current_id.is_none() {
            if let Some(mut reveal) = self.text.reveal {
                let skip = self.keyboard_enabled
                    && (input.buttons_pressed | input.buttons_down) & buttons::CTRL != 0;
                let visible = reveal.at(self.now, skip);
                if visible != reveal.visible {
                    reveal.visible = visible;
                    self.dirty.insert(self.text.layer);
                }
                if visible < reveal.count {
                    self.text.reveal = Some(reveal);
                    return Ok(VmYield::BudgetExhausted);
                }
                self.text.reveal = None;
                self.finish_text(reveal.inline_click);
                return Ok(if self.current.click {
                    VmYield::WaitForInput
                } else {
                    VmYield::WaitUntil(self.now.saturating_add(1))
                });
            }
        }
        if self.current.click {
            if input.buttons_pressed & self.input == 0 {
                return Ok(VmYield::WaitForInput);
            }
            self.current.click = false;
            self.current.wait_cursor_us = None;
        }
        if let Some(at) = self.current.wait_us {
            if self.now.saturating_mul(1000) < at {
                return Ok(VmYield::WaitUntil(at.div_ceil(1000)));
            }
            self.current.wait_us = None;
            self.current.wait_cursor_us = Some(at);
        }
        if self.current_id.is_none() && self.controls_next {
            self.controls.advance();
            self.controls_next = false;
        }
        if let Some(tail) = self.current.text_tail.take() {
            if !self
                .prepare_civil_text(&tail, host)
                .with_context(|| format!("YST {}:{}", self.current.last, self.current.line))?
            {
                self.current.text_tail = Some(tail);
                return Ok(VmYield::BudgetExhausted);
            }
            self.say(&tail)
                .with_context(|| format!("YST {}:{}", self.current.last, self.current.line))?;
            self.civil_sample = None;
            if self.text.reveal.is_some() {
                return Ok(VmYield::BudgetExhausted);
            }
            if self.current.click {
                return Ok(VmYield::WaitForInput);
            }
            if let Some(at) = self.current.wait_us {
                return Ok(VmYield::WaitUntil(at.div_ceil(1000)));
            }
        }
        for _ in 0..budget.min(2048) {
            let p = self.program.as_ref().unwrap();
            let global = self.current_id.is_none() && self.init < p.globals.len();
            let at = self.current.pc;
            let line = if global {
                let line = p.globals[self.init].clone();
                self.init += 1;
                line
            } else {
                let line = p
                    .code
                    .get(at)
                    .context("YST reached script end without END")?
                    .clone();
                self.current.pc += 1;
                line
            };
            self.current.last = line.path;
            self.current.line = line.number;
            if let Op::Text(text) = &line.op {
                if !self
                    .prepare_civil_text(text, host)
                    .with_context(|| format!("YST {}:{}", self.current.last, self.current.line))?
                {
                    self.current.pc = at;
                    return Ok(VmYield::BudgetExhausted);
                }
            }
            self.execute(host, at, global, line.op)
                .with_context(|| format!("YST {}:{}", self.current.last, self.current.line))?;
            self.civil_sample = None;
            if self.coverage.pending()
                || self.bitmap.is_some()
                || self.seed.is_some()
                || self.text.reveal.is_some()
                || self.save_write.is_some()
                || self.flash_pending()
            {
                return Ok(VmYield::BudgetExhausted);
            }
            if self.halt || self.current.done {
                return Ok(VmYield::Halted);
            }
            if self.dialog.is_some() {
                return Ok(VmYield::WaitForInput);
            }
            if self.current.click {
                return Ok(VmYield::WaitForInput);
            }
            if let Some(at) = self.current.wait_us {
                return Ok(VmYield::WaitUntil(at.div_ceil(1000)));
            }
        }
        Ok(VmYield::BudgetExhausted)
    }
    /// A label operand: a literal name, or in compiled programs a string
    /// expression such as `$S + ".OVER"`.
    fn label_target(&self, raw: &str) -> Result<String> {
        let p = self.program.as_ref().context("YST label before program load")?;
        let name = if p.compiled && raw.contains(['$', '"']) && raw.contains('+')
            || p.compiled && raw.starts_with('$')
        {
            self.string_expr(raw)?
        } else {
            syn::value(raw).to_owned()
        };
        Ok(p.label_key(name.trim_start_matches('#')))
    }
    fn task_id(&self, a: &syn::Args) -> Result<Option<TaskId>> {
        Ok(match (a.get("ID"), a.get("NO")) {
            (Some(name), None) => {
                let id = syn::value(name).to_ascii_uppercase();
                ensure!(
                    !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control),
                    "invalid YST task ID"
                );
                (id != "SYSTEM").then_some(TaskId::Name(id))
            }
            (None, Some(v)) => {
                let no = self.integer(v, 0, 16_777_215)?;
                (no != 0).then_some(TaskId::Number(no))
            }
            (None, None) => self.current_id.clone(),
            (Some(_), Some(_)) => bail!("YST task accepts one of ID or NO"),
        })
    }
    fn task(&self, id: &Option<TaskId>) -> Result<&Fiber> {
        if id == &self.current_id {
            return Ok(&self.current);
        }
        match id {
            Some(id) => self.tasks.get(id),
            None => self.suspended_system.as_ref(),
        }
        .context("missing YST position target task")
    }
    fn task_mut(&mut self, id: &Option<TaskId>) -> Result<&mut Fiber> {
        if id == &self.current_id {
            return Ok(&mut self.current);
        }
        match id {
            Some(id) => self.tasks.get_mut(id),
            None => self.suspended_system.as_mut(),
        }
        .context("missing YST position target task")
    }
    fn task_info(&mut self, raw: &str) -> Result<()> {
        let a = syn::args(raw)?;
        only(&a, &["ID", "NO", "SCRIPTPOS", "LET"])?;
        self.arg(&a, "SCRIPTPOS", 1, 1)?;
        let task = self.task(&self.task_id(&a)?)?;
        // pc has advanced past TASKINFO already: restoring it must resume
        // at the next operation, not repeatedly execute the position query.
        let position = ScriptPosition {
            pc: task.pc,
            repeats: task.repeats.clone(),
            calls: task.calls.clone(),
        };
        self.put_string_value(
            a.get("LET").context("missing YST TASKINFO output")?,
            ScriptString::Position(position),
            false,
            false,
        )
    }
    fn start_task(&mut self, raw: &str) -> Result<()> {
        let a = syn::args(raw)?;
        let id = self.task_id(&a)?;
        if let Some(var) = a.get("SCRIPTPOS") {
            only(&a, &["ID", "NO", "SCRIPTPOS"])?;
            let ScriptString::Position(pos) = self.read_string(&Self::string_name(var)?)? else {
                bail!("YST SCRIPTPOS needs saved position data");
            };
            let pos = pos.clone();
            let target = self.task_mut(&id)?;
            target.pc = pos.pc;
            target.repeats = pos.repeats;
            target.calls = pos.calls;
            target.click = false;
            target.text_tail = None;
            target.wait_us = None;
            target.wait_cursor_us = None;
            return Ok(());
        }
        only(&a, &["ID", "NO", "#", "Z"])?;
        let id = id.context("cannot create the YST SYSTEM task")?;
        ensure!(
            self.tasks.len() + usize::from(self.current_id.is_some()) < 16
                && self.current_id.as_ref() != Some(&id)
                && !self.tasks.contains_key(&id),
            "YST task admission denied"
        );
        let label = self.label_target(a.get("#").context("missing YST task label")?)?;
        let pc = *self
            .program
            .as_ref()
            .unwrap()
            .labels
            .get(&label)
            .with_context(|| format!("missing YST task label {label}"))?;
        let priority = a
            .get("Z")
            .map(|n| self.integer(n, -10000, 10000))
            .transpose()?
            .unwrap_or(1);
        self.tasks.insert(
            id,
            Fiber {
                pc,
                priority,
                ..Default::default()
            },
        );
        Ok(())
    }
    fn menu(&mut self, raw: &str) -> Result<()> {
        let a = syn::args(raw)?;
        only(&a, &["ID", "NAME", "E", "A", "Z", "CODE", "CHECK"])?;
        let get = |key: &str, default: i32, min: i32, max: i32| -> Result<i32> {
            a.get(key)
                .map(|v| self.integer(v, min, max))
                .transpose()
                .map(|v| v.unwrap_or(default))
        };
        let d = MenuDecl {
            id: syn::value(a.get("ID").context("missing YST MENU id")?).into(),
            label: self.string_expr(a.get("NAME").context("missing YST MENU name")?)?,
            enabled: get("A", 256, 0, 256)? != 0,
            visible: get("E", 1, 0, 1)? != 0,
            checked: get("CHECK", 0, 0, 1)? != 0,
            order: get("Z", 0, -10000, 10000)?,
            code: a
                .get("CODE")
                .map(|v| self.integer(v, 1, i32::MAX))
                .transpose()?,
        };
        self.menus.define(d)
    }
    fn dialog(&mut self, raw: &str, host: &mut dyn HostServices) -> Result<()> {
        let a = syn::args(raw)?;
        only(&a, &["STR", "CAPTION", "YESNO", "LET", "DEFBUTTON"])?;
        let message = self.string_expr(a.get("STR").context("missing YST dialog text")?)?;
        let caption = a
            .get("CAPTION")
            .map(|s| self.string_expr(s))
            .transpose()?
            .unwrap_or_default();
        let yes_no = a
            .get("YESNO")
            .map(|v| self.integer(v, 0, 1))
            .transpose()?
            .unwrap_or(0)
            != 0;
        let default = a
            .get("DEFBUTTON")
            .map(|v| self.integer(v, 1, if yes_no { 2 } else { 1 }))
            .transpose()?
            .unwrap_or(1) as u32;
        let destination = a.get("LET").map(|v| Self::variable(v)).transpose()?;
        let dialog = Dialog {
            from_task: self.current_id.clone(),
            destination,
            yes_no,
        };
        ensure!(self.dialog.is_none(), "YST dialog already open");
        dialog.open(host, self.id, &caption, &message, &self.text.font, default)?;
        self.dialog = Some(dialog);
        Ok(())
    }

    fn select_else(&self, at: usize) -> Result<usize> {
        let p = self.program.as_ref().unwrap();
        let mut test = p.branch_next[&at];
        loop {
            let Op::Native(name, cond) = &p.code[test].op else {
                bail!("YST invalid branch boundary");
            };
            if name == "IFEND" || cond.is_empty() || self.n(cond)? != 0. {
                return Ok(test + 1);
            }
            test = p.branch_next[&test];
        }
    }
    fn random_word(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut mixed = *state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d049bb133111eb);
        mixed ^ (mixed >> 31)
    }
    fn math(&mut self, host: &mut dyn HostServices, raw: &str, at: usize) -> Result<()> {
        const OPS: [&str; 4] = ["SIN", "COS", "ATAN2", "RND"];
        let a = syn::args(raw)?;
        only(&a, &["SIN", "COS", "ATAN2", "RND", "LET", "SET", "SET2"])?;
        let mut selected = OPS.into_iter().filter(|key| a.contains_key(*key));
        let op = selected.next().context("missing YST MATH operation")?;
        ensure!(selected.next().is_none(), "multiple YST MATH operations");
        self.arg(&a, op, 1, 1)?;
        let out = a.get("LET").context("missing YST MATH destination")?;
        let first = a.get("SET").context("missing YST MATH value")?;
        let second = a.get("SET2");
        let value = match op {
            "SIN" | "COS" => {
                ensure!(second.is_none(), "unexpected YST trigonometric argument");
                let angle = self.n(first)?;
                if op == "SIN" {
                    angle.sin()
                } else {
                    angle.cos()
                }
            }
            "ATAN2" => self
                .n(first)?
                .atan2(self.n(second.context("missing YST ATAN2 denominator")?)?),
            "RND" => {
                let low = i64::from(self.integer(first, i32::MIN, i32::MAX)?);
                let high = i64::from(self.integer(
                    second.context("missing YST RND high bound")?,
                    i32::MIN,
                    i32::MAX,
                )?);
                ensure!(high >= low, "inverted YST random range");
                let Some(state) = self.random.as_mut() else {
                    self.seed =
                        Some(host.begin_session_seed(self.id, SessionSeedSource::Os { words: 2 })?);
                    self.current.pc = at;
                    return Ok(());
                };
                let span = (high - low + 1) as u64;
                let threshold = span.wrapping_neg() % span;
                let mut word = None;
                // Session-local game stream, not a Windows RNG equivalence claim.
                for _ in 0..16 {
                    let mixed = Self::random_word(state);
                    if mixed >= threshold {
                        word = Some(mixed);
                        break;
                    }
                }
                (low + (word.context("YST RNG sampling budget")? % span) as i64) as f64
            }
            _ => unreachable!(),
        };
        self.write_value(out, value)
    }

    fn execute(
        &mut self,
        host: &mut dyn HostServices,
        at: usize,
        global: bool,
        op: Op,
    ) -> Result<()> {
        match op {
            Op::Label => {}
            Op::Assign(s) => {
                if s.starts_with('$') {
                    self.assign_string(&s, false, false)?;
                } else {
                    self.assign(&s, None, false)?;
                }
            }
            Op::Text(s) => self.say(&s)?,
            Op::ErisReturn(label) => {
                ensure!(
                    !global && self.current_id.is_none() && self.tasks.is_empty(),
                    "unsupported ERIS return context"
                );
                self.embedded
                    .as_mut()
                    .context("ERIS.ON outside an ERIS handoff")?
                    .returned = Some(label);
                self.halt = true;
            }
            Op::SourceEnd => {
                ensure!(
                    self.monitor_window
                        && self.current_id.is_none()
                        && self.current.calls.is_empty()
                        && self.current.repeats.is_empty(),
                    "YST unterminated structured source"
                );
                self.halt = true;
            }

            Op::Native(name, raw) => {
                if global {
                    ensure!(
                        matches!(name.as_str(), "G_INT" | "G_FLT" | "G_STR"),
                        "unsupported YST global declaration {name}"
                    );
                }
                match name.as_str() {
                    "FLASH" | "FLASHINFO" | "FLASHEND" => self.flash_command(&name, &raw, host)?,
                    "CG" => self.canvas_layer(&raw, host)?,
                    "CGACT" => self.canvas_edit(&raw, host, at)?,
                    "CGINFO" | "CGCOLOR" => {
                        ensure!(
                            self.current_id.is_none(),
                            "YST {name} in a background task is not supported"
                        );
                        self.canvas_info(syn::args(&raw)?, name == "CGCOLOR", host)?;
                    }
                    "CGEND" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["ID", "NO"])?;
                        let id = self.layer_id(&a, "NO", "ID")?;
                        self.layers.remove(&id);
                        self.dirty.insert(id);
                        self.dirty
                            .extend(self.layers.iter().filter_map(|(other, layer)| {
                                (layer.transition.rule == Some(id)).then_some(*other)
                            }));
                    }
                    "FILEINFO" | "SAVE" | "LOAD" => self.process_save(&name, &raw, host)?,
                    "TEXT" => self.text_mode(&raw)?,
                    "FONT" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["SIZE", "NAME", "COLOR"])?;
                        if a.contains_key("COLOR") {
                            let [_, r, g, b] = self.arg(&a, "COLOR", 0, 0xffffff)?.to_be_bytes();
                            self.text.color = [r, g, b, 255];
                        }
                        if a.contains_key("SIZE") {
                            self.text.size = self.arg(&a, "SIZE", 1, 128)?;
                        }
                        if let Some(name) = a.get("NAME") {
                            let name = syn::value(name);
                            ensure!(
                                !name.is_empty()
                                    && name.len() <= 128
                                    && !name.chars().any(char::is_control),
                                "YST font name"
                            );
                            // Original FONT NAME leaves the current face alone
                            // if that family is not installed.
                            if let Some(alias) = host.font_library(self.id)?.resolve_alias(name)? {
                                self.text.font = alias;
                            }
                        }
                    }
                    // ysv.ybn already declared a compiled project's globals.
                    "G_INT" | "G_FLT" | "G_STR"
                        if !global && self.program.as_ref().is_some_and(|p| p.compiled) => {}
                    "INT" | "G_INT" => self.assign(&raw, Some(false), global)?,
                    "FLT" | "G_FLT" => self.assign(&raw, Some(true), global)?,
                    "STR" | "G_STR" => self.assign_string(&raw, true, global)?,
                    "LET" => {
                        if raw.starts_with('$') {
                            self.assign_string(&raw, false, false)?;
                        } else {
                            self.assign(&raw, None, false)?;
                        }
                    }
                    "VARINFO" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["LENGTH", "SET", "LET"])?;
                        self.arg(&a, "LENGTH", 1, 1)?;
                        let n = self
                            .string_expr(a.get("SET").context("missing YST VARINFO string")?)?
                            .chars()
                            .count();
                        self.write(
                            Self::variable(a.get("LET").context("missing YST VARINFO output")?)?,
                            n as f64,
                            None,
                            false,
                        )?;
                    }
                    "VARACT" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["TYPE", "SET", "LET"])?;
                        self.arg(&a, "TYPE", 1, 1)?;
                        let text = self
                            .n(a.get("SET").context("missing YST VARACT numeric source")?)?
                            .to_string();
                        self.put_string(
                            a.get("LET").context("missing YST VARACT output")?,
                            text,
                            false,
                            false,
                        )?;
                    }
                    "TEXTINFO" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["CX", "CY", "LET"])?;
                        let axis = match (a.contains_key("CX"), a.contains_key("CY")) {
                            (true, false) => {
                                self.arg(&a, "CX", 1, 1)?;
                                0
                            }
                            (false, true) => {
                                self.arg(&a, "CY", 1, 1)?;
                                1
                            }
                            _ => bail!("unsupported YST TEXTINFO mode"),
                        };
                        // Compute the cursor only when the script asks for
                        // it. Use the same scoped face and advances as the
                        // shared simple text painter, before auto-return.
                        let page = &self.text.source_text;
                        let line = page.rsplit('\n').next().unwrap_or_default();
                        let metrics = host.text_measurement(self.id)?.measure_simple(
                            &self.text.font,
                            self.text.size as f32,
                            line,
                        )?;
                        let value = if axis == 0 {
                            metrics.advance
                        } else {
                            metrics.line_height
                                * page.bytes().filter(|c| *c == b'\n').count() as f32
                        };
                        self.write(
                            Self::variable(a.get("LET").context("missing YST TEXTINFO output")?)?,
                            f64::from(value.round()),
                            None,
                            false,
                        )?;
                    }
                    "TASK" => self.start_task(&raw)?,
                    "TASKINFO" => self.task_info(&raw)?,
                    "MENU" => self.menu(&raw)?,
                    "WINDOW" => {
                        let a = syn::args(&raw)?;
                        if self.monitor_window && a.contains_key("Z") {
                            only(&a, &["NO", "Z"])?;
                            self.arg(&a, "NO", 0, 0)?;
                            host.request_game_window_topmost(
                                self.id,
                                self.arg(&a, "Z", 0, 1)? == 1,
                            )?;
                            return Ok(());
                        }
                        if self.monitor_window && a.contains_key("CLOSEMODE") {
                            only(&a, &["NO", "CLOSEMODE"])?;
                            self.arg(&a, "NO", 0, 0)?;
                            self.arg(&a, "CLOSEMODE", 2, 2)?;
                            self.monitor_immediate_close = true;
                            // This standalone VM does not claim platform close
                            // requests: the existing native owner closes without
                            // creating a game-confirmation prompt.
                            return Ok(());
                        }
                        only(&a, &["NO", "MENUID"])?;
                        self.arg(&a, "NO", 0, 0)?;
                        ensure!(
                            syn::value(a.get("MENUID").context("missing YST MENUID")?) == ":/M0",
                            "unsupported YST menu bank"
                        );
                        self.menus
                            .show(host, self.id, self.config.canvas, &self.text.font)?;
                    }
                    "WINDOWINFO" => {
                        ensure!(
                            self.monitor_window,
                            "YST WINDOWINFO requires a native monitor profile"
                        );
                        let a = syn::args(&raw)?;
                        only(&a, &["NO", "SX", "SY", "LET"])?;
                        self.arg(&a, "NO", 0, 0)?;
                        let edge = match (a.contains_key("SX"), a.contains_key("SY")) {
                            (true, false) => {
                                self.arg(&a, "SX", 1, 1)?;
                                0
                            }
                            (false, true) => {
                                self.arg(&a, "SY", 1, 1)?;
                                1
                            }
                            _ => bail!("unsupported YST window geometry request"),
                        };
                        self.write(
                            Self::variable(a.get("LET").context("missing YST WINDOWINFO output")?)?,
                            f64::from(self.config.canvas[edge]),
                            None,
                            false,
                        )?;
                    }
                    "IF" => {
                        if self.n(&raw)? == 0. {
                            self.current.pc = self.select_else(at)?;
                        }
                    }
                    "ELSE" => self.current.pc = self.program.as_ref().unwrap().pairs[&at],
                    "IFEND" => ensure!(raw.is_empty(), "unexpected YST IFEND arguments"),
                    "IFCONTINUE" => {
                        ensure!(raw.is_empty(), "unsupported YST IFCONTINUE operands");
                        self.current.pc = self.program.as_ref().unwrap().if_continue[&at];
                    }
                    "GO" | "GOSUB" => {
                        let a = syn::args(&raw)?;
                        if name == "GO" {
                            only(&a, &["#"])?;
                        }
                        let target = self.label_target(a.get("#").context("missing YST label")?)?;
                        let pc = *self
                            .program
                            .as_ref()
                            .unwrap()
                            .labels
                            .get(&target)
                            .with_context(|| format!("unknown YST label {target}"))?;
                        if name == "GOSUB" {
                            ensure!(self.current.calls.len() < 32, "YST call nesting");
                            let mut frame = CallFrame {
                                return_pc: self.current.pc,
                                ..Default::default()
                            };
                            for (key, arg) in a.iter().filter(|(k, _)| k.as_str() != "#") {
                                let (kind, suffix) = key
                                    .split_at_checked(4)
                                    .context("unsupported YST GOSUB argument")?;
                                let slot = if suffix.is_empty() {
                                    0
                                } else {
                                    suffix
                                        .parse::<usize>()?
                                        .checked_sub(1)
                                        .context("YST GOSUB slot")?
                                };
                                ensure!(slot < 8, "YST GOSUB slot");
                                match kind {
                                    "PINT" => frame.ints[slot] = self.n(arg)?.trunc(),
                                    "PSTR" => frame.strings[slot] = self.string_expr(arg)?,
                                    _ => bail!("unsupported YST GOSUB argument {key}"),
                                }
                            }
                            self.current.calls.push(frame);
                        } else {
                            while self.current.repeats.last().is_some_and(|r| {
                                r.call_depth == self.current.calls.len()
                                    && (pc < r.start || pc > r.end)
                            }) {
                                self.current.repeats.pop();
                            }
                        }
                        self.current.pc = pc;
                    }
                    "RETURN" => {
                        let a = syn::args(&raw)?;
                        let mut returned = [const { None }; 8];
                        let mut returned_int = [None; 8];
                        for (key, value) in &a {
                            let (slot, string) = key
                                .strip_prefix("RSTR")
                                .map(|v| (v, true))
                                .or_else(|| key.strip_prefix("RINT").map(|v| (v, false)))
                                .context("unsupported YST RETURN value")?;
                            let slot = if slot.is_empty() {
                                1
                            } else {
                                slot.parse::<usize>()?
                            };
                            ensure!((1..=8).contains(&slot), "unsupported YST result slot");
                            let index = slot - 1;
                            if string {
                                ensure!(
                                    returned[index].is_none(),
                                    "duplicate YST string result slot"
                                );
                                returned[index] = Some(self.string_expr(value)?);
                            } else {
                                ensure!(
                                    returned_int[index].is_none(),
                                    "duplicate YST numeric result slot"
                                );
                                returned_int[index] =
                                    Some(self.integer(value, i32::MIN, i32::MAX)?);
                            }
                        }
                        if let Some(frame) = self.current.calls.pop() {
                            self.current.returns = returned;
                            self.current.return_ints = returned_int;
                            self.current
                                .repeats
                                .retain(|r| r.call_depth <= self.current.calls.len());
                            self.current.pc = frame.return_pc;
                        } else if self.current_id.is_some() && a.is_empty() {
                            self.current.done = true;
                        } else {
                            bail!("YST RETURN outside GOSUB");
                        }
                    }
                    "LOOP" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["SET"])?;
                        let end = self.program.as_ref().unwrap().loop_end[&at];
                        let count = a
                            .get("SET")
                            .map(|n| self.integer(n, -1, 65_535))
                            .transpose()?
                            .filter(|n| *n >= 0)
                            .map(|n| n as u32);
                        if count == Some(0) {
                            self.current.pc = end + 1;
                        } else {
                            ensure!(self.current.repeats.len() < 16, "YST loop nesting");
                            self.current.repeats.push(Repeat {
                                start: at,
                                end,
                                call_depth: self.current.calls.len(),
                                counter: 1,
                                count,
                            });
                        }
                    }
                    "LOOPEND" => {
                        let r = self
                            .current
                            .repeats
                            .last_mut()
                            .context("YST LOOPEND outside active loop")?;
                        ensure!(r.end == at && raw.is_empty(), "invalid YST LOOPEND");
                        if r.count == Some(r.counter) {
                            self.current.repeats.pop();
                        } else {
                            r.counter = r
                                .counter
                                .checked_add(1)
                                .context("YST loop counter overflow")?;
                            self.current.pc = r.start + 1;
                        }
                    }
                    "LOOPCONTINUE" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["LV"])?;
                        let n = a
                            .get("LV")
                            .map(|n| self.integer(n, 1, 64))
                            .transpose()?
                            .unwrap_or(1) as usize;
                        ensure!(
                            self.current.repeats.len() >= n,
                            "YST LOOPCONTINUE outside active loop"
                        );
                        let keep = self.current.repeats.len() - n + 1;
                        ensure!(
                            self.current.repeats[keep - 1].call_depth == self.current.calls.len(),
                            "YST LOOPCONTINUE crosses a GOSUB boundary"
                        );
                        self.current.repeats.truncate(keep);
                        // The LOOPEND itself counts the iteration.
                        self.current.pc = self.current.repeats[keep - 1].end;
                    }
                    "IFBREAK" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["LV"])?;
                        let n = a
                            .get("LV")
                            .map(|n| self.integer(n, 1, 64))
                            .transpose()?
                            .unwrap_or(1) as usize;
                        let end = self.program.as_ref().unwrap().if_break.get(&at)
                            .and_then(|levels| levels.get(n - 1))
                            .copied()
                            .context("YST IFBREAK level outside enclosing IF blocks")?;
                        self.current.pc = end + 1;
                    }
                    // Compiled projects declare global, static and folder
                    // variables in ysv.ybn; the 0.495 engine runs these, and
                    // the debug/label/text-prefix stubs, as no-ops.
                    "S_INT" | "S_FLT" | "S_STR" | "F_INT" | "F_FLT" | "F_STR" | "G_INT2"
                    | "G_INT3" | "G_INT4" | "G_FLT2" | "G_FLT3" | "G_FLT4" | "G_STR2"
                    | "G_STR3" | "G_STR4" | "IFBLEND" | "DEBUGLIST" | "PREP" | "LABEL"
                    | "RETURNBREAK"
                        if self.program.as_ref().is_some_and(|p| p.compiled) => {}
                    "ERROR" => {
                        // Per-command error-report switches; reporting is
                        // CrySirror's, so only their names are validated.
                        let a = syn::args(&raw)?;
                        ensure!(
                            a.keys().all(|k| k.starts_with("COM_") || k == "MODE"),
                            "unsupported YST ERROR selector"
                        );
                    }
                    "LABELINFO" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["#", "EXIST", "LET"])?;
                        ensure!(a.get("EXIST").is_some_and(|v| v == "1"), "unsupported YST LABELINFO selector");
                        let label = self.label_target(a.get("#").context("missing YST LABELINFO label")?)?;
                        let exists = self.program.as_ref().unwrap().labels.contains_key(&label);
                        self.write_value(a.get("LET").context("missing YST LABELINFO LET")?, f64::from(u8::from(exists)))?;
                    }
                    "LOOPBREAK" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["LV"])?;
                        let n = a
                            .get("LV")
                            .map(|n| self.integer(n, 1, 16))
                            .transpose()?
                            .unwrap_or(1) as usize;
                        ensure!(
                            self.current.repeats.len() >= n,
                            "YST LOOPBREAK outside active loop"
                        );
                        let len = self.current.repeats.len() - n;
                        ensure!(
                            self.current.repeats[len].call_depth == self.current.calls.len(),
                            "YST LOOPBREAK crosses a GOSUB boundary"
                        );
                        self.current.pc = self.current.repeats[len].end + 1;
                        self.current.repeats.truncate(len);
                    }
                    "MATH" => self.math(host, &raw, at)?,
                    "WAIT" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["FRAME"])?;
                        let n = self.arg(&a, "FRAME", 0, i32::MAX)? as u64;
                        if n > 0 {
                            if self.current_id.is_none() {
                                self.controls_next = true;
                            }
                            let now = self.now.saturating_mul(1000);
                            // Carry sub-tick phase across consecutive WAITs
                            // instead of rounding every 60 Hz frame to 17 ms.
                            let base = self
                                .current
                                .wait_cursor_us
                                .filter(|p| now.saturating_sub(*p) <= 100_000)
                                .unwrap_or(now);
                            self.current.wait_us = Some(
                                base.saturating_add((n * 1_000_000).div_ceil(u64::from(self.fps))),
                            );
                        }
                    }
                    "FPS" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["SET", "SKIP"])?;
                        self.fps = self.arg(&a, "SET", 1, 1000)? as u32;
                        self.current.wait_cursor_us = None;
                        if let Some(s) = a.get("SKIP") {
                            self.integer(s, 0, 1)?;
                        }
                    }
                    "MOUSE" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["MODE", "TIME"])?;
                        let mode = self.arg(&a, "MODE", 0, 2)?;
                        host.submit_engine(
                            self.id,
                            1,
                            &serde_json::to_vec(&json!({
                                "ui": [{"op":"set_cursor_visible", "visible": mode != 0}],
                            }))?,
                        )?;
                        if let Some(t) = a.get("TIME") {
                            self.integer(t, 0, 60_000)?;
                        }
                    }
                    "INPUT" => {
                        let a = syn::args(&raw)?;
                        only(&a, &["PAD", "MOUSE", "KEY"])?;
                        self.input = 0;
                        self.mouse_enabled = self.arg(&a, "MOUSE", 0, 1)? != 0;
                        if self.mouse_enabled {
                            self.input |= buttons::MOUSE_LEFT;
                        }
                        self.keyboard_enabled = self.arg(&a, "KEY", 0, 1)? != 0;
                        if self.keyboard_enabled {
                            self.input |= buttons::ENTER | buttons::SPACE;
                        }
                        self.controller_enabled = self.arg(&a, "PAD", 0, 1)? != 0;
                    }
                    "DIALOG" => self.dialog(&raw, host)?,
                    "END" => {
                        ensure!(raw.is_empty(), "unexpected YST END arguments");
                        self.halt = true;
                    }
                    _ => bail!("unsupported standalone YST command {name}"),
                }
            }
        }
        Ok(())
    }
}

fn only(fields: &syn::Args, valid: &[&str]) -> Result<()> {
    if let Some(k) = fields.keys().find(|k| !valid.contains(&k.as_str())) {
        bail!("unsupported YST argument {k}");
    }
    Ok(())
}
const ADVANCE: u64 = buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE;

fn error(e: anyhow::Error) -> Error {
    Error::Io(format!("{e:#}"))
}

impl VmAdapter for Runtime {
    fn engine_id(&self) -> &'static str {
        YST_ENGINE_ID
    }
    fn snapshot_schema(&self) -> u32 {
        1
    }
    fn native_monitor_boot_requested(&self) -> bool {
        self.config.canvas == [0, 0] || self.monitor_window
    }
    fn preparation_pending(&self) -> bool {
        self.program.is_none()
    }
    fn step(
        &mut self,
        h: &mut dyn HostServices,
        i: InputFrame,
        b: u32,
    ) -> crysirror_core::Result<VmYield> {
        if self.program.is_none() {
            self.boot(h).map_err(error)?;
            return Ok(VmYield::BudgetExhausted);
        }
        if self.config.canvas == [0, 0] {
            self.config.canvas = h.request_monitor_sized_canvas(self.id)?;
            self.monitor_window = true;
            // Request commits at the runtime frame boundary, before any script
            // consumes logical geometry or renders the first frame.
            return Ok(VmYield::BudgetExhausted);
        }
        self.run(h, i, b).map_err(error)
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        Err(Error::Unsupported("standalone YST snapshot"))
    }
    fn restore(&mut self, _: &[u8]) -> crysirror_core::Result<()> {
        Err(Error::Unsupported("standalone YST restore"))
    }
    fn diagnostics(&self) -> Vec<u8> {
        let visible = self.text.reveal.map_or(self.text.content.len(), |r| {
            glyph_prefix(&self.text.content, &mut (r.before + r.visible))
        });
        #[cfg(not(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32")))]
        let flash = self.flash.as_ref().map(|film| json!({"rect":film.rect,"current":film.player.position.frame,
            "total":film.player.total_frames(),"playing":film.player.position.playing,"published":film.shown}));
        #[cfg(any(target_os = "vita", target_os = "horizon", target_arch = "wasm32"))]
        let flash = json!(null);
        serde_json::to_vec(&json!({"scope":"yst_loose","flash":flash,"path":self.current.last,"line":self.current.line,"dialogue":&self.text.content[..visible],"text_revealing":self.text.reveal.is_some(),"canvas":self.config.canvas,
            "native_monitor_window":self.monitor_window,"native_immediate_close":self.monitor_immediate_close,
            "pc":self.current.pc,"coverage_pending":self.coverage.pending(),"waiting_for_input":self.current.click,"halted":self.halt,"loops":self.current.repeats.len()})).unwrap_or_default()
    }
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn local_clock_uses_authored_index_fields_not_deterministic_frame_time() {
        let sample = CivilTime::from_unix_ms(ClientId(1), 23_402_123, -8 * 3600).unwrap();
        assert_eq!(
            [
                sample.month,
                sample.day,
                sample.hour,
                sample.minute,
                sample.second
            ],
            [12, 31, 22, 30, 2]
        );
        for (index, expected) in [(1, 12), (2, 31), (4, 22), (5, 30), (6, 2)] {
            assert_eq!(Runtime::civil_field(sample, index).unwrap(), expected);
        }
        assert!(Runtime::civil_field(sample, 8).is_err());
    }

    #[test]
    fn native_transition_zero_precision_uses_a_fade_not_rule_coverage() {
        let mut t = LayerTransition {
            phase: 128,
            precision: 0,
            rule: Some(101),
        };
        assert_eq!(t.render_opacity(256), 127);
        assert_eq!(t.render_opacity(128), 63);
        t.precision = 16;
        assert_eq!(t.render_opacity(256), 255);
        assert_eq!(t.render_opacity(128), 127);
    }

    #[test]
    fn native_else_chain_selects_first_truth_and_does_not_enter_later_alternatives() {
        let mut p = Program::default();
        p.add(YST_SYSTEM_SOURCE, "#SYSTEM_START\nIF[0]\nA\nELSE[0]\nB\nELSE[1]\nC\nELSE[@NO_SUCH_VAR]\nD\nELSE[]\nE\nIFEND[]\nEND[]").unwrap();
        p.link("SYSTEM_START").unwrap();
        assert_eq!(p.pairs[&3], 12);
        assert_eq!(p.pairs[&5], 12);
        let mut rt = Runtime::new(
            ClientId(1),
            YstConfig {
                scripts: vec![],
                canvas: [640, 480],
                sound: true,
                compiled: None,
            },
        );
        rt.program = Some(p);
        assert_eq!(rt.select_else(1).unwrap(), 6);
    }

    #[test]
    fn native_else_chain_rejects_conditional_branch_after_unconditional_else() {
        let mut p = Program::default();
        p.add(
            YST_SYSTEM_SOURCE,
            "#SYSTEM_START\nIF[0]\nELSE[]\nELSE[1]\nIFEND[]",
        )
        .unwrap();
        assert!(p.link("SYSTEM_START").is_err());
    }
}
