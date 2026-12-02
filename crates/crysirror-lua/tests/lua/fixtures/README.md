# Conformance fixtures

Generated from `../*.lua` (this crate's own test scripts) on 2026-12-01:

| File | Produced by |
| --- | --- |
| `*.jit.out` | `luajit` 2.1 (Homebrew `luajit-2.1.1792588164`) running the script |
| `*.51.out` | Lua 5.1.5 (lua.org tarball, SHA-256 `2640fc56…5333`) running the script |
| `*.lj21gc64` | `luajit -bg` on arm64 (GC64, two-slot frames) |
| `*.lj21` | `luajit -bg -W` (32-bit/non-GC64 bytecode) |
| `*.lj20` | `*.lj21` renumbered to the LuaJIT 2.0 opcode table and dump version 1 |
| `*.luac51` | `luac` 5.1.5 |

`tests/conformance.rs` runs every form in the matching dialect and compares
the output with the reference interpreter's.
