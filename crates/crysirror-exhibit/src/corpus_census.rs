// SPDX-License-Identifier: MPL-2.0
//! Opt-in parser coverage over every scenario of each supplied installation.
//! Prints opcode/selector rows with admitted and rejected counts plus the
//! first rejection message; never executes commands or prints RLD text.
use crate::{Script, branch, native_numbers, profile, script_path};
use anyhow::{Context, Result};
use crysirror_core::path::{Mount, VfsPath};
use crysirror_core::service::{AssetReader, ClientStorage, MemoryAssetReader};
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc};

struct ReadOnly(PathBuf);
impl ClientStorage for ReadOnly {
    fn read(&self, path: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
        if path.mount() != Mount::Asset {
            return Err(crysirror_core::Error::ReadOnly);
        }
        fs::read(self.0.join(path.relative())).map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
    fn open_read(&self, path: &VfsPath) -> crysirror_core::Result<Arc<dyn AssetReader>> {
        Ok(Arc::new(MemoryAssetReader(self.read(path)?.into())))
    }
    fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> crysirror_core::Result<()> {
        Err(crysirror_core::Error::ReadOnly)
    }
    fn remove(&self, _: &VfsPath) -> crysirror_core::Result<()> {
        Err(crysirror_core::Error::ReadOnly)
    }
    fn list(&self, _: Mount, _: &str) -> crysirror_core::Result<Vec<String>> {
        Err(crysirror_core::Error::Unsupported("census list"))
    }
}

fn record_operands(bytes: &[u8], pc: usize, header: u32) -> (Vec<i32>, Vec<String>) {
    let n = ((header >> 16) & 255) as usize;
    let words = (0..n).filter_map(|i| crate::word(bytes, pc + 4 + 4 * i).ok().map(|w| w as i32)).collect();
    let mut text = Vec::new();
    let mut at = pc + 4 + 4 * n;
    for _ in 0..(header >> 24) & 15 {
        let Ok((raw, next)) = crate::cstring(bytes, at) else { break };
        text.push(crysirror_resource::text_stream::decode_shift_jis(raw, 1 << 16).unwrap_or_else(|_| String::from_utf8_lossy(raw).into_owned()));
        at = next;
    }
    (words, text)
}

fn census(root: PathBuf, abi: u32, exe: &str) -> Result<()> {
    let storage = ReadOnly(root.clone());
    let seeds = (abi == 3)
        .then(|| {
            profile::Seeds::read(
                &storage,
                &profile::Sources { exe: exe.into(), ini: "ExHIBIT.ini".into(), resident: "resident.dll".into() },
            )
        })
        .transpose()?;
    if let Some(s) = seeds {
        println!("CENSUS_SEED {:?}", s.normal_seed().map(|v| format!("{v:#x}")));
    }
    // (op, selector) -> [admitted, rejected], first error
    let mut rows = BTreeMap::<(u16, i32), ([usize; 2], String)>::new();
    // CRYSIRROR_EXHIBIT_CENSUS_DETAIL=<hex op>: every distinct rejection.
    let detail = std::env::var("CRYSIRROR_EXHIBIT_CENSUS_DETAIL").ok()
        .and_then(|v| u16::from_str_radix(v.trim_start_matches("0x"), 16).ok());
    let mut details = BTreeMap::<String, (usize, String)>::new();
    let mut names: Vec<_> = fs::read_dir(root.join("rld"))?
        .filter_map(|e| e.ok()?.path().file_stem()?.to_str().map(str::to_owned))
        .collect();
    names.sort();
    for name in names {
        let Ok(path) = script_path(&name) else { continue };
        let mut bytes = storage.read(&path)?;
        if let Some(s) = seeds {
            s.decode(&name, &mut bytes)?;
        }
        if std::env::var("CRYSIRROR_EXHIBIT_CENSUS_LIST").is_ok_and(|s| s == name) {
            let head: Vec<String> = bytes.iter().take(0x120).map(|b| format!("{b:02x}")).collect();
            println!("CENSUS_HEADER {}", head.join(" "));
        }
        let mut script = Script::new(bytes, abi).with_context(|| name.clone())?;
        script.resident = seeds.map(|s| s.resident);
        let total = script.remaining;
        let mut pc = script.pc;
        for _ in 0..total {
            let (header, first, end) = branch::envelope(&script.bytes, pc)?;
            let op = header as u16;
            let selector = if matches!(op, 0x0b | 0xbf) {
                first.map_or(-1, |f| native_numbers::integer2011(f.split(|b| *b == b',').next().unwrap_or_default()))
            } else {
                -1
            };
            script.pc = pc;
            script.remaining = 1;
            // CRYSIRROR_EXHIBIT_CENSUS_LIST=<name>: every record of one script.
            if std::env::var("CRYSIRROR_EXHIBIT_CENSUS_LIST").is_ok_and(|s| s == name) {
                let (words, text) = record_operands(&script.bytes, pc, header);
                println!("CENSUS_LIST +{pc:#x} {op:#06x} {:#04x} {words:?} {text:?}", header >> 24);
            }
            let row = rows.entry((op, selector)).or_default();
            // Composite records also parse every record of their expansion.
            let parsed = script.next().and_then(|action| {
                let inline = match action {
                    crate::Action::Expand(records) => crate::inline_script(abi, script.resident, &records)?,
                    crate::Action::ExpandFlags(records) => crate::inline_script_flags(abi, script.resident, &records)?,
                    crate::Action::MidoriSay(_, _, _, explain) if !explain.is_empty() => {
                        let records: Vec<_> = explain.into_iter().map(|i| i.record).collect();
                        crate::inline_script_flags(abi, script.resident, &records)?
                    }
                    _ => return Ok(()),
                };
                let mut inline = inline;
                while inline.remaining > 0 {
                    let at = inline.pc;
                    inline.next().with_context(|| format!("expansion record +{at:#x}"))?;
                }
                Ok(())
            });
            match parsed {
                Ok(()) => row.0[0] += 1,
                Err(e) => {
                    // CRYSIRROR_EXHIBIT_CENSUS_SCRIPT=<name>: every rejection in one script.
                    if std::env::var("CRYSIRROR_EXHIBIT_CENSUS_SCRIPT").is_ok_and(|s| s == name) {
                        println!("CENSUS_SCRIPT {name}+{pc:#x} {op:#06x}: {e:#}");
                    }
                    // CRYSIRROR_EXHIBIT_CENSUS_DUMP (with DETAIL): each rejected record's operands.
                    if detail == Some(op) && std::env::var_os("CRYSIRROR_EXHIBIT_CENSUS_DUMP").is_some() {
                        let (words, text) = record_operands(&script.bytes, pc, header);
                        println!("CENSUS_DUMP {name}+{pc:#x} {:#04x} {words:?} {text:?}: {e:#}", header >> 24);
                    }
                    if detail == Some(op) {
                        let entry = details.entry(format!("{e:#}")).or_insert((0, format!("{name}+{pc:#x}")));
                        entry.0 += 1;
                    }
                    row.0[1] += 1;
                    if row.1.is_empty() {
                        row.1 = format!("{name}+{pc:#x}: {e:#}");
                    }
                }
            }
            pc = end;
        }
    }
    for (e, (n, at)) in &details {
        println!("CENSUS_DETAIL {n} {at}: {e}");
    }
    let (mut ok, mut bad) = (0, 0);
    for ((op, sel), ([a, r], e)) in &rows {
        ok += a;
        bad += r;
        if *r > 0 {
            println!("CENSUS {op:#06x} {sel:>4} admitted={a} rejected={r} {e}");
        }
    }
    println!("CENSUS_TOTAL admitted={ok} rejected={bad} rows={}", rows.len());
    Ok(())
}

#[test]
#[ignore = "requires CRYSIRROR_EXHIBIT_CENSUS_GAME=<root>:<abi>:<exe>; static reads only"]
fn corpus_parser_census() -> Result<()> {
    let spec = std::env::var("CRYSIRROR_EXHIBIT_CENSUS_GAME").context("set CRYSIRROR_EXHIBIT_CENSUS_GAME")?;
    let mut parts = spec.rsplitn(3, ':');
    let exe = parts.next().context("exe")?.to_owned();
    let abi: u32 = parts.next().context("abi")?.parse()?;
    let root = PathBuf::from(parts.next().context("root")?);
    census(root, abi, &exe)
}
