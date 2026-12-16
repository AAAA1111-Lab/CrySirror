# Uncharted 2 on Switch: Ryujinx title smoke, 2026-12-16

I used the installed BCAS20097 PS3 game data and the locally compiled Switch
homebrew target. The Ryujinx trial exercised the normal homebrew entry point,
not a PC mock or a direct-start title command. It used an isolated SD
subdirectory, no existing save data, no audio playback, and no recording.
The app supplied its existing keys/firmware configuration; the test did not
inspect, copy or install either. Host emulator RSS and timing are not Switch
hardware performance.

## Observations

| Candidate | First blocker / verified limit |
| --- | --- |
| Baseline Rust Switch static library, stock ROMFS, private path/log/present wrapper; NRO `955932e5…` | Open and real catalog mount succeeded; ND progressed introduction, ndi, kiosk-trailer, autosave-warning. The first boot dialog failed with `font alias 'default' is not loaded or retained` after frame 896. |
| Same Rust library and ROMFS, existing opt-in `fonts/default.ttf` interface used only in the scratch profile; one ordinary A confirm after warning presentation; NRO `b0070047…` | Host logged valid static fallback font; the warning no longer failed. At simulated 14.448 seconds the VM requested `menu`. At the 92-second host cap no `task menu level menu-temple: menu camera` or post-menu deko present had been observed. The owned emulator was stopped, not reported as a passing or crashing title. |

Both runs went through native initialization, display and rendering, and
reported deko present calls **before** the actual menu world. This verifies
launching that far, **not** displaying the true Switch title. Ryujinx warned
about `Pret`/invalid returns in both early runs and about `Sam`/`Ram` around
the second run's menu request. No warning has been shown to cause the stop.
The first 600 boot-loop frames logged 49.0 and 22.2 fps respectively; this is
not an isolated comparison or a measured steady-state title rate. Desktop
build processes were concurrent with the latter run.

## Concrete font repair and residual boundary

C `platform/switch/runtime/source/main.c::register_system_font` publishes
the shared font (2,033,192 bytes observed) into `crysirror-console-player
session`. The generated disc project supplies no extracted default alias.
`Adopted::open_project` provisioned this font for authored projects; the
separate detected-disc `Adopted::open` only called `player::load_fonts`,
which adds aliases from the project or explicit owner file. The real
`MessageDialog` reaches `adapter.rs::ui_layers` with alias `default`,
making the missing fallback fatal. The local fix installs the already
registered Switch font before game bootstrap into the two text registries
for detected Naughty Dog games only. It does not replace a project or owner
face, alter the game's labels, or copy the platform font to disk. The
owner-font control proves the crash is avoidable at the registry boundary;
it is not native execution of the new patch. The exact local fallback source
(`adopted.rs` SHA256 starts `98b83b77`) passed the isolated Switch Horizon
`cargo check --offline --release -p crysirror-console-player --lib` on
`nightly-2026-09-17` in 3m53s. That is a cross-target compile check, not a
linked or emulated build of the patch.

The next missing receipt is between the successful `change_task(menu)`
request and `start_task`'s real menu camera/publication. Static code places
`begin → pending load_next/package batches → start_task → console present`
there. The narrow next diagnostic, if needed, is timing/fence markers around
these actual existing boundaries (not a skip, extra GPU capture or a guess at
which shader causes the stop). The installed index names `menu-temple` and `menu-temple-ingame` as the
actual displayed title packages; the listed Train Wreck cache entries are
not a claim that the title started loading the story. The old smoke RomFS
and Switch library predate desktop P670. The 151-entry stock shader index
has none of the four title-glow compute stages or its two composite stages;
replacing only the app binary would not provide those programs. No current P670 Switch shader, true title
output, sound, gameplay, or physical Switch behavior is claimed.

### Next native package, prepared but not linked

Using the exact current production WGSL assembly, the existing Switch
offline cooker and devkitPro UAM compiled 32 selected entries with no
failures. The independent ROMFS merge adds only the 12 entries absent from
the stock catalog: the six P670 halo entries, the two revised tonemap
entries, two screen sun-shadow entries, and two depth-copy entries. The
remaining selected entries already match the stock source/entry hashes.
This establishes shader generation, not emulated execution. Private link
instrumentation samples actual ND load/scene boundaries and matches the
exact compiled title shader bytes to driver submissions, without capture.

After compiling through the main runtime and Naga, the single-job
Horizon native build stopped at the reserved disk-space floor. The check
and existing incremental artifacts were preserved, but there is no new
linked NRO or emulator result for the actual native font fix. Resume at this
build, then perform one normal title-only smoke with the private catalog,
rather than rerunning either previous diagnostic NRO.

### Actual title verified on the isolated Ryujinx preview

The resumed Horizon release build and private NRO linked successfully. The
native platform font completed the autosave warning without an owner font.
The authentic title packages and actors loaded and the original fixed
`menu-temple` camera started. The first title frame was then aborted by
Ryujinx reporting guest address 0. The exact linked ELF maps PC
`0x7aae10c` to `ComputeQueue::bindShader` loading through null X0; the SDK
queue initializer creates that object only with `DkQueueFlags_Compute`, but
the Switch shell had explicitly selected graphics only.

A C-only candidate enabled the compute queue and used the same Rust archive
and shader catalog. It passed the former null issue, then the SDK rejected
the first compute shader for insufficient scratch. The exact DKSH descriptor
consumed by `bindShader` requires 0x3000 bytes per warp for `cs_seed`; the
other ten packaged compute entries require 0x800. The SDK error gave the
actual one-group scratch requirement 0x180000 against available 0x80000. The
next C-only package set the queue capability and programmed the aligned
maximum read from these exact packaged DKSH files, without changing their
shader code or the Rust archive.

The resulting private preview
`target/nd-switch-preview-v671/crysirror-p671-native-scratch.nro`
(SHA256 `b2516d19fba069f54b35b41147e72878d1fde3ff380cd9532cf49983b895b15a`)
passed a normal 24.16-second Ryujinx startup. After the real warning and one
normal A, the original fixed menu camera began at simulation 15.664 s and
render frames 6–9 completed GPU submission and presentation. The four title
compute passes and its two composite stages were submitted by their exact
DKSH identities on fence 988. Authored title animations also started. The
monitor then terminated only this successful private emulator session; this
termination was not a crash. Earlier candidate failures are preserved
separately. Evidence: `native-scratch-run-receipt.json` and
`guest-native-scratch-verified.log` alongside the private NRO.

This is an emulated title-boot and command-publication acceptance, not
physical Switch, visual pixel parity, verified title SDR LUT activation,
audio, gameplay, or steady-state FPS. The default local shell/NRO was not
replaced by the private probe; no actual user save was touched.

## P671 follow-up: actual Start input, existing raster budget, and color split

Second-stage replay uses the original BCAS20097 resources, the already configured
Ryujinx Canary 1.3.351, and only the isolated ND SD game root. No keys,
firmware, global settings, user saves, audio output, image/video captures, or
shared executable were modified. A bounded probe terminates only its own
emulator process. Several intervals overlapped other local tasks; do not use
these timings as a comparative benchmark.

- The original live title ran progressively at 57.0, 1.8, 0.7 and 0.5 FPS
  over separately logged 600-frame intervals, until the owner quit. Around
  28:02, two presentation-related MoltenVK commands reported a recovery-victim
  OOM code; that status is not evidence of physical exhaustion or a leak.
  A new C-only 60-second replay's 16 steady title frames spent 23.076 of
  24.779 seconds waiting in `nwindowDequeueBuffer`, not in submission, CPU
  present or explicit ring wait. Only 65,536 more bytes were live in tracked
  guest Deko allocations across that window, not evidence about persistent host
  Vulkan objects. The submitted title work included 19,616 indexed draws and
  2,336 full barriers over those 16 frames. First-frame timings and the
  separate fixed native 1280×720 viewport are not window-layout measurements.
- The old shell mapped actual Plus (libnx bit 10) to Escape, which is not
  Naughty Dog Start. It also represented both sticks as D-pad keys, not the
  two player axes. The scoped C→console-player bridge publishes physical Start
  and true signed analog axes only to the ND adapter's existing raw input
  source. Other engines keep their keyboard aliases, and the ordinary legacy
  A path is retained. Seven focused tests used the actual ND pad resolver,
  covering press, hold, release, old Escape negative, independent axes and
  disconnected state. A new, 60-second bounded run sent three ordinary virtual
  libnx Plus samples with releases, following the original menu/default
  Normal flow from a fresh isolated profile. It reached
  `movie-intro-cliffhanger` through the actual task change at guest 15.952s.
  Four renders followed. No naturally completed intro, controllable train,
  gameplay validation, save write or physical controller acceptance is claimed.
- The prior Switch ND path reduced scene data but never passed the existing
  Switch tier's 1× / 1024² limits to the actual shared allocator. Real title
  commands used 4× MSAA and four 2048² cascades, totaling 798 shadow draws in
  the sampled submission. The scoped correction carries the already declared
  sample/atlas limits into `Environment::raster_quality` only for Switch ND.
  The subsequent real title submission used 1× color samples and 1024² depth
  targets; it still has four cascades, so the advertised three-cascade budget
  is not fully implemented. Same 1280×720 viewport and exact title shader
  package; no changes to other surfaces, exposure, tonemap or original art.
  This checks commands, not a frame-rate gain.
- The single-frame title color package `ab082c71…` used the same installed
  shader manifest and actual RGBA8 sRGB post attachment. Read back active
  R8 table and real 176-byte post uniform; the title table enable is set, and
  observed table bytes at indices 0/127/256/940/64/8191 are
  0/33/49/95/21/255. All six sampled post RGB triplets were byte-identical
  to CPU evaluation using their real upstream half-float inputs and those
  parameters. One statue point, (129,358), was already red-dominant before
  tone mapping (`0.11517,0.000711,0.000572` became `15,0,0`);
  simply correcting sRGB, bloom strength or exposure is not justified by
  this result. The final composite also contains other layers, and neither
  stage is yet demonstrated to match the original PS3 image. The one
  explicit readback wait is excluded from performance measurements.

Local receipts under `target/nd-switch-preview-v671`:
`native-profile-run-receipt.json`, `native-physical-pad-run-receipt.json`,
`fenced-deps/physical-pad-test.log`, `native-color-run-receipt.json` and
`native-color-analysis.json`. Live source has the font, input and scoped
raster changes only; diagnostic probes and the preview's exact packaged
queue/scratch patch are separate from a production package.
