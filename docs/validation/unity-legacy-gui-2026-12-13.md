# Unity legacy GUI, VFX values and CLR UTF-8 methods

## Binding contract

The 2017.4.24f1 and 2018.2.21f1 CoreModule and TextRenderingModule
MethodDefs and XML identify 23 previously unmatched calls per build.
The 2019.4.9f1 release layout has none of these component classes.
The separate Gizmos.DrawGUITexture command is outside this inventory.

| Class | Missing per older build | ABI |
| --- | ---: | --- |
| GUIText (132) | 16 | Six scalar property pairs, Color and Vector2 by reference. In 2017 Internal_GetPixelOffset is an instance call and INTERNAL_CALL_Internal_SetPixelOffset is static with an explicit receiver. |
| GUITexture (131) | 4 | Rect by reference and a RectOffset object with left, right, top and bottom integer fields |
| GUIElement (133) | 2 | GetScreenRect and HitTest. In 2017 static calls take a receiver, optional Camera and Rect output or Vector3 input. In 2018 instance calls take a Rect from GetCameraOrWindowRect and a Rect output or Vector2 input. |
| GUILayer (92) | 1 | HitTest returns a GUIElement or null, using a static Vector3 by reference in 2017 and an instance Vector2 by reference in 2018 |

In 2018 the managed wrapper passes Camera.pixelRect or a full-screen
rectangle for a null camera. The corresponding 2017 calls take a camera.
The serialized release trees distinguish a four-byte packed text color
from a four-float texture tint. The border order is left, right, top,
bottom. Data stays on the native component, separate from managed value
wrappers. The normal render pass consumes it without a script callback.
No separate file, wait or save operation is associated with these calls.

## Framework internal-call census

The public framework scan installs the same native registrations as
Session plus the player path, preference, scene utility and Burst
services. The first scan without those four services overcounted the
missing declarations by 16, 16 and 17 respectively. The final scan
matched the previous inventory on module, MVID and MethodDef token.
No previously matched declarations disappeared. The baseline after the
[UNet and video changes](unity-net-2026-12-13.md) was projected. The
last column below is measured.

| Profile | Declaration count | Previous unbound | New candidates | Unbound now |
| --- | ---: | ---: | ---: | ---: |
| 2017.4.24f1 | 6,118 | 382 | 23 | 359 |
| 2018.2.21f1 | 6,449 | 319 | 23 | 296 |
| 2019.4.9f1 | 7,679 | 716 | 81 | 635 |

The same declaration may occur in multiple profiles. Candidate selection
uses owner, method name, arity and static status. It cannot establish
overload semantics, actual application usage or feature completeness.
The VFX additions split into 48 VisualEffect, 29 VFXEventAttribute,
three VisualEffectAsset and one VFXManager entry. Of 157 VFX methods,
76 remain unbound, including the entire spawner state, expression mesh,
noise and expression value APIs. The ten unbound VisualEffect methods
cover simulation, event submission, reinitialization, stepping, culling,
live count, pause and play rate.

## Behavior checks

The release tests build an empty engine with an in-memory world, an
empty read-only ClientStorage, no game assemblies, no player manager
files, and no startup callbacks. Only the test DLL and the named Unity
framework modules execute. The font comes from a local test path.

LegacyGuiHarness invokes each of the 23 previously unbound declarations
through the two versions' public wrappers. It checks camera and window
bounds, depth ordering, enable state, culling mask, hit edges, font and
text settings, tab spacing, tint and border order. The 640×480 case has
a 320×240 camera viewport and a texture rectangle (243,185,168,132).
The normal render::frame path produces 54 texture indices and 18 text indices on
each profile using local Arial. Every surviving vertex lies within the
camera. A separate Rust case decodes packed text RGBA. GPU presentation,
the original player's rasterization, render-to-texture GUILayers, custom
material shaders and exact font metrics have no differential here.

## Unity 2019.4.9f1 VFX

The 2019.4 VFXModule IL uses UInt on VisualEffect and Uint on
VFXEventAttribute. The release trees for class 2058629509 and 2083052967
map exposed names to expression indices in the asset and independent
named overrides in the component. The property sheet is read by index,
including sparse, out-of-order indices. Reference defaults resolve in
the asset file, serialized overrides resolve in the component file, and
dynamic assignments use engine instance references. Curves and gradients
are copied. A copied event owns its payload and releases it on Dispose.

VfxValues runs public calls against two components, a constructed asset,
two textures, two meshes and a flat event buffer. The tests check eight
value types, wrong-type queries, seed bits, initial event name and ID,
event copies, property reset, texture dimensions, lookup lists, curve and
gradient sampling, and native event release. This harness uses synthetic
field data and the original C# wrappers. It provides no comparison to
a native graph player. The event path accepts a single identifiable
flat CPU layout with initial words and spawnCount. Other packing or
missing initial data fails explicitly. Resource type lookup relies on a
non-null typed default. Null defaults and render texture subtypes need
more schema information. There is no new graph scheduler, spawner
simulation, GPU dispatch, camera-buffer pipeline or VFX drawing here.

The release run passed five selected tests including the framework scan.
A separate run passed 19 related tests for IMGUI wrapping, UNet, gradient
and curve sampling, video metadata and static world projection. No GPU
or installed game test ran.

## .NET 8 UTF-8 scalar methods

The new six TryFormat and six TryParse overloads cover Single, Double,
Decimal, TimeSpan, DateTime and DateTimeOffset. The same DLL is first
run on CoreCLR 8.0.5 with TZ=UTC, then in the standalone and embedded
Rust policies. For each type 84 formatting cases hash the full byte array,
including guard bytes and short output, plus return, exception and count.
Parsing mixes the IEEE bits, decimal representation or ticks, kind or offset
with status and consumed length. Input spans have a non-ASCII suffix.

| Type | Format rows | Parse rows |
| --- | ---: | ---: |
| Single | 84 | 129 |
| Double | 84 | 129 |
| Decimal | 84 | 129 |
| TimeSpan | 84 | 113 |
| DateTime | 84 | 97 |
| DateTimeOffset | 84 | 97 |

The first standalone run differed on 109 rows. Invalid parser symbols
needed to reset the out count before throwing. Decimal R uses general
formatting. Infinities bypass ordinary format validation. Six additional exceptional-exit probes prefill the destination with 42.
Single and Double preserve this destination for invalid symbols. The other
four clear it. All reset the byte count. After correction both policies
matched all 1,198 rows each. Unmeasured areas include other
time zones and DST transitions, all possible numeric strings, and
exception messages. This test does not require the external dev36 corpus.

## Reproduction

Set UNITY_MODULES_2017, UNITY_MODULES_2018 and UNITY_MODULES_2019 to the
respective Managed directories containing the named framework DLLs.
Use a fresh output directory for the static inventory.

```sh
set -eu
export LEGACY_GUI_PROBES="$(mktemp -d)"
export GUI_2017="$UNITY_MODULES_2017" GUI_2018="$UNITY_MODULES_2018"
export VFX_MODULES="$UNITY_MODULES_2019"
export GUI_FONT="/System/Library/Fonts/Supplemental/Arial.ttf"
export UNITY_MATRIX_DIR="$LEGACY_GUI_PROBES/inventory"
u=crates/crysirror-unity
for v in 2017 2018; do
  dir="$GUI_2017"
  if [ "$v" = 2018 ]; then dir="$GUI_2018"; fi
  mcs -nowarn:0618 -target:library -nostdlib -r:"$dir/mscorlib.dll" \
    -r:"$dir/System.Core.dll" -r:"$dir/UnityEngine.CoreModule.dll" \
    -r:"$dir/UnityEngine.IMGUIModule.dll" -r:"$dir/UnityEngine.TextRenderingModule.dll" \
    -out:"$LEGACY_GUI_PROBES/gui$v.dll" "$u/tests/fixtures/LegacyGuiHarness.cs"
done
mcs -target:library -nostdlib -r:"$VFX_MODULES/mscorlib.dll" \
  -r:"$VFX_MODULES/System.Core.dll" -r:"$VFX_MODULES/UnityEngine.CoreModule.dll" \
  -r:"$VFX_MODULES/UnityEngine.VFXModule.dll" \
  -out:"$LEGACY_GUI_PROBES/VfxValues.dll" "$u/tests/fixtures/VfxValues.cs"
cargo test --config 'profile.release.package.crysirror-unity.codegen-units=16' \
  --offline --locked --release -p crysirror-unity --features player --lib -- \
  framework_icall_inventory legacy_gui:: native::bind::vfx:: \
  --include-ignored --test-threads=1 --nocapture

f="$LEGACY_GUI_PROBES/utf"
dotnet new console --no-restore -n Utf -f net8.0 -o "$f"
cp crates/crysirror-dotnet/tests/fixtures/Utf8Extended.cs "$f/Program.cs"
dotnet build "$f/Utf.csproj" -c Release -p:NuGetAudit=false
export UTF8_EXTENDED_DLL="$f/bin/Release/net8.0/Utf.dll"
export UTF8_EXTENDED_REFERENCE="$f/reference.txt"
export TZ=UTC
dotnet "$UTF8_EXTENDED_DLL" >"$UTF8_EXTENDED_REFERENCE"
cargo test --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --config 'profile.release.package.crysirror-dotnet.codegen-units=16' \
  --target-dir "$LEGACY_GUI_PROBES/clr" \
  --offline --locked --release -p crysirror-dotnet --features managed-runtime \
  --test utf8_extended -- --ignored --nocapture
```
