#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Stock BCAS20097 Hint off-task: installed names, lookup, word 3, and phases.

Uses owner-provided PAK/tasks/message inputs and only isolated PPC functions.
The test supplies valid published region membership and runtime task words,
not completion by a gameplay path or rendering/audio.
"""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import shutil
import struct

from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run
from replay_nd_regional_hint import extract, INPUTS, MSG_DIGEST


TASKS = "ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3"
ROWS = (
    ("museum", "museum-start", 0x65D4),
    ("museum", "museum-start-pipe-room", 0x68CC),
    ("train-wreck-first", "train-wreck-climb", 0x7038),
    ("train-wreck", "train-wreck-climb", 0x3F3C),
)


def word(data, at):
    return struct.unpack_from(">I", data, at)[0]


def probe(g, u, go, raw, hint, messages):
    def emit(at, *words):
        g.write(at, struct.pack(f">{len(words)}I", *words))

    def reg():
        return int(g.cmd("p3"), 16) & 0xFFFFFFFF

    toc = u(0xE0FE78)
    task_map = u(u(0xE108E4) - 32500)
    vtable = u(toc - 32756)
    manager = u(toc - 32760)
    fmt = u(toc - 32584)
    assert g.read(fmt, 6) == b"%s-%s\0"
    assert u(u(u(toc - 32720))) == 0x8D22C0
    buckets, chain = 0x2401000, 0x2402000
    sub, state = 0x2410000, 0x2420000
    caster, current, participant, output = 0x2430000, 0x2440000, 0x2450000, 0x2460000
    owner, handle, requested, component = 0x2470000, 0x2480000, 0x2490000, 0x24A0000
    task, runtime, clock = 0x24B0000, 0x24C0000, 0x24D0000
    vplayer, noop, peer, template = 0x24E0000, 0x24F0000, 0x2500000, 0x2510000
    results, keys = [], []

    for i, (chapter, leaf, at) in enumerate(ROWS):
        stem = word(raw, at)
        assert raw[stem:raw.index(0, stem)] == leaf.encode()
        # A556C formats these installed names with the asserted literal.
        # The platform formatter isn't set up here; pass its exact result
        # to the original unmodified CRC routine.
        g.write(output, (f"{chapter}-{leaf}\0").encode())
        go(0x8D22C0, 0, output)
        key = reg()
        assert key == word(raw, at + 0x18) == sid(f"{chapter}-{leaf}")
        keys.append(key)
        a, s = sub + 0x100 * i, state + 0x80 * i
        g.write(a, raw[at:at + 0x4C])
        emit(a + 28, s)
        emit(s, 0)
        j = chain + 16 * i
        emit(j, j + 16 if i + 1 < len(ROWS) else 0, 0, key, a)
    # Stock 7E2C0C hashed bucket reader, with all rows in its single bucket.
    # 7E2D0C below exercises the real replacement of a registered full key.
    emit(task_map, buckets, 0, len(ROWS), 1)
    emit(buckets, chain, 0)
    owner_name, on, off, props = hint[1], hint[2], hint[3], hint[5]
    assert props[sid("off-task")] == ROWS[0][0]
    assert props[sid("off-sub-task")] == ROWS[0][1]
    assert sid(props[sid("off-task")] + "-" + props[sid("off-sub-task")]) == keys[0]

    for i, (_, leaf, _) in enumerate(ROWS):
        go(0x7E6D70, keys[i])
        assert reg() == sub + 0x100 * i
        go(0x7E6D70, sid(leaf))
        assert reg() == 0
    assert keys[2] != keys[3]

    # Same isolated owner/component services as P612. Current on-region
    # membership is real native cached SID; it is not the overlapping off-region.
    for pc in (noop, 0x70F848, 0x820D0, 0x158288, 0x577B1C):
        emit(pc, 0x38600000, 0x4E800020)
    emit(noop + 16, noop, 0xE17D38)
    for k in (0x128, 0xC4):
        emit(vplayer + k, noop + 16)
    primary = u(u(0xE105A8) - 32724)
    emit(primary, participant, 71)
    emit(participant, caster)
    emit(caster, vplayer)
    emit(caster + 56, 71)
    emit(caster + 300, current)
    emit(current + 12, current + 0x40)
    emit(current + 0x40, current + 12, 0, current + 0x80)
    emit(current + 0x84, on)
    go(0xF7D94, caster, on)
    assert reg() == 1
    go(0xF7D94, caster, off)
    assert reg() == 0
    emit(u(u(0xE106F4) - 32768), runtime)
    emit(runtime + 80, clock)
    emit(clock + 12, 10000)
    desc = {}
    for name, (flag, label, where, ctor) in {
        "On": (-32672, -32668, -32664, -32660),
        "Off": (-32688, -32684, -32680, -32676),
    }.items():
        desc[name] = u(toc + where)
        g.write(u(toc + flag), b"\x01")
        emit(desc[name], u(toc - 32708), u(toc + label), u(toc + ctor), sid(name), 5)
    g.write(template, messages[0x11B0:0x11B0 + 52])
    # Distinct owner already using the same HUD lane / same displayed text.
    emit(peer, peer + 0x40)
    emit(peer + 0x40 + 56, 32)
    emit(peer + 0x100, template, 0, 0, 0, 0, 0, sid("HINT_X_CLIMB"), sid("*hud-hint*"), peer, 32)
    emit(task, template, 0, 0, 0, 0, 0, sid("HINT_X_CLIMB"), sid("*hud-hint*"), handle, 31)
    emit(handle, owner)
    emit(component + 4, owner)

    def sample(key, original_phase, expected_off):
        g.write(owner, bytes(208))
        emit(owner, vtable)
        emit(owner + 48, handle)
        emit(owner + 56, 31)
        emit(owner + 64, requested)
        emit(owner + 100, key, on, off)  # +60 on-task remains 0 in the asset
        emit(owner + 140, sid("player"))
        g.write(owner + 164, b"\x01")
        emit(requested + 4, 0)
        g.write(manager, bytes(0x200))
        emit(manager + 44, peer + 0x100)
        emit(manager + 52, task)
        go(original_phase, component)
        wanted = desc["Off"] if expected_off else (desc["On"] if original_phase == 0xA4EF8 else 0)
        assert u(requested + 4) == wanted, (hex(original_phase), hex(key), wanted)
        assert u(manager + 52) == task
        assert u(manager + 44) == peer + 0x100
        if expected_off:
            assert g.read(owner + 201, 1) == b"\x01"
            go(0xA512C, component)
            assert u(manager + 52) == 0 and u(manager + 44) == peer + 0x100
        return "off" if expected_off else "unchanged"

    for s in [0, 1, 2, 3, 4]:
        emit(state, s)
        # Same chapter successor is deliberately already complete.
        emit(state + 0x80, 3)
        go(0x7E0C28, sub)
        assert reg() & 0xFF == (s == 3)
        results.append([s, "same chapter sibling state3",
                        sample(keys[0], 0xA4EF8, s == 3), sample(keys[0], 0xA6368, s == 3)])
    for i, j in [(2, 3), (3, 2)]:
        emit(state + 0x80 * i, 2)
        emit(state + 0x80 * j, 3)
        assert sample(keys[i], 0xA6368, False) == "unchanged"
    assert sample(sid(ROWS[0][1]), 0xA6368, False) == "unchanged"
    assert sample(sid("absent-node-absent-sub-task"), 0xA6368, False) == "unchanged"

    # Replace the exact map entry, not the caller's current task or property.
    emit(state, 3)
    replacement, word2 = sub + 0x800, state + 0x800
    g.write(replacement, raw[0x65D4:0x65D4 + 0x4C])
    emit(replacement + 28, word2)
    emit(word2, 2)
    go(0x7E2D0C, output, task_map, keys[0], replacement)
    go(0x7E6D70, keys[0])
    assert reg() == replacement
    assert sample(keys[0], 0xA6368, False) == "unchanged"
    emit(word2, 3)
    assert sample(keys[0], 0xA6368, True) == "off"

    # Explicit TurnOn is dispatched to the Off component before a later
    # common completion check. This does not reopen the task or clear word 3.
    emit(requested + 4, 0)
    emit(output, sid("turn-on"))
    go(0xA5338, component, output)
    assert u(requested + 4) == desc["On"] and u(word2) == 3
    emit(owner + 0x74, sid("HINT_X_CLIMB"), sid("*hud-hint*"))
    emit(owner + 0x88, sid("hint-tutorial"))
    emit(owner + 0xA0, 0xFFFFFFFF)
    g.ok("Z0,d45c4,4")
    go(0xA4A50, component, stop_at=0xD45C4)
    assert reg() == manager and int(g.cmd("p6"), 16) == sid("HINT_X_CLIMB")
    assert u(word2) == 3
    assert sample(keys[0], 0xA6368, True) == "off"
    return {"owner": owner_name, "native_key": f"{keys[0]:08X}", "other_keys": [f"{k:08X}" for k in keys[1:]],
            "states": results, "controls": ["same bare name, different full key", "unknown or unqualified",
                                         "replacement same key uses replacement state",
                                         "explicit TurnOn can request a row once; next On check is still Off"],
            "scope": "original stages, actual row keys with controlled published words; no game"}


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("elf", "museum_pak", "tasks", "messages"):
        p.add_argument(name, type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    a = p.parse_args()
    if not a.qemu:
        p.error("qemu-system-ppc64 is required")
    raw = a.tasks.read_bytes()
    messages = a.messages.read_bytes()
    assert sha256(raw).hexdigest() == TASKS and sha256(messages).hexdigest() == MSG_DIGEST
    hint = extract(a.museum_pak, INPUTS[1])
    print(json.dumps(run(a.elf, a.qemu, lambda *args: probe(*args, raw, hint, messages)), indent=2))
