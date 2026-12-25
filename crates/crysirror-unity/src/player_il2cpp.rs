// SPDX-License-Identifier: MPL-2.0
//! Starts an IL2CPP player by executing its own GameAssembly.dll.
//! Engine calls that carry objects need the guest object bridge, which does
//! not exist yet, so a player stops after its startup methods.
use crate::player_init::Callback;
use anyhow::{Result, anyhow, bail};
use crysirror_core::service::{ClientStorage, Mount, VfsPath};
use crysirror_guest_x64::{
    Files, Machine, Out, Stat, Stop,
    il2cpp::{Il2Cpp, Outcome},
};
use std::sync::Arc;

// Needs a CLR with the player's engine types, which no one builds from the
// IL2CPP metadata yet.
#[allow(dead_code)]
mod engine_calls;
mod player_loop;

struct Assets(Arc<dyn ClientStorage>);
impl Files for Assets {
    fn read(&self, path: &str) -> Option<Arc<Vec<u8>>> {
        let source = self
            .0
            .open_asset(&VfsPath::new(Mount::Asset, path).ok()?)
            .ok()?;
        crysirror_resource::io::read_all_checked(source.as_ref(), 512 << 20, &|| Ok(()))
            .ok()
            .map(Arc::new)
    }
    fn stat(&self, path: &str) -> Option<Stat> {
        self.read(path).map(|data| Stat::File(data.len() as u64))
    }
}

pub(crate) fn selected() -> bool {
    std::env::var_os("CRYSIRROR_IL2CPP_GUEST").is_some_and(|v| v == "1")
}

/// Runs the startup methods; always ends with what the player still lacks.
pub(crate) fn start(
    storage: Arc<dyn ClientStorage>,
    data: &str,
    version: &str,
    image: &[u8],
    callbacks: &[Callback],
) -> Result<()> {
    let guest = |e: Stop| anyhow!("GameAssembly.dll: {e}");
    let mut m = Machine::new(Box::new(Assets(storage)), !cfg!(target_os = "ios")).map_err(guest)?;
    m.load(image, "GameAssembly.dll").map_err(guest)?;
    let vm = Arc::new(Il2Cpp::start(&mut m, data).map_err(guest)?);
    for (name, text) in [
        ("get_unityVersion", version.to_owned()),
        ("get_dataPath", format!("C:/game/{data}")),
        (
            "get_streamingAssetsPath",
            format!("C:/game/{data}/StreamingAssets"),
        ),
        ("get_persistentDataPath", "C:/game/UserData".to_owned()),
    ] {
        let strings = vm.clone();
        vm.provide(
            &mut m,
            &format!("UnityEngine.Application::{name}"),
            Arc::new(move |m| Ok(Out::Ret(strings.new_string(m, &text)?))),
        )
        .map_err(guest)?;
    }
    vm.provide(
        &mut m,
        "UnityEngine.Debug::get_isDebugBuild",
        Arc::new(|_| Ok(Out::Ret(0))),
    )
    .map_err(guest)?;
    log(&mut m, &vm).map_err(guest)?;
    let player_loop = player_loop::PlayerLoop::install(&mut m, &vm).map_err(guest)?;
    let (mut returned, mut failed) = (0, vec![]);
    // Phase 0 runs after the first scene loaded.
    for c in callbacks.iter().filter(|c| c.phase != 0) {
        let Some(method) = vm
            .method(&mut m, &c.assembly, &c.namespace, &c.class, &c.method, 0)
            .map_err(guest)?
        else {
            continue;
        };
        match vm.invoke(&mut m, method, 0, &[]).map_err(guest)? {
            Outcome::Returned(_) => returned += 1,
            Outcome::Threw { message, .. } => {
                failed.push(format!(
                    "{}.{}::{}: {}",
                    c.namespace,
                    c.class,
                    c.method,
                    message.lines().next().unwrap_or("")
                ));
            }
        }
    }
    let systems = match &player_loop {
        Some(player_loop) => player_loop.frame(&mut m, &mut failed).map_err(guest)?,
        None => 0,
    };
    bail!(
        "GameAssembly.dll started, {returned} startup methods returned and {systems} managed player loop systems ran; loading the scene needs the guest object bridge, which is not implemented. {} calls threw:\n{}",
        failed.len(),
        failed.join("\n")
    )
}

/// `Debug.Log` and `Debug.LogException` go to the player's error output.
fn log(m: &mut Machine, vm: &Arc<Il2Cpp>) -> Result<(), Stop> {
    let own = vm.clone();
    vm.provide(
        m,
        "UnityEngine.DebugLogHandler::Internal_Log",
        Arc::new(move |m| {
            let text = m.arg(2)?;
            if text != 0 {
                eprintln!("[guest] {}", own.string(m, text)?);
            }
            Ok(Out::Ret(0))
        }),
    )?;
    let own = vm.clone();
    vm.provide(
        m,
        "UnityEngine.DebugLogHandler::Internal_LogException",
        Arc::new(move |m| {
            let exception = m.arg(0)?;
            if exception != 0 {
                eprintln!("[guest] {}", own.exception_text(m, exception)?);
            }
            Ok(Out::Ret(0))
        }),
    )
}
