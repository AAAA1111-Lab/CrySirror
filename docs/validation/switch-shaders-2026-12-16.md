# Switch shader compilation, 2026-12-16

Validated on macOS with devkitPro UAM, devkitA64, libnx and Rust
`nightly-2026-09-17`, on the local working tree at `175fcea7` including
pre-existing renderer changes. The two failing CI inputs were also assembled
separately from the committed PBR sources with the default and waves hooks.

* Before the change, both `37659229f3568ed2d61d67343d337078-fs_main` and
  `f35e12acde0fe6f5ba58d25fb8524adf-fs_main` failed with Naga's multiple
  samplers error. Both compiled after the change. Reflection pairs image
  (0,14) with (0,4) and (1,6) on distinct units.
* Two release tests passed for combined samplers, override defaults, source
  identity and incomplete input rejection. Catalog export reported 152
  entries with zero failures.
* The seven Makefile projects and Effekseer capture produced 151 DKSH entries.
  The Switch static library built in release mode. Linking and elf2nro used
  that library and the precomputed capture. The embedded RomFS contained
  the index and the bytes of all 151 referenced DKSH files.
* The CI guard rejected a private input directory before any build commands.

## Reproduction

Run at the workspace root with the Switch toolchain installed. The second
block additionally needs the user's local installation and a new output
directory. It reads archives without starting the game.

```sh
cargo test --release --locked -p crysirror-shader-tools
cargo run --release -p crysirror-shader-tools -- switch target/switch-catalog
make -C platform/switch/runtime TOOLCHAIN=nightly-2026-09-17 all
```

```sh
export SWITCH_PROGRAM_DIR="$(mktemp -d "$PWD/target/program-capture.XXXXXX")/water"
export UNCHARTED2_ROOT="$HOME/Downloads/game-Uncharted2"
RUST_MIN_STACK=33554432 cargo test --release --locked -p crysirror-naughty-dog \
  --features runtime --lib capture_water_programs -- --ignored --nocapture
make -C platform/switch/runtime TOOLCHAIN=nightly-2026-09-17 all
cargo run --release -p crysirror-wgpu-deko3d --example check_programs -- \
  platform/switch/runtime/build/program-romfs/wgsl "$SWITCH_PROGRAM_DIR"
```

## Local water programs

The ignored archive test read `pak22.psarc/sham-vista.pak` and the water
parameters from `dc1.psarc`. It captured four river and two waterfall program
pairs. The standard index failed the generated-source lookup as expected.
Cooking the default capture together with these pairs and the depth and
shadow passes produced 165 entries after deduplication, with zero failures.

The host check linked the release deko3d library and loaded all 12 requested
stages through `Cooked` with the null driver. Each repeat returned the cached
program and unknown entries failed. The private package reused the same
Switch ELF and NACP with a separate RomFS. All 165 indexed DKSH files were
present in that NRO. The extra filenames were absent from the standard NRO.

The packaging checks reused previously built inputs in a scratch directory.
A clean CI run, console execution, visual correctness, memory use, other
levels and uncaptured runtime shader variants remain unverified.
