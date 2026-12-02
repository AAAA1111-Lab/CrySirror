#!/usr/bin/env python3
"""Pack the framework scripts each release ships inside its runtime, MIT
licensed, for games whose package relies on them:

* `lua`: `scripting/lua/script` (2.x), `cocos/scripting/lua-bindings/script`
  (3.x/4.0) of cocos2d-x.
* `jsb`: `frameworks/js-bindings/bindings/script` of cocos2d-js 3.0–3.6.1
  and `cocos/scripting/js-bindings/script` of cocos2d-x 3.7+, served as
  `script/...` (the path `jsb_boot.js` and `jsb.js` require).

`cocos2d_scripts.py <lua|jsb> <profiles.tsv> <out.pack>` (repositories under
local/reference: cocos2d-x, cocos2d-js)

Pack format (the whole file is zlib-compressed):
  b"CCLS1\\n"
  u32 index length, index text: "T\\t<tag>" lines, each followed by
      "<relative path>\\t<blob number>" lines
  u32 blob count, then per blob: u32 length, bytes
All integers little-endian. Blobs are deduplicated by git object id.
"""
import re
import struct
import subprocess
import sys
import zlib

import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REF = os.path.join(ROOT, "local/reference")
DIRS = {"lua": ("scripting/lua/script/", "cocos/scripting/lua-bindings/script/"),
        "jsb": ("frameworks/js-bindings/bindings/script/", "cocos/scripting/js-bindings/script/")}
EXT = {"lua": ".lua", "jsb": ".js"}


def git(repo, *args, data=None):
    return subprocess.run(["git", "-C", repo, *args], input=data, check=True, capture_output=True).stdout


def main(binding, profiles, out):
    tags = [l.split("\t")[2] for l in open(profiles) if f"\t{binding}\t" in l]
    index, shas, owner = [], [], {}
    for tag in tags:
        repo = os.path.join(REF, "cocos2d-js" if tag.startswith("Cocos2d-JS") else "cocos2d-x")
        listing = git(repo, "ls-tree", "-r", tag, "--", *DIRS[binding]).decode().splitlines()
        rows = []
        for line in listing:
            meta, path = line.split("\t", 1)
            _, kind, sha = meta.split()
            # The remote debugger server is not part of a game's runtime.
            if kind != "blob" or not path.endswith(EXT[binding]) or "/debugger/" in path or path.endswith("jsb_debugger.js"):
                continue
            rel = next(path[len(d):] for d in DIRS[binding] if path.startswith(d))
            rows.append(("script/" + rel if binding == "jsb" else rel, sha))
            owner.setdefault(sha, repo)
        if not rows:
            continue
        index.append(f"T\t{tag}")
        for rel, sha in sorted(rows):
            if sha not in shas:
                shas.append(sha)
            index.append(f"{rel}\t{shas.index(sha)}")
        print(tag, len(rows), file=sys.stderr)
    contents = []
    for sha in shas:
        blob = git(owner[sha], "cat-file", "--batch", data=(sha + "\n").encode())
        end = blob.index(b"\n")
        size = int(blob[:end].split()[2])
        contents.append(blob[end + 1:end + 1 + size])
    text = ("\n".join(index) + "\n").encode()
    body = b"CCLS1\n" + struct.pack("<I", len(text)) + text + struct.pack("<I", len(contents))
    body += b"".join(struct.pack("<I", len(c)) + c for c in contents)
    open(out, "wb").write(zlib.compress(body, 9))
    print(f"{len(contents)} blobs, {len(body)} bytes, packed {len(zlib.compress(body, 9))}", file=sys.stderr)


if __name__ == "__main__":
    main(*sys.argv[1:4])
