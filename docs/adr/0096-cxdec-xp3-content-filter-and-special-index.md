# ADR 0096: CXDEC XP3 content filter and indirect Special filename index

Status: accepted.

## Source and ownership

The owner's MIT-licensed xp3-brute revision
c82cb14302138125640478556723705aa720007b supplies the reviewed algorithms:
the parameterized CXDEC content core, static PE parameter recognizers, the
bit-permutation self-decoder, embedded `internal module` extraction, the
complemented ChaCha8 Special cipher, `setupArchiveData` SHAKE256/BLAKE2s
derivation and Special name records/tokens. They are adapted into the shared
`kirikiri/xp3` ArchiveFormat (`crates/crysirror-formats-arc/src/xp3/cxdec/`,
NOTICE-MIT there; file hashes in `crates/crysirror-formats-arc/audit/cxdec-source-audit.json`). Not imported:
Unicorn/x86 initialization snapshots, SteamStub unwrapping, tjs2dec symbolic
execution, CLI, GPU code, published per-title parameter tables or control-block
binaries. No game module code runs; no title value is embedded.

## Resource profile

```json
{"parameters": {"kirikiri/xp3": {"cxdec_modules": ["game.exe", "plugin/game.tpm"]}}}
```

Names are capability-relative companions read through `DecodeContext`
(`open_sibling`), at most 16 modules of 64 MiB each. Static facts per module
(including embedded and statically self-decoded images) are memoized by
SHA-256 in-process. An indirect Special descriptor (16-byte `offset, original,
stored` root record) without this profile, or a profile whose modules show no
generator evidence, fails the archive open.

## Unsupported

Modules needing runtime initialization (Unicorn path upstream), packed
executables, Special layouts other than the 16-byte descriptor, multiple
Special descriptors, and generations whose parameters are not statically
materialized fail visibly.
