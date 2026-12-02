# CrySirror .NET

The default library reads ECMA-335 metadata and evaluates constant initializers.
The `managed-runtime` Cargo feature adds `crysirror_dotnet::clr` for explicit
managed execution. Unity and CM3D2 metadata readers can use the default library
without linking the interpreter.

## Runtime source

The owner's three Downloads archives contain 56 numbered chunks of
`unity-clr-0.2.0-dev.36-runtime-source-stored.zip`. Reassembled size
5,870,040,768 bytes, SHA-256
`f25aa390a03a7f25ba56b6f3664b45e88eceeb102bb22b881ace00a81c1d9e5a`.
The Rust execution core, std-only CLI, target configuration and source notices
live in [clr](clr). The workspace builds the runtime with Rust 2024. Unity
Mono field signatures in the StandAloneSig table are retained as typed metadata.

The delivery's [progress](dev36/DEV36_PROGRESS.md), [open clauses](dev36/DEV36_NEXT_WORK.md) and archived `DEV36_SCOPE.json`
record 31 verified clauses and 131 open clauses in the original non-JIT scope.
These are the author's historical acceptance results. The full original test
corpus, reference toolchains, previous versions and compiled tools remain in
the download. The focused workspace suite uses the author's small managed test
assemblies and includes their C# sources.

## Execution

```sh
cargo build --release -p crysirror-clr --bin crysirror-clr
target/release/crysirror-clr inspect path/to/Managed/Assembly-CSharp.dll
target/release/crysirror-clr invoke path/to/Managed/Assembly-CSharp.dll --no-probe TYPE STATIC_METHOD
cargo test --release -p crysirror-dotnet --features managed-runtime
```

The CLR CLI operates on local files. The Unity managed-domain command accepts
an installed `*_Data` directory, including an `smb://` or `nfs://` source
through CrySirror's read-only network providers. With no method argument it
prepares the dependency graph. With an explicit static method it executes that
method in the local interpreter. The command uses the assembly's IL and
accepts integer method arguments.

```sh
cargo build --release -p crysirror-unity --features managed-cli --bin crysirror-unity-managed
target/release/crysirror-unity-managed path/to/Game_Data
target/release/crysirror-unity-managed path/to/Game_Data Namespace.Type Method 1 2
```

For an engine session, enable
`crysirror-unity/managed-runtime` and call
`crysirror_unity::managed_runtime::load_script_domain` on an asset worker with
the game's scoped opener. It loads IL and resolves exact assembly identities
within the selected Managed directory. The host supplies resource limits and
drives execution. `unity::TestHost` binds the original project's fixture only.
Running a player scene also requires object deserialization, lifecycle dispatch
and UnityEngine native bindings. For supported IL2CPP methods the
[independent Rust frontend](../crysirror-il2cpp/README.md) translates the installed native body and registers checked CIL
with `Runtime::define_scalar_il`. These methods execute through regular
`Runtime::invoke` and remain private to the guest domain.

## Workspace verification

On macOS arm64, the release build passed the two metadata tests, eight dev36
Unity bridge tests and two scoped assembly-loader tests. In the installed
Unity 2018.2.21f1 AI-Syoujyo Data folder, the managed-domain command loaded
80 assemblies and invoked the original `AIProject.MathExtension.IsInsideRange`
method. Arguments `5 2 7` returned 1 and `8 2 7` returned 0.
The scope here is execution of a real game method, before scene startup.

A loopback NFSv3 export containing the author's two generated fixture DLLs
returned 579 from `Fixtures.UnityCases.RunManagedOnly` through the same binary.
The temporary SMB test servers did not complete negotiation or authentication
with the existing SMB client. A read from an actual SMB game share remains
unverified. Windows x64 passed a release cross-check of the managed-runtime
library; execution was tested on macOS only.
