// SPDX-License-Identifier: MPL-2.0
//! TyranoScript projects: `data/scenario/first.ks` with the engine in
//! `tyrano/plugins/kag/`, at the game directory or in the packaged
//! application folder (`resources/app`, `www`, `package.nw`). The release
//! is the one the engine's own `readme.txt` announces ("TyranoScript …
//! Ver4.50"), else the profile whose tag set matches the shipped
//! `kag.tag*.js` (releases sharing a tag set resolve to the newest); the
//! frame is `Config.tjs` `scWidth`/`scHeight`; the first scenario is
//! index.html's `#first_scenario_file` value, else first.ks.
use super::*;
use crate::source_path::SourceFile;
use std::io::Read;

fn read_limited(path: SourcePath, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    SourceFile::open(path)?.take(limit).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// "VerX.YZ" from the engine's `readme.txt` (its opening names
/// TyranoScript; a game's own readme does not count).
fn engine_readme_version(base: &SourcePath) -> Option<String> {
    let path = base.join("readme.txt");
    if !path.is_file() {
        return None;
    }
    let bytes = read_limited(path, 4096).ok()?;
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).to_ascii_lowercase();
    if !head.contains("tyranoscript") {
        return None;
    }
    let at = head.find("ver")? + 3;
    let v: String = head[at..].trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let (major, minor) = v.split_once('.')?;
    (major.parse::<u32>().is_ok_and(|m| (2..100).contains(&m)) && !minor.is_empty()).then_some(v)
}

fn text(path: SourcePath) -> Result<String> {
    Ok(String::from_utf8_lossy(&read_limited(path, 8 << 20)?).into_owned())
}

pub(super) fn detect(dir: &SourcePath, names: &[String], name: &str) -> Result<Option<Plan>> {
    let mut root = None;
    for prefix in ["", "resources/app", "www", "package.nw", "app", "public"] {
        let base = if prefix.is_empty() { dir.clone() } else { dir.join(prefix) };
        if !base.is_dir() {
            continue;
        }
        if base.join("data/scenario/first.ks").is_file() && base.join("tyrano/plugins/kag").is_dir() {
            root = Some((prefix, base));
            break;
        }
    }
    let _ = names;
    let Some((prefix, base)) = root else { return Ok(None) };
    let kag = base.join("tyrano/plugins/kag");
    let mut tags = std::collections::BTreeSet::new();
    for f in listing(&kag)? {
        if f.starts_with("kag.tag") && f.ends_with(".js") {
            tags.extend(crysirror_tyrano::profile::defined_tags(&text(kag.join(&f))?));
        }
    }
    let profiles = crysirror_tyrano::profile::Profiles::builtin();
    let Some(matched) = profiles.match_tags(&tags) else { return Ok(None) };
    let version = engine_readme_version(&base).unwrap_or(matched);
    let cfg = if base.join("data/system/Config.tjs").is_file() { crysirror_tyrano::parse_config(&text(base.join("data/system/Config.tjs"))?) } else { Default::default() };
    let dim = |k: &str, d: u32| cfg.get(k).and_then(|v| v.trim().parse::<f32>().ok()).map_or(d, |v| v as u32);
    let canvas = [dim("scWidth", 640), dim("scHeight", 480)];
    let mut first = "first.ks".to_owned();
    if base.join("index.html").is_file() {
        let raw = text(base.join("index.html"))?;
        // Commented-out markup does not count.
        let mut html = String::new();
        let mut rest = raw.as_str();
        while let Some(p) = rest.find("<!--") {
            html.push_str(&rest[..p]);
            rest = rest[p..].find("-->").map_or("", |e| &rest[p + e + 3..]);
        }
        html.push_str(rest);
        if let Some(at) = html.find("first_scenario_file") {
            let tag = &html[html[..at].rfind('<').unwrap_or(at)..];
            let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
            if let Some(v) = tag.find("value=") {
                let rest = tag[v + 6..].trim_start_matches(['"', '\'']);
                let val: String = rest.chars().take_while(|c| *c != '"' && *c != '\'' && !c.is_whitespace()).collect();
                if !val.is_empty() && !val.contains("://") {
                    first = val;
                }
            }
        }
    }
    let title = cfg.get("System.title").cloned().filter(|t| !t.is_empty()).unwrap_or_else(|| name.to_owned());
    Ok(Some(Plan {
        engine: "tyranoscript",
        project: project(&title, canvas, crysirror_tyrano::ENGINE_ID, json!({"version": version, "root": prefix, "canvas": canvas, "first": first})),
        profiles: [("tyrano".to_owned(), json!({"profile": version}))].into_iter().collect(),
        mounts: Vec::new(),
        evidence: Vec::new(),
    }))
}
