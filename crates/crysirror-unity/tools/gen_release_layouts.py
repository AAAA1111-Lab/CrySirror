#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Extract standalone serialization fields for the Unity 5–2023 reader.

Usage: python3 gen_release_layouts.py /path/to/lzma.tpk > release.tsv
Input is UnityPy's versioned TypeTreeDumps database. See layouts/README.md.
Only class IDs, field types, names, ordering, sizes and alignment survive.
No editor trees, method bodies or assets are needed by the player.
"""
import hashlib
import io
import lzma
import struct
import sys
from pathlib import Path

SOURCE = "992f93470c19f43805cd443ce6b74c9d79e5d12ebae1c9b77112de73e909478c"
# Scene hierarchy, rendering, physics, animation, canvases, audio and managers.
# Script fields (114) must always come from the application.
CLASSES = (
    1, 4, 5, 11, 13, 19, 20, 21, 23, 28, 30, 33, 43, 45, 47, 49, 50, 54, 55,
    58, 60, 61, 64, 65, 66, 68, 72, 74, 78, 81, 82, 83, 84, 89, 91, 92, 94,
    95, 98, 102, 104, 108, 109, 111, 115, 116, 117, 124, 126, 128, 129, 131,
    132, 135, 136, 137, 141, 142, 143, 144, 146, 147, 149, 150, 154, 155, 157,
    182, 193, 199, 200, 212, 213, 222, 223, 224, 225, 241, 243, 245, 258,
    300, 310, 320, 328, 329, 330, 937362698, 2058629509, 2083052967,
)


def read_database(raw):
    if hashlib.sha256(raw).hexdigest() != SOURCE:
        raise ValueError("use the documented TypeTree database revision")
    # TPK v2, raw LZMA1 stream following the header and five property bytes.
    filters = [dict(id=lzma.FILTER_LZMA1, dict_size=1 << 25, lc=3, lp=0, pb=2)]
    data = lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=filters)
    stream = io.BytesIO(data.decompress(raw[25:]))

    def read(fmt="I"):
        record = struct.Struct("<" + fmt)
        values = record.unpack(stream.read(record.size))
        return values[0] if len(values) == 1 else values

    read("Q")
    stream.read(8 * read())
    classes = {}
    for _ in range(read()):
        class_id, count = read("iI")
        versions = classes[class_id] = []
        for _ in range(count):
            version = read("Q")
            root = None
            if read("B"):
                _, _, flags = read("HHB")
                if flags & 64:
                    read("H")
                if flags & 128:
                    root = read("H")
            versions.append((version, root))
    for _ in range(read()):
        read("Q")
        stream.read(4 * read())
    nodes = []
    for _ in range(read()):
        ty, name, size, _, _, flags, count = read("HHihBIH")
        nodes.append((ty, name, size, flags & 0x4000, [read("H") for _ in range(count)]))
    strings = []
    for _ in range(read()):
        length = read("B")
        if length >= 128:
            length = (length & 127) + (read("B") << 7)
        strings.append(stream.read(length).decode())
    assert not stream.read()
    return classes, nodes, strings


def release_fields(raw):
    classes, nodes, strings = read_database(raw)
    unique = {}

    def index(i):
        ty, name, size, align, children = nodes[i]
        row = (strings[ty], strings[name], size, align, *(index(c) for c in children))
        return unique.setdefault(row, len(unique))

    rules = []
    for cid in CLASSES:
        previous = -1
        base = (5 << 48) | (3 << 8) | 4  # 5.0.0f4
        # Collapse changes before our first release into its initial state.
        states = {max(base, v): t for v, t in classes[cid] if v >> 48 < 6000}
        for version, root in sorted(states.items()):
            field = -1 if root is None else index(root)
            if field != previous:
                rules.append((cid, version, field))
                previous = field
    for row in unique:
        yield "\t".join(map(str, row))
    yield "#versions"
    for cid, version, field in sorted(rules):
        stage = "abcfp"[(version >> 8) & 255]
        tag = f"{version >> 48}.{version >> 32 & 65535}.{version >> 16 & 65535}{stage}{version & 255}"
        yield f"{cid}\t{tag}\t{field}"


if __name__ == "__main__":
    print("\n".join(release_fields(Path(sys.argv[1]).read_bytes())))
