#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: does replacing an NPC move wake the original script track?

Run with the local hash-checked EBOOT ELF. Execute both move issuers,
then the selected message receiver independently. No transport, string
formatting, world/timing, route selection or full scheduler is emulated.
See replay_nd_track_signals.py for the separate signal-queue probe.
"""
import json
from pathlib import Path
import shutil
import sys

from replay_nd_message_button import run


def probe(g, u, go):
    group, slot, skill, msg, arg, tracks, ctx_handle, actor, loc = [
        0x2310000 + i * 0x10000 for i in range(9)
    ]
    ctx = group + 88
    waiter = skill + 164
    g.word(slot, group)
    g.word(group + 48, slot)
    g.word(group + 56, 42)
    g.word(ctx_handle, slot)
    g.word(ctx_handle + 4, 42)
    g.word(ctx + 1072, 3)
    for i in range(3):
        g.word(ctx + 1080 + i * 36 + 8, tracks + 16 * i)
        g.word(tracks + 16 * i + 4, i)
    # Guest-only dependencies: no actor debug tracing, nav copy,
    # actor wakeup, or external clock. None supply the waiter.
    for pc in (0x2997C0, 0x292F4, 0x1B116C, 0x7DCACC):
        g.word(pc, 0x4E800020)

    def reg(r):
        return int(g.cmd(f"p{r:x}"), 16)

    def observe(pc, *args, at, hit=True):
        g.ok(f"Z0,{at:x},4")
        try:
            go(pc, *args, stop_at=at if hit else 0x2000100)
        finally:
            g.ok(f"z0,{at:x},4")

    def read_signal():
        return [g.read(reg(4), 8).split(b"\0")[0].decode(), reg(5)]

    def issue(fn, index, notify=False):
        observe(fn, skill, actor, loc, 0, 2, 2, ctx_handle, index, at=0x825F0, hit=notify)
        if notify:
            event, receiver, data = reg(4), reg(5), reg(6)
            assert event == 0x5FF6CFA9 and receiver == (slot << 32) | 42
            assert u(data + 12) == 3 and u(waiter + 20) == 0
            previous = u(data)
            # Return from the simulated message-transport boundary only.
            g.ok(f"P40={reg(67):016x}")
            g.cmd("c")
            assert reg(64) == 0x2000100
        assert u(waiter + 8) == slot and u(waiter + 12) == 42
        assert u(waiter + 16) == index and u(waiter + 20) & 0x40000000
        if notify:
            return event, previous

    results = []
    for first, second in ((0x29A170, 0x29A2C8), (0x29A2C8, 0x29A170)):
        for i in range(3):
            g.word(waiter + 20, 0)
            issue(first, i)
            replacement = (i + 1) % 3
            event, previous = issue(second, replacement, notify=True)
            assert previous == i
            # Reconstruct only the packet header, sender and typed arg
            # selected above. No acknowledgment/timing claim for delivery.
            g.word(msg + 32, arg)
            g.word(msg + 36, 0x10000)
            for code, sender, value, accepts in (
                (2, 1, i, False), (event, 0, i, False),
                (event, 1, 3, False), (event, 1, previous, True),
            ):
                g.word(msg, code)
                g.word(msg + 4, sender)
                g.word(arg, value)
                observe(0x7DD308, group, msg, at=0x7D8E1C, hit=accepts)
            received = read_signal()
            observe(0x7D8ED4, msg + 128, ctx + 1080 + i * 36, 0, at=0x7D8E1C)
            assert received == read_signal() == ["@~done", i]
            # A recycled process generation must not receive completion.
            g.word(group + 56, 43)
            observe(0x7BF860, waiter, at=0x825F0, hit=False)
            assert u(waiter + 20) == 0
            g.word(group + 56, 42)
            results.append(dict(replaced_by=hex(second), armed=replacement,
                                event=hex(event), done=received))
    return results


if __name__ == "__main__":
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu or len(sys.argv) != 2:
        raise SystemExit("Usage: replay_nd_move_wait.py EBOOT.elf (requires qemu-system-ppc64)")
    print(json.dumps(run(Path(sys.argv[1]), qemu, probe)))
