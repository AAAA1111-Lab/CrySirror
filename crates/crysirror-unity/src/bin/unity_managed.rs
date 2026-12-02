// SPDX-License-Identifier: MPL-2.0
//! Prepare a Mono player script domain from an installed local or remote Data folder.
use anyhow::{Context, Result, ensure};
use crysirror_capfs::fs::{Dir, File};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::AssetReader,
    vfs::VfsProvider,
};
use crysirror_dotnet::clr::{ResourceLimits, RuntimeConfig, Value};
use crysirror_network::{NfsRoot, SmbRoot, Subdirectory};
use crysirror_unity::managed_runtime::load_script_domain;
use std::{
    io::{Read, Seek, SeekFrom},
    sync::{Arc, Mutex},
};

struct LocalAsset(Mutex<File>, u64);
impl AssetReader for LocalAsset {
    fn len(&self) -> crysirror_core::Result<u64> {
        Ok(self.1)
    }
    fn read_at(&self, offset: u64, bytes: &mut [u8]) -> crysirror_core::Result<usize> {
        let mut file = self
            .0
            .lock()
            .map_err(|_| crysirror_core::Error::Io("asset lock poisoned".into()))?;
        file.seek(SeekFrom::Start(offset))
            .and_then(|_| file.read(bytes))
            .map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
}

enum Source {
    Local(Dir),
    Remote(Subdirectory),
}
impl Source {
    fn connect(path: &str) -> Result<Self> {
        if path.starts_with("smb://") {
            let (root, prefix) = SmbRoot::connect(path)?;
            Ok(Self::Remote(Subdirectory::new(Arc::new(root), &prefix)?))
        } else if path.starts_with("nfs://") {
            let (root, prefix) = NfsRoot::connect(path)?;
            Ok(Self::Remote(Subdirectory::new(Arc::new(root), &prefix)?))
        } else {
            ensure!(
                !path.contains("://"),
                "supported sources are local, SMB and NFS"
            );
            Ok(Self::Local(Dir::open_ambient_dir(
                path,
                crysirror_capfs::ambient_authority(),
            )?))
        }
    }

    fn open(&self, path: &VfsPath) -> Result<Arc<dyn AssetReader>> {
        match self {
            Self::Remote(source) => Ok(source.open(path.relative())?),
            Self::Local(root) => {
                let file = root.open(path.relative())?;
                let metadata = file.metadata()?;
                ensure!(metadata.is_file(), "expected regular DLL");
                Ok(Arc::new(LocalAsset(Mutex::new(file), metadata.len())))
            }
        }
    }
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let usage = "crysirror-unity-managed DATA_FOLDER [TYPE STATIC_METHOD [I32 ...]]\ncrysirror-unity-managed --il2cpp GAME_ROOT DATA_SUBDIR ASSEMBLY QUALIFIED_TYPE STATIC_METHOD [I32 ...]";
    let path = args.next().context(usage)?;
    if path == "--help" || path == "-h" {
        println!("{usage}");
        return Ok(());
    }
    if path == "--il2cpp" {
        let source = Source::connect(&args.next().context(usage)?)?;
        let dir = VfsPath::new(Mount::Asset, &args.next().context(usage)?)?;
        let assembly = args.next().context(usage)?;
        let ty = args.next().context(usage)?;
        let method = args.next().context(usage)?;
        let values = args
            .map(|s| s.parse::<i32>())
            .collect::<Result<Vec<_>, _>>()?;
        let read = |name: &str, limit| {
            let file = source.open(&VfsPath::new(Mount::Asset, name)?)?;
            crysirror_resource::io::read_all_checked(file.as_ref(), limit, &|| Ok(()))
        };
        let bytes = read(
            &format!(
                "{}/il2cpp_data/Metadata/global-metadata.dat",
                dir.relative()
            ),
            256 << 20,
        )?;
        let image = read("GameAssembly.dll", 512 << 20)?;
        let mut domain = crysirror_il2cpp::LoadedModule::load(bytes, image)?;
        let (ns, class) = ty.rsplit_once('.').unwrap_or(("", &ty));
        if let Some(result) = domain.invoke_static(&assembly, ns, class, &method, &values)? {
            println!("{result}");
        }
        return Ok(());
    }
    let invocation = match args.next() {
        Some(ty) => {
            let method = args.next().context(usage)?;
            let values = args
                .map(|arg| arg.parse::<i32>().map(Value::I32))
                .collect::<Result<Vec<_>, _>>()?;
            Some((ty, method, values))
        }
        None => None,
    };
    let source = Source::connect(&path)?;
    let mut limits = ResourceLimits::default();
    limits.max_loaded_assemblies = Some(1024);
    limits.max_metadata_bytes = Some(512 * 1024 * 1024);
    let config = RuntimeConfig {
        max_steps: Some(10_000_000),
        ..Default::default()
    };
    let (mut runtime, root) = load_script_domain(
        &VfsPath::new(Mount::Asset, "Managed")?,
        "Assembly-CSharp.dll",
        config,
        limits,
        |p| source.open(p),
    )?;
    println!(
        "Loaded {} assemblies for {}",
        runtime.assemblies().count(),
        runtime.assembly(root)?.name
    );
    if let Some((ty, method, values)) = invocation {
        let result = runtime.invoke_static(root, &ty, &method, &values)?;
        print!("{}", runtime.take_output());
        if let Some(value) = result {
            println!("{value:?}");
        }
    }
    Ok(())
}
