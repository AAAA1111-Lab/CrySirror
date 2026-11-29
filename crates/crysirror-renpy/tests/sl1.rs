// SPDX-License-Identifier: MPL-2.0
//! Screen language 1: parses every screen of the reference releases that
//! default to it (6.11–6.17) and compiles each generated module. Skipped
//! when the local reference checkout is absent.

use crysirror_renpy::ast::{Arena, NodeKind};
use crysirror_renpy::lexer::{Lexer, PResult, lex_file};
use crysirror_renpy::parser::{Parser, ScriptContext};
use std::process::Command;
use std::rc::Rc;

struct Cx {
    registry: crysirror_renpy::sl2::Registry,
    release: (u32, u32),
}
impl crysirror_renpy::atl::ParseContext for Cx {
    fn is_warper(&self, n: &str) -> bool {
        crysirror_renpy::atl::BUILTIN_WARPERS.contains(&n)
    }
}
impl ScriptContext for Cx {
    fn user_statement_names(&self) -> Vec<Vec<String>> {
        Vec::new()
    }
    fn parse_user_statement(
        &self,
        _a: &mut Arena,
        _n: &[String],
        l: &mut Lexer,
        _loc: &(Rc<str>, u32),
    ) -> PResult<Vec<usize>> {
        l.error("creator-defined statement")
    }
    fn sl2_registry(&self) -> &crysirror_renpy::sl2::Registry {
        &self.registry
    }
    fn release(&self) -> (u32, u32) {
        self.release
    }
}

fn reference() -> Option<std::path::PathBuf> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/reference/renpy");
    p.join(".git").exists().then_some(p)
}

fn git(root: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(root).args(args).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// (screens parsed, generated modules compiled) for one release.
fn release_screens(root: &std::path::Path, tag: &str, release: (u32, u32)) -> (usize, usize) {
    let files: Vec<String> = git(root, &["ls-tree", "-r", "--name-only", tag])
        .lines()
        .filter(|f| {
            (f.ends_with(".rpy") || f.ends_with(".rpym"))
                && (f.starts_with("common/")
                    || f.starts_with("renpy/common/")
                    || f.starts_with("tutorial/game/")
                    || f.starts_with("the_question/game/")
                    || f.starts_with("launcher/"))
        })
        .map(str::to_owned)
        .collect();
    let vm = crysirror_python::Vm::new();
    let types = &vm.types;
    let (mut screens, mut compiled) = (0, 0);
    for f in files {
        let src = git(root, &["show", &format!("{tag}:{f}")]);
        if !src.contains("screen ") {
            continue;
        }
        let Ok(block) = lex_file(&f, &src) else { continue };
        let mut arena = Arena::default();
        let cx = Cx {
            registry: Default::default(),
            release,
        };
        let mut p = Parser::new(&mut arena, &cx);
        p.parse_file(block, &f, src.lines().count() as u32);
        for e in &p.errors {
            assert!(
                !e.msg.contains("screen") && !e.msg.contains("keyword argument"),
                "{tag} {e}"
            );
        }
        for n in &arena.nodes {
            if let NodeKind::Screen1 { screen } = &n.kind {
                screens += 1;
                let opts = crysirror_python::compile::CompileOptions::new(
                    crysirror_python::Dialect::Py2,
                    &screen.location.0,
                );
                match crysirror_python::compile::compile_module(types, &screen.body, opts) {
                    Ok(_) => compiled += 1,
                    Err(e) => panic!("{tag} {f} screen {}: {} line {}", screen.name, e.msg, e.line),
                }
            }
            assert!(!matches!(n.kind, NodeKind::Screen { .. }), "{tag} {f}: SL2 screen");
        }
    }
    (screens, compiled)
}

#[test]
fn sl1_reference_releases() {
    let Some(root) = reference() else { return };
    for (tag, release) in [
        ("6.11.2b", (6, 11)),
        ("6.12.2.1531", (6, 12)),
        ("6.13.12.1728", (6, 13)),
        ("6.14.1.366", (6, 14)),
        ("6.15.7.374", (6, 15)),
        ("6.16.5.525", (6, 16)),
        ("6.17.7.521", (6, 17)),
    ] {
        let (screens, compiled) = release_screens(&root, tag, release);
        eprintln!("{tag}: {screens} screens, {compiled} compiled");
        assert!(screens >= 5, "{tag}");
        assert_eq!(screens, compiled);
    }
}

/// `screen 1` selects screen language 1 in 6.18 through 8.0; later
/// releases parse every screen as screen language 2.
#[test]
fn explicit_language_version() {
    let src = "screen 1 test(a, b=2):\n    tag menu\n    vbox:\n        text \"[a]\" size 20\n        for i, j in pairs:\n            textbutton j action Return(i)\n        if b:\n            null\n        else:\n            $ x = 1\n";
    for (release, sl1) in [((6, 18), true), ((7, 5), true), ((7, 6), false), ((8, 0), true), ((8, 1), false)] {
        let block = lex_file("t.rpy", src).unwrap();
        let mut arena = Arena::default();
        let cx = Cx {
            registry: Default::default(),
            release,
        };
        let mut p = Parser::new(&mut arena, &cx);
        p.parse_file(block, "t.rpy", 10);
        assert!(p.errors.is_empty(), "{release:?} {:?}", p.errors.first().map(|e| e.to_string()));
        let found = arena.nodes.iter().find_map(|n| match &n.kind {
            NodeKind::Screen1 { screen } => Some(screen.clone()),
            _ => None,
        });
        assert_eq!(found.is_some(), sl1, "{release:?}");
        if let Some(s) = found {
            assert_eq!(s.name, "test");
            assert_eq!(s.tag.as_deref(), Some("menu"));
            assert!(s.parameters.is_some());
            assert_eq!(s.py3, release >= (8, 0));
        }
    }
}
