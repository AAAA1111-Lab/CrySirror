#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 menu dispatch and save-result routing, with synthetic offline service slots."""
import argparse
import json
import shutil
from pathlib import Path
from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run


def samples(g, u, go):
    toc = u(0xE10444)
    save = u(toc - 32472)
    menu, dialog = 0x2200000, 0x2210000
    g.word(menu + 1096, menu + 10240)
    g.word(menu + 2532, dialog)
    exits = (0x438680, 0x4387D0, 0x8C9E80, 0x8C9EDC, 0x436EA4)
    for pc in exits:
        g.ok(f"Z0,{pc:x},4")
    reg = lambda i: int(g.cmd(f"p{i:x}"), 16) & 0xFFFFFFFF
    dispatch = {}
    for name, result in (
        ("BUTTON_CONTINUE", 6),
        ("BUTTON_LOADGAME", 11),
        ("BUTTON_SAVEGAME", 9),
    ):
        go(0x435B84, menu, sid(name), 0, stop_at=0x438680)
        assert reg(4) == result, (name, reg(4))
        dispatch[name] = result
    go(0x435B84, menu, sid("BUTTON_GAMEROOT_RESTART"), 0, stop_at=0x4387D0)
    restart = [reg(4)] + [u(dialog + i) for i in (4, 44, 48, 52, 56, 60, 64, 68)]
    details = []
    for family in [9, 11]:
        g.word(menu + 1460, family)
        go(0x436E28, menu, 0, stop_at=0x8C9EDC)
        args = [reg(n) for n in range(4, 9)]
        assert args == [1 if family == 9 else 2, 12, 0, 0, 0xFFFFFFFF], args
        for owner in (0, 1):
            g.word(menu, owner)
            for status, ret in [(1, 0), (2, 2), (0, 1), (0, 3), (3, 2), (4, 2), (0, 2)]:
                # 8CA29C: query slot 2 (100-byte stride) without running I/O.
                g.word(save + 200 + 52, status)
                g.word(save + 200 + 68, ret)
                state = 1 if status in (1, 2) else 4 if status in (3, 4) else ret
                pc, kind = {
                    1: (0x436EA4, None),
                    2: (
                        (0x438680, 5)
                        if family == 9
                        else (0x8C9E80, 1)
                        if owner
                        else (0x4387D0, sid("PAGE_PROFILE"))
                    ),
                }.get(state, (0x438680, 12))
                go(0x436E28, menu, 1, stop_at=pc)
                if kind is not None:
                    assert reg(4) == kind, (family, owner, state, reg(4), kind)
                details.append([family, owner, status, ret, hex(pc), kind])
    # Distinguish a gameplay Start from message and movie input.
    pad = u(toc - 32624)
    head = u(u(0xE108E4) - 32752)
    lock = u(u(0xE108E0) - 32768)
    players = u(u(0xE1045C) - 32752)
    link, obj, mgr = 0x2220000, 0x2230000, 0x2240000
    g.word(head, link)
    g.word(link, head)
    g.word(link + 8, obj)
    g.word(obj + 64, mgr)
    g.word(players, 1)
    g.word(pad + 132, 0x3F800000)
    g.write(menu + 1528, bytes([1]))
    g.write(u(toc - 32464) + 28, bytes([0]))
    g.word(menu + 1460, 0)
    g.word(menu, 0)
    requests = []
    for controller in ["TaskManagerMessageDialog", "TaskManagerSinglePlayer"]:
        g.word(mgr + 4, sid(controller))
        for key in (0, 0x10, 0x20, 0x40, 0x1000):
            g.word(pad + 2068, key)
            for blocked in (0, 1):
                g.word(lock, blocked)
                expected = (
                    key == 0x1000
                    and not blocked
                    and controller != "TaskManagerMessageDialog"
                )
                go(0x436E28, menu, 1, stop_at=0x8C9EDC if expected else 0x436EA4)
                if expected:
                    args = [reg(n) for n in range(4, 9)]
                    assert args == [3, 0xFFFFFFFF, 0, 0, 0xFFFFFFFF], args
                requests.append([controller, key, blocked, expected])
    return {
        "pause_requests": requests,
        "actions": dispatch,
        "restart_dialog": [hex(x) for x in restart],
        "finished": details,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 required")
    print(json.dumps(run(args.elf, args.qemu, samples), indent=2))
