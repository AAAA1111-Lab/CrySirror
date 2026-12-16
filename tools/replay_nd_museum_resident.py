#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 live vs restart actor dispatch; original task record, controlled handles.

Use: python3 tools/replay_nd_museum_resident.py EBOOT.elf tasks.bin [--roof]
Local PPU only. No actor allocator, retail streaming, or state injection into a game.
The branches, not a full scene or a graphics comparison, are under test.
"""
import json
import shutil
import sys
from hashlib import sha256
from pathlib import Path
from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run
from replay_nd_museum_restore_arms import relocate


def probe(elf, data, roof=False):
    if sha256(data).hexdigest() != "ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3":
        raise ValueError("unexpected tasks.bin")

    def fixture(g, u, execute):
        base, manager, handle, hero, buddy = 0x2300000, 0x2400000, 0x2401000, 0x2402000, 0x2403000
        g.write(base, relocate(data, base))
        target = base + (0x6834 if roof else 0x6964)
        assert u(target + 4) == sid("museum-rooftops-vista" if roof else "museum-courtyard-2-start")
        assert u(u(target + 64) + 4) == sid("TaskManager")
        # D849C8 is the process table. D849A8 is its separate event adapter.
        vt = 0xD849C8
        assert [u(u(vt + off)) for off in (0x10, 0x78, 0x80, 0xA4)] == [
            0x7EB9D8, 0x7E98F8, 0x7EBD6C, 0x7EBC30
        ]
        g.word(manager, vt)
        g.word(manager + 88, target)
        cont = u(target + 40)
        suffix = "museum-rooftops-vista-1" if roof else "courtyard-2-start-1"
        assert u(cont + 104) == (0x42 if roof else 0x52) and u(cont + 4) == sid("continue-player-" + suffix)
        assert u(cont + 76) == sid("continue-flynn-" + suffix)
        # Actor instance type, not the role name or continue-spawner ID.
        flynn_type = 0xCB383C80
        player = u(u(0xE105A8) - 32724)
        registry = u(u(0xE108E8) - 32676)
        g.word(registry, 1)
        g.word(registry + 16, handle + 4)
        g.word(registry + 20, 73)
        g.word(player + 4, 17)
        g.word(handle, hero)
        g.word(handle + 4, buddy)
        cases = {}
        for pc in (0x7E9944, 0x7E9E18, 0x7E7FE0):
            g.ok(f"Z0,{pc:x},4")
        for label, owner, serial in (("active", handle, 17), ("stale", handle, 18), ("absent", 0, 17)):
            g.word(player, owner)
            g.word(hero + 56, serial)
            execute(0x7E98F8, manager, stop_at=0x7E9944 if label == "active" else 0x7E9E18)
            cases["player_" + label] = "keep" if label == "active" else "dispatch_continue"
        for label, typ, serial in (("active", flynn_type, 73), ("stale", flynn_type, 74),
                                   ("other", sid("player"), 73)):
            g.word(buddy + 40, typ)
            g.word(buddy + 56, serial)
            execute(0x7E7F18, cont + 72, flynn_type, 0, 0, 0, 0, 0,
                    stop_at=0x2000100 if label == "active" else 0x7E7FE0)
            if label == "active":
                assert int(g.cmd("p3"), 16) == buddy
            cases["flynn_" + label] = "keep" if label == "active" else "lookup_continue"
        return cases

    return run(elf, shutil.which("qemu-system-ppc64"), fixture)


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4) or len(sys.argv) == 4 and sys.argv[3] != "--roof":
        raise SystemExit(__doc__)
    print(json.dumps(probe(Path(sys.argv[1]), Path(sys.argv[2]).read_bytes(), len(sys.argv) == 4)))
