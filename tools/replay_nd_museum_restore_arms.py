#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Run BCAS20097's actual checkpoint reverse walk, end lambdas and task natives.

Pass a local EBOOT.elf and the local, unmodified tasks.bin and script-funcs.bin
from dc1. The synthetic guest has only this task module, script symbols for
the two task natives and 81A97A4C, empty task queues and no live actors.
Start at the 7E15D8 reverse walk called by 7E5058, with the two earlier
checkpoints marked done. 7E40B8 is queried independently after each walk.
Negative control: omit the four end callbacks in guest data, not code.
This is not an observation of retail gameplay or an operating save system.
"""
import argparse
from hashlib import sha256
from pathlib import Path
from struct import pack, unpack_from, pack_into
from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run
import json, shutil


def relocate(data, base):
    b = bytearray(data)

    def u(n):
        return unpack_from(">I", b, n)[0]

    n = u(8)
    assert b[:4] == b"DC00" and u(4) == 1
    for i in range(u(n)):
        off = u(n + 4 + i * 4)
        assert off + 4 <= n and u(off) <= n
        pack_into(">I", b, off, base + u(off))
    return b[:n]


def probe(elf, tasks, funcs, qemu):
    if (
        sha256(tasks).hexdigest()
        != "ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3"
        or sha256(funcs).hexdigest()
        != "8932411242aaa8d3abc955a8c8b81f2b5a2525b635974b8a5640caa2abb71c01"
    ):
        raise ValueError("expected BCAS20097 01.00 tasks.bin and script-funcs.bin")

    def fixture(g, u, execute):
        def put(p, *v):
            g.write(p, pack(">" + str(len(v)) + "I", *v))

        def m(a):
            return {u(a + 8 + i * 8): u(a + 12 + i * 8) for i in range(u(a + 4))}

        def entries(a):
            b = u(a + 4)
            return {u(b + i * 8): u(b + i * 8 + 4) for i in range(u(a))}

        reg = lambda r: int(g.cmd("p%x" % r), 16)
        t = 0x2300000
        f = 0x2400000
        g.write(t, relocate(tasks, t))
        g.write(f, relocate(funcs, f))
        toc = u(0xE108E4)
        vm = u(0xE0FF78)
        for i in [32752, 32684]:
            p = u(toc - i)
            put(p, p, p)
        script = 0x2500000
        head = u(vm - 32768)
        put(head, script, script)
        put(script, head, head, 1)
        put(script + 144, sid("tasks"))
        put(script + 184, u(t + 16))
        graph = m(u(t + 16))[sid("*task-graph*")]
        root = entries(u(graph))[sid("museum")]
        sub = entries(u(root + 24))
        for a in sub.values():
            put(a + 68, root)
        x = 0x2501000
        put(u(vm - 32164), x)
        put(x, x + 16, 3)
        wrapper = m(u(f + 16))[0x81A97A4C]
        put(
            x + 16,
            sid("task-find"),
            x + 64,
            0x81A97A4C,
            wrapper,
            sid("task-subnode-complete"),
            x + 72,
        )
        put(x + 64, 0x143358, 0xE17D38, 0x13F5E4, 0xE17D38)

        def a(s):
            return sub[sid("museum-courtyard-1-" + s)]

        def rec(s):
            return u(a(s) + 28)

        arms = ["start-ai", "lower-balcony-ai", "upper-balcony-ai", "gate-ai"]
        before = [
            "start",
            "first-guard-dead",
            "lower-balcony",
            "traversal-to-upper-balcony",
            "upper-balcony",
            "pre-gate",
            "gate",
            "open-gate",
        ]
        put(u(sub[sid("museum-storage-room")] + 28), 3)
        put(u(sub[sid("museum-catwalk")] + 28), 3)
        execute(0x7E4C50, sid("museum"), u(a("start-ai") + 4))
        assert reg(3) == a("start-ai")

        desc = u(toc - 32344)
        assert u(desc) == 0x7E6384
        output = []
        for callbacks in (True, False):
            if not callbacks:
                for n in ("start", "lower-balcony", "upper-balcony", "gate"):
                    assert u(a(n) + 0x3C)
                    put(a(n) + 0x3C, 0)
            for ix, name in enumerate(before):
                for n in arms + before:
                    put(rec(n), 0)
                execute(0x7E15D8, root, u(a(name) + 4), desc, 0, 1)
                status = [u(rec(n)) for n in arms]
                fore = [u(rec(n)) for n in before]
                ready = []
                for n in arms:
                    execute(0x7E40B8, a(n))
                    if reg(3):
                        ready.append(n)
                count = (0, 1, 1, 2, 2, 3, 3, 4)[ix] if callbacks else 0
                assert fore == [3] * ix + [0] * (len(before) - ix)
                assert status == [3] * count + [0] * (len(arms) - count)
                assert ready == arms[count : count + 1]
                output.append(
                    dict(
                        callbacks=callbacks,
                        checkpoint=name,
                        status=status,
                        eligible=ready,
                    )
                )
        return output

    return run(elf, qemu, fixture)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for n in ("elf", "tasks", "funcs"):
        p.add_argument(n, type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    opts = p.parse_args()
    if not opts.qemu:
        p.error("qemu-system-ppc64 is required")
    print(
        json.dumps(
            probe(
                opts.elf, opts.tasks.read_bytes(), opts.funcs.read_bytes(), opts.qemu
            ),
            indent=2,
        )
    )
