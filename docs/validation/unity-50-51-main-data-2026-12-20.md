# Unity 5.0.4f1 and 5.1.5f1 Win64 format-15 startup (2026-12-20)

The original nondevelopment Windows x64 Mono templates select `mainData`
for scene index 0 and format the remaining data names with `level%d` and
index minus one. `BuildSettings::AwakeFromLoad` in their player images has
the mapping at `0x1401ee7b0` and `0x1401f5f90`, respectively. The original
frameworks and built-in resources came from their official Mac Editor
packages' `WindowsStandaloneSupport/Variations/win64_nondevelopment_mono`
directories. [Unity 5.0.4f1 release](https://unity.com/releases/editor/whats-new/5.0.4f1), [Unity 5.1.5f1 release](https://unity.com/releases/editor/whats-new/5.1.5f1)

| Player | Original UnityEngine module ID | Stock resource writer | Stock objects |
| --- | --- | --- | --- |
| 5.0.4f1 | `EB40FBD0-EDBD-43FD-A421-84BA1F9887D2` | 5.0.1p3 | 80 |
| 5.1.5f1 | `3127D281-DB91-4FA8-AEE8-6D63A93319EE` | 5.1.0b5 | 81 |

The Win64 `mainData` and level files use format 15 and target 19. Their
BuildSettings contain a scene list, a plugin-name vector, the build flags and
two serialized hash tables. The 5.1 templates append a graphics API list.
MonoManager carries 12-byte MonoScript references and the assembly names.
RuntimeInitializeOnLoadManager holds separate Unity and game execution lists.
The player invokes these lists after first-scene activation, in their
serialized order. The separate stock resource files also use format 15 and
target 5. Each retained its negative MonoBehaviour type key and stock Cube
object entry during parsing.

Four release fixtures passed with original Mono 2.0 runtime libraries,
original Win64 UnityEngine modules and authored scenes with or without type
trees. Their GameObject, MonoScript, Camera and TextAsset PathIDs have set
high bits. The original public CIL read the registered TextAsset, restored
the serialized script field, moved the Transform, loaded `level0` and quit.
The session produced the two authored camera clear colors and the expected
13 script and initialization messages in order, including the two game
callbacks in the order stored in the manager. The launcher probe recognized
the profile and its 320 × 240 canvas directly from `mainData`. The 266
ordinary release library tests and the original 5.3.8f2 and 5.4.6f3 stripped
startup fixtures also passed.

The verified scene scope is GameObject, Transform, Camera, MonoScript,
attached managed fields and TextAsset lookup. Other stripped native classes,
nonempty resource dependency preloading and GPU presentation need separate
fixtures.

```sh
python3 - "$release" "$original_managed" "$original_stock_resources" "$fixture_dir" <<'PY'
import pathlib
import shutil
import sys

tool_dir = pathlib.Path("crates/crysirror-unity/tools/lifecycle_smoke").resolve()
sys.path.insert(0, str(tool_dir))
from lifecycle_smoke import build

release, modules, stock, dest = sys.argv[1:]
dest = pathlib.Path(dest)
build(dest, pathlib.Path(modules), release, 15, 19, "mcs", False,
      source=tool_dir / "MainData5Startup.cs", type_trees=False)
resources = dest / "CrySirrorLifecycleSmoke_Data" / "Resources"
resources.mkdir()
shutil.copyfile(stock, resources / "unity default resources")
PY
UNITY_EARLY_5_MAIN_DATA="$fixture_dir" UNITY_QA_STATE="$scratch_state" \
  cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib \
  original_early5_boots_main_data_with_wide_pointers -- --ignored --nocapture
```

Set `type_trees=True` with a fresh fixture directory to repeat the embedded
tree case. Stage the official player `UnityEngine.dll` and the companion
libraries from that editor package's `Contents/Frameworks/Mono/lib/mono/2.0`
in the input Managed directory.

## Unity 5.2.5f1 Win64

The non-development Win64 Mono player keeps the first scene in
`mainData`. Its BuildSettings loader selects subsequent levels with a
zero-based file suffix. The PlayerSettings reader includes an aligned
`useOnDemandResources` flag. The initialization manager adds separate
before-scene and after-scene execution lists, and the original first
scene routine calls both phases around scene loading.

Two Release cases used the original Win64 managed player, its own Mono
framework, and an authored format-15 player. Both the embedded and
omitted type-tree cases passed all 13 callback markers, high 64-bit
PathIDs, Resources.Load, two camera clears, second-scene loading, and
quit. The original default resource archive contains 82 objects. The
four 5.0 and 5.1 startup controls also passed after adding this profile.

## Desktop host

The release desktop player ran both authored type-tree variants each for
5.0.4f1, 5.1.5f1 and 5.2.5f1 through `crysirror play --headless` on Apple M4 Max
with Metal. Each run emitted its 13 lifecycle markers and halted at guest
frame 2 with requested exit code 0. Both authored variants for 5.3.8f2 and
5.4.6f3 emitted their six startup markers, including the first Update, and
reached the 12-frame host budget.
