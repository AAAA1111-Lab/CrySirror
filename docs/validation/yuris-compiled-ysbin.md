# YU-RIS compiled `ysbin` projects

Contract: [compiled `ysbin` projects](../native-api/yuris.md#compiled-ysbin-projects).

## Implementation evidence, December 22 2026

Layouts were read from headless IDA Pro 9.0 decompilation of the stock
`yu-ris.exe` in the official 0.292/0.92 and 0.495/0.32 SDKs listed in the
[release matrix](yuris-eris-release-matrix.md). The script loaders, label
lookup, GO/GOSUB label fixups, LET handler and variable loader are named in
the contract. The opcode and system-variable tables come from the stock
`YSCom.ycd` of 0.292, 0.466, 0.479 and 0.495; the opcode order was checked
against both engines' GO/GOSUB fixups and the 0.495 handler table.
[VNTranslationTools](https://github.com/arcusmaximus/VNTranslationTools) at
`36fbe909d02f2e9bb187443e03e2df595f56bfec` and
[YuRISTools](https://github.com/xenei/YuRISTools) at
`9c4750c264cf449b166619d86fb7b0b5a198f4ba` were consulted for container
notes; no code was copied.

Further official SDKs were retrieved from Internet Archive captures of
`yu-ris.net/download/` (0.479/0.13, 0.489/0.20, 0.489/0.22, 0.493/0.27,
0.494/0.29) and the 0.285 Vector archive; `YSCom.ycd` and the compiler's
hardcoded YSTB version were read from each. The 0.466 and 0.479 engines
were also decompiled to confirm their GO/GOSUB opcodes and YSVR layout.
These SDKs are not redistributed.

## Compilation and tests

`cargo test --release -p crysirror-yuris` and
`cargo test --release -p crysirror-launch --lib detect::yuris` pass on macOS
arm64. The tests use self-encoded containers:

- XOR key recovery for both YSTB layouts, MurmurHash2 label verification,
  YSVR/YSTL parsing and expression rewriting.
- A runtime test boots an encrypted split-layout 0.495 project through
  `Runtime` and reaches the expected END through INT, `+=`, LOOP, IF, GO and
  GOSUB/RETURN.
- Detection accepts a loose `ysbin`, fails without `yscfg.ybn` and ignores an
  unreadable index.
- Release table lookup, including the bracket inference, and both YSVR
  layouts.
- `crysirror-formats-arc` reads YPF from an executable overlay through its
  `YSER` block and normalizes `\` in packaged names.

The stock 0.276 `sample_005` and β4.8 ERIS routes still pass after the
shared source-loader change.

Player smoke, macOS arm64 Metal (Apple M4 Max): a self-encoded encrypted
0.495-layout loose `ysbin` (YSVR global, LET, IF, CG/TEXT window and two
CP932 `WORD` pages) was detected as `YU-RIS (compiled ysbin)` by
`crysirror play ROOT --detect-only`, and `--headless --frames 90 --capture`
rendered the dialogue and halted at END. The stock β4.8 and 0.292 ERIS roots
and 0.276 `sample_005` still detect as before.

## Real compiled projects

[shimamura-sakura/yuris_decompiler](https://github.com/shimamura-sakura/yuris_decompiler)
(MIT, `24b81377ea3e89e24a32dcf87cc7d138cbf67356`) ships two compiled ERIS
sample packages, `v255.ypf` and `v494.ypf`, and their `YSCom.ycd`. Its
format notes were cross-checked against the engines above; no code was
copied. [yuris-kernel](https://github.com/2003SINGER/yuris-kernel) (GPL-3.0,
`28eb8a352b8c86f08443f6a668a52da904f49d3d`) was read for its measured
YSVR and 0.555 observations only.

With the macOS arm64 release player on December 22 2026:

| Package | Result |
| --- | --- |
| `v494.ypf` | Opens through the shared YPF reader and is detected as a compiled project |
| `v255.ypf` | Opens and is detected after the pre-0.300 `yscfg.ybn` layout fix |
| Extracted 0.255 `ysbin` | 96 scripts and 17,193 statements lower; 1,101 globals declare; execution runs from `SYSTEM_START` into the ERIS library and stops at the first unsupported runtime operation |
| Extracted 0.494 `ysbin` | 136 scripts and 38,401 statements lower; 1,568 globals declare (including exact `i64::MAX` initial values); execution enters `es_eris.yst` and stops at the first unsupported system variable |

The ignored test `original_ysbin_lowers_and_reports_command_census`
(`CRYSIRROR_YBN_DIR=…/ysbin`) repeats the lowering and prints the command
census. The remaining work is runtime coverage of ERIS commands and system
variables, not the compiled format.

## Behavior

Neither sample reaches its title screen yet; see the table above. No
commercial title has been run. Behavior evidence
must name the title, its YSTB version and the route exercised.
