#!/usr/bin/env python3
"""Build the cocos2d API profile tables from per-tag extractions.

Each final upstream release is one profile of one binding (`lua`, `jsb`,
`html5`, and `quick` for the quick-cocos2d-x 2.x fork). A profile is
exactly the API that release's scripts can call.
`cocos2d_profiles.py extract <out-dir>` runs cocos2d_api.py over every final
tag; `cocos2d_profiles.py build <out-dir> <crate-api-dir>` merges them into:

* `profiles.tsv`: index, binding, upstream tag, version.
* `<binding>.tsv`: class, member kind (`p` parent, `m` method, `s` static,
  `c` constant), name, and the profile indices that define it as ranges
  (`0-12,15`). Constants keep the newest value in a fifth column.
"""
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
X = os.path.join(ROOT, "local/reference/cocos2d-x")
JS = os.path.join(ROOT, "local/reference/cocos2d-js")
H5 = os.path.join(ROOT, "local/reference/cocos2d-html5")
QUICK = os.path.join(ROOT, "local/reference/quick-cocos2d-x")
# quick-cocos2d-x 2.x (github dualface/quick-cocos2d-x): its releases are
# these tags (2.2.1 and 2.2.3 only shipped as "-rc"); 2.2.5-plus followed
# 2.2.5 on a separate line and orders after it. stable-2.1.4-20130821
# supersedes the 20130808 tag of the same release.
QUICK_TAGS = {"stable-2.1.4-20130821": "2.1.4", "stable-2.1.5-20130827": "2.1.5", "2.2.1-rc": "2.2.1",
              "2.2.3-rc": "2.2.3", "2.2.4-release": "2.2.4", "2.2.5-release": "2.2.5",
              "2.2.5-plus-release": "2.2.5.1", "2.2.6-release": "2.2.6"}
FINAL = re.compile(r"alpha|beta|rc|RC|tizen|pre|FJ-Temp", re.I)


def tags(repo):
    if not os.path.isdir(repo):
        return []
    out = subprocess.run(["git", "-C", repo, "tag"], check=True, capture_output=True, text=True).stdout.split()
    return [t for t in out if not FINAL.search(t)]


def version(tag):
    """The release number of a tag: the last `x-N.N` or `vN.N` group."""
    if tag in QUICK_TAGS:
        return QUICK_TAGS[tag]
    found = re.findall(r"(?:x-|v)(\d+(?:\.\d+)+)", tag)
    if found:
        return found[-1]
    m = re.search(r"(\d+(?:\.\d+)+)", tag)
    return m.group(1) if m else "0"


def key(v):
    return [int(p) for p in v.split(".")]


def tree(repo, tag):
    return subprocess.run(["git", "-C", repo, "ls-tree", "-r", "--name-only", tag], check=True,
                          capture_output=True, text=True).stdout


def plan():
    jobs = []
    for tag in tags(X):
        names = tree(X, tag)
        v = version(tag)
        if re.search(r"tolua\+\+/.*\.pkg$", names, re.M) and key(v) < [3]:
            jobs.append(("lua", X, tag, "lua-pkg"))
        elif re.search(r"lua-bindings/auto/[^/]*\.cpp$", names, re.M):
            jobs.append(("lua", X, tag, "lua"))
        elif re.search(r"lua-bindings/auto/api/[^/]*\.lua$", names, re.M):
            jobs.append(("lua", X, tag, "lua-doc"))
        if re.search(r"js-bindings/(bindings/)?auto/[^/]*\.cpp$", names, re.M):
            jobs.append(("jsb", X, tag, "jsb"))
    have = {version(t) for b, _, t, _ in jobs if b == "jsb"}
    for tag in tags(JS):
        if version(tag) not in have and re.search(r"js-bindings/(bindings/)?auto/[^/]*\.cpp$", tree(JS, tag), re.M):
            jobs.append(("jsb", JS, tag, "jsb"))
    for tag in tags(H5):
        jobs.append(("html5", H5, tag, "html5"))
    if os.path.isdir(QUICK):
        for tag in QUICK_TAGS:
            jobs.append(("quick", QUICK, tag, "quick"))
    return jobs


def extract(out):
    os.makedirs(out, exist_ok=True)
    for binding, repo, tag, kind in plan():
        path = os.path.join(out, f"{binding}--{tag}.json")
        if os.path.exists(path):
            continue
        print(binding, tag, kind, flush=True)
        data = subprocess.run([sys.executable, os.path.join(HERE, "cocos2d_api.py"), repo, tag, kind],
                              check=True, capture_output=True).stdout
        with open(path + ".tmp", "wb") as f:
            f.write(data)
        os.replace(path + ".tmp", path)


def ranges(indices):
    out, start, prev = [], None, None
    for i in sorted(indices):
        if start is None:
            start = prev = i
        elif i == prev + 1:
            prev = i
        else:
            out.append(f"{start}-{prev}" if prev != start else f"{start}")
            start = prev = i
    if start is not None:
        out.append(f"{start}-{prev}" if prev != start else f"{start}")
    return ",".join(out)


def build(out, api):
    os.makedirs(api, exist_ok=True)
    loaded = []
    for name in os.listdir(out):
        if name.endswith(".json"):
            binding, tag = name[:-5].split("--", 1)
            loaded.append((binding, key(version(tag)), tag, os.path.join(out, name)))
    loaded.sort()
    rows = {}
    with open(os.path.join(api, "profiles.tsv"), "w") as f:
        f.write("# index\tbinding\ttag\tversion\n")
        for index, (binding, _, tag, path) in enumerate(loaded):
            f.write(f"{index}\t{binding}\t{tag}\t{version(tag)}\n")
            data = json.load(open(path))
            table = rows.setdefault(binding, {})
            for cls, entry in data["classes"].items():
                for kind, names in (("p", entry["parents"]), ("m", entry["methods"]), ("s", entry["static"])):
                    for n in names:
                        table.setdefault((cls, kind, n), [set(), ""])[0].add(index)
            for n, value in data["constants"].items():
                if not re.fullmatch(r"[A-Za-z_][\w.]*", n):
                    continue
                slot = table.setdefault(("", "c", n), [set(), ""])
                slot[0].add(index)
                slot[1] = " ".join(str(value).split())
    for binding, table in rows.items():
        with open(os.path.join(api, f"{binding}.tsv"), "w") as f:
            f.write("# class\tkind\tname\tprofiles\tvalue\n")
            for (cls, kind, n), (indices, value) in sorted(table.items()):
                f.write(f"{cls}\t{kind}\t{n}\t{ranges(indices)}" + (f"\t{value}" if kind == "c" else "") + "\n")


if __name__ == "__main__":
    {"extract": lambda: extract(sys.argv[2]), "build": lambda: build(sys.argv[2], sys.argv[3]),
     "plan": lambda: [print(*j[::2]) for j in plan()]}[sys.argv[1]]()
