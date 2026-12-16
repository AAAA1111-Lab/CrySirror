# Unity Mono native code coverage on Apple Silicon, 2026-12-16

## What the inventory counts

Each DLL in the input directory is admitted through the game-domain loader
without starting a game. The denominator counts MethodDefs with CIL bodies.
No-body rows include abstract methods, internal calls and native imports.
An installed baseline method has an entry and resumable code for every
instruction. Execution counts record distinct entered baseline bodies and
continuations separately. An optimized LLVM routine or an intrinsic can
complete a call without entering baseline code.

The baseline tier handles ordinary branches as native branches and calls
Rust helpers for the CLR operations. Helpers retain the managed evaluation
stack, generic context, GC checks and instruction budgets. Switches return
to the scheduler on a taken edge. Optional managed arguments use declared
call-site types and live frame slots. The three vararg bodies in the tested
2018 Mono core library are String.Concat, Console.Write and Console.WriteLine.

Assembly loading still checks metadata, identity, and strong-name policy.
A cache hit restores the compiled operands and resume map. Code pages
become executable only after template checking. First-use preparation and
the optimizing tiers can still inspect CIL. This backend does not compile
native plugins, resource files, dynamic Reflection.Emit bodies or IL2CPP
images. Unsupported instructions such as jmp, invalid bodies, exhausted
budgets and executable mapping failures can prevent installation.

## Reproduction

Set GAME and EC to the two original installation directories. Run from
the workspace root with Apple clang, mcs and mono available.

```sh
export UNITY_MODULES_2018="$GAME/AI-Syoujyo_Data/Managed"
cargo test --release --locked --offline -p crysirror-clr \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --test baseline --test llvm_regions --test llvm_dll --test method_compilation \
  --no-fail-fast -- --include-ignored --nocapture
UNITY_MODULES_2018="$EC/EmotionCreators_Data/Managed" \
  cargo test --release --locked --offline -p crysirror-clr \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --test baseline -- --include-ignored --nocapture original_managed_inventory
```

The C# harness compares Mono output and CLR instruction counts with the
compiler off, cold, warm, under stress GC and after cache corruption. A
separate low instruction budget checks the failure point. The program
uses interface calls, mutable fields, loops, switch, arrays, generics,
exception handling, finally and variable arguments.

## Inventory and behavior results

All seven release tests across the four targets passed. The separate
Emotion Creators inventory also passed. Cold and warm checks agree on
each module. All modules containing executable bodies hit the restored
baseline image in the second process.

| Managed input | DLLs | MethodDefs | CIL bodies | Installed | No body | Native code bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| AI-Syoujyo | 108 | 192,858 | 175,668 | 175,668 | 17,190 | 112,578,888 |
| Emotion Creators | 87 | 142,362 | 127,997 | 127,997 | 14,365 | 79,434,708 |
| AI-Syoujyo player subset | 85 | 190,759 | 173,632 | 173,632 | 17,127 | 109,330,320 |

The Mono harness exercised the mixed integer, string and Int64 argument
list and an empty argument list. The original mscorlib vararg Concat
method was also invoked directly with four strings, returning AB12CD34.
The two original Console vararg bodies were compiled but not invoked.

## Desktop run

The M4 Max desktop release was built with the following command.

```sh
cargo build --locked --offline --release -p crysirror-desktop --bin crysirror \
  --config 'profile.release.package.crysirror-unity.codegen-units=32' \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --config 'profile.release.package.crysirror-desktop.codegen-units=16'
```

To reproduce, supply GAME as above. The temporary directory isolates
player data and the compiler cache. The run uses 1920×1080 offscreen
Metal rendering and no audio.

```sh
out=$(mktemp -d)
cat >"$out/track.json" <<'JSON'
[
 {"frame":1102,"pointer":[960,540],"down":[],"pressed":[]},
 {"frame":1105,"pointer":[960,540],"down":["mouse_left"],"pressed":["mouse_left"]},
 {"frame":1106,"pointer":[960,540],"down":[],"pressed":[]},
 {"frame":1267,"pointer":[1590,755],"down":[],"pressed":[]},
 {"frame":1270,"pointer":[1590,755],"down":["mouse_left"],"pressed":["mouse_left"]},
 {"frame":1271,"pointer":[1590,755],"down":[],"pressed":[]},
 {"frame":1418,"pointer":[1710,758],"down":[],"pressed":[]}
]
JSON
export CRYSIRROR_CLR_LLVM_CACHE="$out/cache"
export CRYSIRROR_CLR_LLVM_REPORT=1 CRYSIRROR_CLR_INIT_REPORT=1
export CRYSIRROR_UNITY_TRANSITION_REPORT=1
export CRYSIRROR_OFFSCREEN_TIMING_RANGE=1040:1429
export CRYSIRROR_HEADLESS_CAPTURE_AT=1180,1210,1250,1340,1400
for name in baseline baseoff basewarm; do
  mkdir "$out/$name-qa"
  export CRYSIRROR_CLR_BASELINE=1
  if [ "$name" = baseoff ]; then export CRYSIRROR_CLR_BASELINE=0; fi
  CRYSIRROR_UNITY_DRAW_REPORT="$out/$name.draw" /usr/bin/time -l \
    target/release/crysirror play "$GAME/AI-Syoujyo.exe" \
    --headless --no-audio --frames 1430 --input-track "$out/track.json" \
    --data-dir "$out/$name-qa" --capture "$out/$name.png" \
    >"$out/$name.json" 2>"$out/$name.log"
done
```

The initial cold run overlapped an unrelated build and CLR tests. It took
118.34 seconds, entered 4,055 distinct baseline methods across 35,990,184
entries and resumptions, and recorded zero failed baseline lookups. The
code plus table capacity charge was 200,112,584 bytes. This accounting is
separate from physical footprint. The LLVM worker optimized 144 methods
and rejected 28. All 28 still had baseline code. The baseline counter
excludes calls completed by a host binding or another shortcut.

## Same-binary comparison

Each pass used its own QA data directory. Both warm comparisons reused
the LLVM cache. The first pass below disabled only the new baseline tier.
There was one measured run in each configuration, with other activity on
the same computer. Frame time includes tick and submit.

| Metric | Baseline disabled | Baseline warm |
| --- | ---: | ---: |
| 1,430 frames wall time | 66.91 s | 72.36 s |
| CPU user time | 76.60 s | 80.07 s |
| Frames 1250–1429 median | 49.33 ms | 50.19 ms |
| Frames 1250–1429 P95 | 80.34 ms | 60.38 ms |
| Frames 1250–1429 P99 | 270.93 ms | 69.93 ms |
| Frames 1250–1429 maximum | 287.05 ms | 70.57 ms |
| Frames 1040–1249 maximum | 3093.01 ms | 3291.50 ms |
| Peak physical footprint | 5,201,105,000 bytes | 5,175,726,184 bytes |
| Maximum resident set size | 3,259,170,816 bytes | 3,321,200,640 bytes |

All 84 admitted DLLs with CIL bodies hit the baseline cache. The remaining
PerformanceReportingModule had three no-body records. The warm run recorded
4,055 distinct baseline methods, 35,989,977 native entries including
resumptions, zero interpreter fallback lookups, 104,202 optimized LLVM
calls and 128,598 optimized region executions. All three runs reported
349 program draws and zero program errors. Decoded RGBA pixels matched
across the three runs at frames 1180, 1210, 1250, 1340 and 1400.

The warm pass took 5.45 seconds longer overall. The lower observed tail
frame times do not establish a consistent speedup. The general tier still
pays per-operation CLR helper costs. These runs end before the expensive
character-list loads. They do not establish a fix for those stalls, default
windowed performance, end-to-end compatibility or native API coverage.
