#!/usr/bin/env python3
"""Build the TyranoScript tag profile tables from the upstream history.

A TyranoScript release is one profile: the tags its `kag.tag*.js` files
define, each with its required (`vital`) and default (`pm`) parameters.
The release number is the one `readme.txt` announces ("Ver4.50"); its
profile is taken at the newest commit on any branch whose readme still
announces it, among the commits dated before a later release was first
announced (merged branches carry stale readmes), except for the newest
two lines (5.20 is maintained beside 6.x).

`tyrano_profiles.py build <crate-api-dir>` writes:

* `profiles.tsv`: index, version, commit, commit date.
* `tags.tsv`: tag, source file, profile ranges (`0-12,15`), vital
  parameters (comma separated), default parameters as JSON. A tag whose
  definition changed has one row per distinct definition.

The upstream clone is local/reference/tyranoscript
(github.com/ShikemokuMK/tyranoscript).
"""
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
REPO = os.path.join(ROOT, "local/reference/tyranoscript")
TAG_DEF = re.compile(r"""^[ \t]*\(?tyrano\.plugin\.kag\.tag(?:\.([A-Za-z_][\w]*)|\[["'](\w+)["']\])\s*=\s*\{""", re.M)
# `tag.freelayer = tyrano.plugin.kag.tag.freeimage;`
TAG_ALIAS = re.compile(r"""^tyrano\.plugin\.kag\.tag\.([A-Za-z_]\w*)\s*=\s*tyrano\.plugin\.kag\.tag\.([A-Za-z_]\w*)\s*;""", re.M)
VER = re.compile(rb"Ver *([0-9]+\.[0-9]+[a-z]?)")


def git(*args, text=True):
    return subprocess.run(["git", "-C", REPO, *args], check=True, capture_output=True, text=text).stdout


def readme_version(commit):
    try:
        raw = git("show", f"{commit}:readme.txt", text=False)
    except subprocess.CalledProcessError:
        return None
    m = VER.search(raw)
    return m.group(1).decode() if m else None


def releases():
    """{version: (commit, date)} at the newest commit announcing it."""
    seen = []
    for line in git("log", "--all", "--format=%h %ct %ad", "--date=short").splitlines():
        commit, stamp, date = line.split()
        v = readme_version(commit)
        if v:
            seen.append((int(stamp), v, commit, date))
    first = {}
    for stamp, v, _, _ in seen:
        first[v] = min(stamp, first.get(v, stamp))
    order = sorted(first, key=key)
    out = {}
    for stamp, v, commit, date in sorted(seen, reverse=True):
        i = order.index(v)
        later = [first[w] for w in order[i + 1:]] if i < len(order) - 2 else []
        if v not in out and all(stamp < f for f in later):
            out[v] = (commit, date)
    return out


def key(v):
    m = re.match(r"(\d+)\.(\d+)([a-z]?)", v)
    return (int(m.group(1)), int(m.group(2)), m.group(3))


def matching(src, start):
    """Index just past the brace block opening at `start` (strings and
    comments skipped)."""
    depth, i, n = 0, start, len(src)
    while i < n:
        c = src[i]
        if c in "\"'`":
            q = c
            i += 1
            while i < n and src[i] != q:
                i += 2 if src[i] == "\\" else 1
        elif src.startswith("//", i):
            i = src.find("\n", i)
            if i < 0:
                return n
        elif src.startswith("/*", i):
            i = src.find("*/", i) + 1
            if i <= 0:
                return n
        elif c in "{[(":
            depth += 1
        elif c in "}])":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return n


def top_level(body, name):
    """The source of property `name` at depth one of an object literal."""
    depth, i, n = 0, 0, len(body)
    while i < n:
        c = body[i]
        if c in "\"'`":
            q = c
            i += 1
            while i < n and body[i] != q:
                i += 2 if body[i] == "\\" else 1
        elif body.startswith("//", i):
            i = body.find("\n", i)
            if i < 0:
                return None
            continue
        elif body.startswith("/*", i):
            i = body.find("*/", i) + 2
            continue
        elif c in "{[(":
            if depth == 1 and c in "{[":
                pass
            depth += 1
        elif c in "}])":
            depth -= 1
        elif depth == 1:
            m = re.match(r"(?:\"%s\"|'%s'|%s)\s*:\s*" % (name, name, name), body[i:])
            if m and not re.match(r"[\w$]", body[i - 1]):
                j = i + m.end()
                if body[j] in "{[":
                    return body[j:matching(body, j)]
                end = j
                while end < n and body[end] not in ",}\n":
                    end += 1
                return body[j:end]
        i += 1
    return None


def literal(src):
    """A JS literal of a `pm`/`vital` value as JSON-compatible data; other
    expressions are kept as their source text prefixed with `=`."""
    s = src.strip()
    if s.startswith(("'", '"', "`")) and s.endswith(s[0]) and len(s) >= 2:
        body = s[1:-1]
        return body.replace("\\" + s[0], s[0]).replace("\\\\", "\\")
    if re.fullmatch(r"-?\d+(\.\d+)?", s):
        return s
    if s in ("true", "false"):
        return s
    if s in ("undefined", "null"):
        return None
    return "=" + s


def split_items(src):
    """Top-level comma separated items of an object/array literal body."""
    items, depth, cur, i = [], 0, "", 0
    while i < len(src):
        c = src[i]
        if c in "\"'`":
            q, j = c, i + 1
            while j < len(src) and src[j] != q:
                j += 2 if src[j] == "\\" else 1
            cur += src[i:j + 1]
            i = j + 1
            continue
        if src.startswith("//", i):
            j = src.find("\n", i)
            i = len(src) if j < 0 else j
            continue
        if src.startswith("/*", i):
            j = src.find("*/", i)
            i = len(src) if j < 0 else j + 2
            continue
        if c in "{[(":
            depth += 1
        elif c in "}])":
            depth -= 1
        if c == "," and depth == 0:
            items.append(cur)
            cur = ""
        else:
            cur += c
        i += 1
    if cur.strip():
        items.append(cur)
    return [x.strip() for x in items if x.strip()]


def tags_at(commit):
    files = [f for f in git("ls-tree", "-r", "--name-only", commit, "tyrano/plugins/kag/").split()
             if re.search(r"/kag\.tag[\w]*\.js$", f)]
    out = {}
    for f in files:
        src = git("show", f"{commit}:{f}")
        for m in TAG_DEF.finditer(src):
            name = m.group(1) or m.group(2)
            body = src[m.end() - 1:matching(src, m.end() - 1)]
            vital = top_level(body, "vital")
            vital = [literal(x) for x in split_items(vital[1:-1])] if vital and vital.startswith("[") else []
            pm = top_level(body, "pm")
            params = {}
            if pm and pm.startswith("{"):
                for item in split_items(pm[1:-1]):
                    km = re.match(r"(?:\"([^\"]*)\"|'([^']*)'|([\w$]+))\s*:\s*(.*)$", item, re.S)
                    if km:
                        params[km.group(1) or km.group(2) or km.group(3)] = literal(km.group(4))
            out[name] = (os.path.basename(f), tuple(v for v in vital if v), json.dumps(params, ensure_ascii=False, separators=(",", ":")))
        for m in TAG_ALIAS.finditer(src):
            if m.group(2) in out:
                out[m.group(1)] = out[m.group(2)]
    return out


def ranges(idx):
    idx = sorted(idx)
    out, start = [], None
    for i, v in enumerate(idx):
        if start is None:
            start = v
        if i + 1 == len(idx) or idx[i + 1] != v + 1:
            out.append(str(start) if start == v else f"{start}-{v}")
            start = None
    return ",".join(out)


def build(api):
    rel = releases()
    versions = sorted(rel, key=key)
    os.makedirs(api, exist_ok=True)
    rows = {}
    with open(os.path.join(api, "profiles.tsv"), "w") as p:
        p.write("# index\tversion\tcommit\tdate\n")
        for i, v in enumerate(versions):
            commit, date = rel[v]
            p.write(f"{i}\t{v}\t{commit}\t{date}\n")
            for name, d in tags_at(commit).items():
                rows.setdefault((name, d), []).append(i)
    with open(os.path.join(api, "tags.tsv"), "w") as t:
        t.write("# tag\tfile\tprofiles\tvital\tpm\n")
        for (name, (f, vital, pm)), idx in sorted(rows.items(), key=lambda r: (r[0][0], min(r[1]))):
            t.write(f"{name}\t{f}\t{ranges(idx)}\t{','.join(vital)}\t{pm}\n")


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] != "build":
        sys.exit(__doc__)
    build(sys.argv[2])
