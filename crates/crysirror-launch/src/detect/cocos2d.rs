// SPDX-License-Identifier: MPL-2.0
//! cocos2d-x Lua projects: a `config.json` simulator project (`init_cfg`
//! with its entry script and frame size), a 3.x `src/main.lua` tree or a
//! 0.x–2.x `Resources/main.lua` tree or a quick-cocos2d-x 2.x
//! `scripts/main.lua` + `res/` project, recognised by its scripts using the
//! cocos2d API. The engine release comes from the version string that the
//! shipped runtime binaries carry (`cocos2dVersion()`, "cocos2d-x 3.2"); a
//! tree without a runtime binary is identified by its framework layout.
use super::*;
use crate::source_path::SourceFile;
use std::io::Read;

fn read_limited(path: SourcePath, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    SourceFile::open(path)?.take(limit).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// "cocos2d-x 3.2" / "cocos2d-x-3.17.2" inside a binary.
fn version_in(bytes: &[u8]) -> Option<String> {
    let needle = b"cocos2d-x";
    let mut at = 0;
    while let Some(pos) = bytes[at..].windows(needle.len()).position(|w| w == needle) {
        let start = at + pos + needle.len();
        let rest = &bytes[start..bytes.len().min(start + 16)];
        let rest = rest.strip_prefix(b" ").or_else(|| rest.strip_prefix(b"-")).unwrap_or(rest);
        let v: String = rest.iter().take_while(|c| c.is_ascii_digit() || **c == b'.').map(|c| *c as char).collect();
        let v = v.trim_end_matches('.').to_owned();
        if v.contains('.') && v.split('.').all(|p| !p.is_empty() && p.len() <= 3) {
            return Some(v);
        }
        at = start;
    }
    None
}

fn binary_version(dir: &SourcePath, depth: usize) -> Result<Option<String>> {
    if depth > 3 || !dir.is_dir() {
        return Ok(None);
    }
    for name in listing(dir)? {
        let path = dir.join(&name);
        let lower = name.to_ascii_lowercase();
        if path.is_dir() {
            if matches!(lower.as_str(), "res" | "src" | "resources" | "scripts" | ".git") {
                continue;
            }
            if let Some(v) = binary_version(&path, depth + 1)? {
                return Ok(Some(v));
            }
        } else if (lower.ends_with(".exe") || lower.ends_with(".dll") || lower.ends_with(".so") || lower.ends_with(".dylib"))
            && path.metadata().map(|m| m.len()).unwrap_or(0) < 256 << 20
            && let Some(v) = version_in(&read_limited(path, 256 << 20)?)
        {
            return Ok(Some(v));
        }
    }
    Ok(None)
}

/// `cc.VERSION = "2.2.0"` in quick's framework/init.lua, or the version
/// string among the constants of its precompiled chunk.
fn quick_framework_version(init: &[u8]) -> Option<String> {
    let at = init.windows(7).position(|w| w == b"VERSION")?;
    // Source: the literal follows the name; a LuaJIT chunk keeps its
    // string constants elsewhere, so search all of it.
    let bytes = if init.starts_with(b"\x1bLJ") { init } else { &init[at..] };
    (0..bytes.len()).find_map(|i| {
        if i > 0 && (bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.') {
            return None;
        }
        let run: Vec<u8> = bytes[i..].iter().copied().take_while(|c| c.is_ascii_digit() || *c == b'.').collect();
        let v = String::from_utf8(run).ok()?.trim_end_matches('.').to_owned();
        let parts: Vec<&str> = v.split('.').collect();
        (parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 2)).then_some(v)
    })
}

fn uses_cocos(text: &str) -> bool {
    ["cc.Director", "CCDirector", "require \"Cocos2d\"", "require(\"Cocos2d\")", "cc.FileUtils", "CCFileUtils", "LuaLoadChunksFromZIP", "cocos.init", "require \"cocos.init\""].iter().any(|n| text.contains(n))
}

/// "Cocos2d-JS v3.6.1" / "Cocos2d-html5-v3.0 beta" → "3.6.1" / "3.0".
fn js_engine_version(text: &str) -> Option<String> {
    let at = text.find("ENGINE_VERSION")?;
    let rest = &text[at..text.len().min(at + 120)];
    let q = rest.find('"')?;
    let lit = &rest[q + 1..];
    let lit = &lit[..lit.find('"')?];
    let v = lit.rsplit(['v', 'V']).find_map(|tail| {
        let v: String = tail.trim_start_matches(['-', ' ']).chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        let v = v.trim_end_matches('.').to_owned();
        (v.contains('.')).then_some(v)
    })?;
    Some(v)
}

/// cocos2d-js / cocos2d-html5 projects: `project.json` with the game's
/// `jsList` and a `main.js` calling `cc.game.run`. A project with a native
/// runtime (`frameworks/runtime-src`, a runtime binary) is JSB; one with only
/// a page (`index.html`) is cocos2d-html5, run on the JSB natives. The
/// frame is the page's `<canvas>` size; the release is the engine's
/// `cc.ENGINE_VERSION` (CCBoot.js), else the runtime binary's version.
fn detect_js(dir: &SourcePath, names: &[String], name: &str) -> Result<Option<Plan>> {
    let (Some(pj), Some(main)) = (find(names, "project.json"), find(names, "main.js")) else { return Ok(None) };
    let Ok(project) = serde_json::from_slice::<Value>(&read_limited(dir.join(pj), 1 << 20)?) else { return Ok(None) };
    let main_text = String::from_utf8_lossy(&read_limited(dir.join(main), 1 << 20)?).into_owned();
    if !(main_text.contains("cc.game") || project.get("jsList").is_some()) {
        return Ok(None);
    }
    let mut canvas = [960u32, 640u32];
    if let Some(page) = find(names, "index.html") {
        let html = String::from_utf8_lossy(&read_limited(dir.join(page), 1 << 20)?).into_owned();
        if let Some(at) = html.find("<canvas") {
            let tag = &html[at..html.len().min(at + 400)];
            let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
            let attr = |k: &str| -> Option<u32> {
                let p = tag.find(&format!("{k}=\""))? + k.len() + 2;
                tag[p..].split('"').next()?.parse().ok()
            };
            if let (Some(w), Some(h)) = (attr("width"), attr("height")) {
                canvas = [w, h];
            }
        }
    }
    let mut version = None;
    let engine_dirs: Vec<String> = project.get("engineDir").and_then(Value::as_str).map(|d| d.trim_start_matches("./").trim_end_matches('/').to_owned()).into_iter().chain(["frameworks/cocos2d-html5".to_owned()]).collect();
    for d in engine_dirs {
        let boot = dir.join(format!("{d}/CCBoot.js"));
        if !d.starts_with("..") && boot.is_file() {
            version = js_engine_version(&String::from_utf8_lossy(&read_limited(boot, 4 << 20)?));
            if version.is_some() {
                break;
            }
        }
    }
    // A published JSB package carries the runtime's own scripts.
    if version.is_none() {
        for boot in ["script/jsb_cocos2d.js", "frameworks/js-bindings/bindings/script/jsb_cocos2d.js", "frameworks/cocos2d-x/cocos/scripting/js-bindings/script/jsb_cocos2d.js"] {
            let p = dir.join(boot);
            if p.is_file() {
                version = js_engine_version(&String::from_utf8_lossy(&read_limited(p, 4 << 20)?));
                if version.is_some() {
                    break;
                }
            }
        }
    }
    let native = find(names, "frameworks").is_some_and(|f| dir.join(format!("{f}/runtime-src")).is_dir()) || binary_version(dir, 0)?.is_some();
    if version.is_none() {
        version = binary_version(dir, 0)?;
    }
    // Without either, the last cocos2d-js release (the html5 and JSB
    // engines of one release share its API).
    let version = version.unwrap_or_else(|| "3.6.1".to_owned());
    let binding = if native || find(names, "index.html").is_none() { "jsb" } else { "html5" };
    let profile = crysirror_cocos2d::profile::Profiles::builtin().select(crysirror_cocos2d::profile::Binding::Jsb, &version)?;
    Ok(Some(Plan {
        engine: "cocos2d-x",
        project: project_plan(name, canvas, json!({"binding": binding, "version": version, "canvas": canvas, "root": "", "entry": main, "search_paths": [], "script_paths": [], "fork": Value::Null})),
        profiles: [("cocos2d".to_owned(), json!({"profile": profile.info.tag}))].into_iter().collect(),
        mounts: Vec::new(),
        evidence: Vec::new(),
    }))
}

fn project_plan(title: &str, canvas: [u32; 2], config: Value) -> Value {
    project(title, canvas, crysirror_cocos2d::adapter::ENGINE_ID, config)
}

pub(super) fn detect(dir: &SourcePath, names: &[String], name: &str) -> Result<Option<Plan>> {
    if let Some(plan) = detect_js(dir, names, name)? {
        return Ok(Some(plan));
    }
    let mut canvas = [960u32, 640u32];
    let mut entry: Option<String> = None;
    let mut title = name.to_owned();
    if let Some(cfg) = find(names, "config.json") {
        let bytes = read_limited(dir.join(cfg), 1 << 20)?;
        if let Ok(v) = serde_json::from_slice::<Value>(&bytes)
            && let Some(init) = v.get("init_cfg")
        {
            let w = init.get("width").and_then(Value::as_u64).unwrap_or(960) as u32;
            let h = init.get("height").and_then(Value::as_u64).unwrap_or(640) as u32;
            let landscape = init.get("isLandscape").and_then(Value::as_bool).unwrap_or(w >= h);
            canvas = if landscape == (w >= h) { [w, h] } else { [h, w] };
            entry = init.get("entry").and_then(Value::as_str).map(str::to_owned);
            if let Some(n) = init.get("name").and_then(Value::as_str) {
                title = n.to_owned();
            }
        }
    }
    // Names as listed: the scoped storage is case-sensitive even where the
    // host filesystem is not.
    let listed = |sub: &str, file: &str| -> Result<Option<(String, String)>> {
        let Some(d) = find(names, sub).filter(|d| dir.join(d).is_dir()) else { return Ok(None) };
        Ok(find(&listing(&dir.join(d))?, file).map(|f| (d.clone(), f.clone())))
    };
    // quick-cocos2d-x 2.x projects keep scripts/main.lua beside res/; its
    // player adds the script directory to the Lua search path.
    let mut script_paths = Vec::new();
    let (root, entry) = match entry {
        Some(e) => (String::new(), e),
        None => match (listed("src", "main.lua")?, listed("Resources", "main.lua")?, listed("scripts", "main.lua")?) {
            (Some((d, f)), _, _) => (String::new(), format!("{d}/{f}")),
            (None, Some((d, f)), _) => (d, f),
            (None, None, Some((d, f))) if find(names, "res").is_some() => {
                script_paths.push(d.clone());
                (String::new(), format!("{d}/{f}"))
            }
            _ => return Ok(None),
        },
    };
    let main = dir.join(if root.is_empty() { entry.clone() } else { format!("{root}/{entry}") });
    if !main.is_file() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&read_limited(main.clone(), 4 << 20)?).into_owned();
    let mut cocos = uses_cocos(&text);
    if !cocos {
        // The entry may only require modules; look at its sibling scripts.
        if let Some(parent) = main.parent() {
            for n in listing(&parent)?.iter().filter(|n| n.ends_with(".lua")).take(64) {
                if uses_cocos(&String::from_utf8_lossy(&read_limited(parent.join(n), 1 << 20)?)) {
                    cocos = true;
                    break;
                }
            }
        }
    }
    if !cocos {
        return Ok(None);
    }
    let mut search_paths = Vec::new();
    for sim in ["runtime/win32", "runtime/mac"] {
        if dir.join(sim).join("Cocos2d.lua").is_file() || dir.join(sim).join("src/cocos/init.lua").is_file() {
            search_paths.push(sim.to_owned());
            break;
        }
    }
    let version = match binary_version(dir, 0)? {
        Some(v) => v,
        None if !root.is_empty() || !script_paths.is_empty() => "2.2.6".to_owned(),
        None if dir.join("src/cocos/init.lua").is_file() || dir.join("src/cocos/cocos2d/Cocos2d.lua").is_file() => "3.17.2".to_owned(),
        None => "3.2".to_owned(),
    };
    // quick-cocos2d-x games ship its framework (`framework/init.lua`
    // announcing "QUICK FRAMEWORK") and rely on the fork's natives.
    let mut fork = Value::Null;
    // The framework's `init` module: source, or quick 2.x's precompiled
    // `res/framework_precompiled.zip` ("framework.init" chunk).
    let mut framework: Option<Vec<u8>> = None;
    if let Some(zip) = find(names, "res").and_then(|r| find(&listing(&dir.join(r)).ok()?, "framework_precompiled.zip").map(|z| format!("{r}/{z}"))) {
        let bytes = read_limited(dir.join(zip), 64 << 20)?;
        if let Ok(archive) = crysirror_resource::zip::Archive::parse(&bytes)
            && let Some(init) = archive.find("framework.init").or_else(|| archive.find("framework/init.lua"))
        {
            framework = Some(archive.read(init, 1 << 20)?);
            fork = json!("quick");
        }
    }
    for f in ["src/framework/init.lua", "scripts/framework/init.lua", "framework/init.lua"] {
        let path = dir.join(if root.is_empty() { f.to_owned() } else { format!("{root}/{f}") });
        if framework.is_none() && path.is_file() {
            let text = read_limited(path, 1 << 20)?;
            if String::from_utf8_lossy(&text).contains("QUICK FRAMEWORK") {
                framework = Some(text);
                fork = json!("quick");
            }
        }
    }
    // A quick 2.x project's config.lua declares its orientation with the
    // design size; without a simulator config the frame takes that size in
    // that orientation. (Without an orientation the size is only a design
    // resolution and the player's frame is kept.)
    if !script_paths.is_empty() || fork != Value::Null {
        let cfg = ["scripts/config.lua", "src/config.lua"].iter().map(|f| dir.join(f)).find(|p| p.is_file());
        if let Some(cfg) = cfg && find(names, "config.json").is_none() {
            let text = String::from_utf8_lossy(&read_limited(cfg, 1 << 20)?).into_owned();
            let num = |key: &str| -> Option<u32> {
                let line = text.lines().find(|l| l.trim_start().starts_with(key) && l.contains('='))?;
                line.split('=').nth(1)?.split("--").next()?.trim().parse().ok()
            };
            let orientation = text.lines().find(|l| l.trim_start().starts_with("CONFIG_SCREEN_ORIENTATION")).map(str::to_ascii_lowercase);
            if let (Some(w), Some(h), Some(o)) = (num("CONFIG_SCREEN_WIDTH"), num("CONFIG_SCREEN_HEIGHT"), orientation) {
                canvas = if o.contains("portrait") { [w.min(h), w.max(h)] } else if o.contains("landscape") { [w.max(h), w.min(h)] } else { [w, h] };
            }
        }
    }
    // quick-cocos2d-x 2.x has its own API profiles; its release is the
    // newest one whose framework announces the same `cc.VERSION`.
    let (binding, version) = match &framework {
        Some(init) if version.starts_with("2.") || version.starts_with("1.") || version.starts_with("0.") => {
            let announced = quick_framework_version(init);
            let release = match announced.as_deref() {
                None => "2.1.5",
                Some("2.2.0") => "2.2.1",
                Some("2.2.3") => "2.2.5",
                Some(_) => "2.2.6",
            };
            (crysirror_cocos2d::profile::Binding::Quick, release.to_owned())
        }
        _ => (crysirror_cocos2d::profile::Binding::Lua, version),
    };
    let binding_name = if binding == crysirror_cocos2d::profile::Binding::Quick { "quick" } else { "lua" };
    let profile = crysirror_cocos2d::profile::Profiles::builtin().select(binding, &version)?;
    Ok(Some(Plan {
        engine: "cocos2d-x",
        project: project(
            &title,
            canvas,
            crysirror_cocos2d::adapter::ENGINE_ID,
            json!({"binding": binding_name, "version": version, "canvas": canvas, "root": root, "entry": entry, "search_paths": search_paths, "script_paths": script_paths, "fork": fork}),
        ),
        profiles: [("cocos2d".to_owned(), json!({"profile": profile.info.tag}))].into_iter().collect(),
        mounts: Vec::new(),
        evidence: Vec::new(),
    }))
}
