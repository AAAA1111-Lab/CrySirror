#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolated BCAS20097 task-failure probes, not a PS3 session.

Use the owner's EBOOT.elf and tasks.bin. Journal the outgoing task event
and replay it separately on the original task-manager vtable, with a
supplied live receiver. Test checkpoint eligibility and record retirement
on the decoded cart record. Do not emulate scheduler timing or world load.
"""
import argparse
import json
from pathlib import Path
import shutil
from struct import pack, unpack_from

from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def verify(elf, tasks, qemu):
    raw = checked(tasks, "ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3")
    cart = 0x67E8
    assert unpack_from(">I", raw, cart + 4)[0] == 0x66DF7F70
    record = unpack_from(">I", raw, cart + 0x1C)[0]
    resume = unpack_from(">I", raw, cart + 0x28)[0]

    def probe(g, u, execute):
        def emit(p, *words):
            g.write(p, pack(f">{len(words)}I", *words))

        def reg(n):
            return int(g.cmd(f"p{n:x}"), 16)

        log = 0x2370000
        out, receiver, manager = 0x2310000, 0x2311000, 0x2312000
        node, actor, state, location = 0x2320000, 0x2330000, 0x2340000, 0x2350000
        blr = 0x4E800020
        # Journal the event key (r4) instead of queueing it. Suppress logging.
        emit(0x7D0A34, blr)
        emit(0x825F0, 0x3D800237, 0x908C0000, blr)
        assert u(u(0xD9AC9C)) == 0x13F388
        execute(0x13F388, out, 0, 0)
        event = u(log)
        assert event == 0x17EE2AC8

        # Begin in an initialized state: handler 7E9530 calls 709014
        # to request Fail. Journal the descriptor and return false (do
        # not access an unrelated player instance in this control).
        emit(receiver + 4, manager)
        emit(manager, 0xD84CE8)
        toc = u(0xE108E8)
        desc = u(toc - 32512)
        g.write(u(toc - 32520), bytes([1]))
        assert u(u(toc - 32516)) == 0x4661696C  # Fail
        assert u(u(toc - 32508)) == 0x7E78EC
        emit(0x709014, 0x3D800237, 0x906C0004, 0x908C0008, 0x38600000, blr)
        execute(0x7E8970, receiver, log)
        assert (u(log + 4), u(log + 8)) == (manager, desc)

        # Original graph record; relocate only the pointers read by
        # these routines and supply an active state with no process.
        g.write(actor, raw[cart:cart + 0x4C])
        g.write(state, raw[record:record + 0x3C])
        g.write(location, raw[resume:resume + 0x70])
        emit(actor + 0x1C, state)
        emit(actor + 0x28, location)
        emit(actor + 0x44, node)
        emit(state, 2)
        execute(0x7E17B8, actor)
        assert reg(3) == actor
        # Suppress diagnostics, retire-process callback and reference
        # releases. Keep original flag tests and live record writes.
        for entry in [0x9239A0, 0x84A540, 0x923FBC, 0x7E2684, 0x70A3D0]:
            emit(entry, blr)
        flags = u(actor + 0x24)
        execute(0x7E27A8, actor, 0)
        assert u(state) == 0
        emit(state, 2)
        emit(actor + 0x24, flags | 0x1000)
        execute(0x7E27A8, actor, 0)
        assert u(state) == 2
        return dict(event=hex(event), handler="Fail", checkpoint=hex(u(actor + 4)),
                    flags=hex(flags), resume_flags=hex(u(location + 0x68)),
                    normal_status=0, supplied_persistent_status=2)

    return run(elf, qemu, probe)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("tasks", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 required")
    print(json.dumps(verify(**vars(args)), indent=2))


if __name__ == "__main__":
    main()
