"""Compare two outputs from framework_icall_inventory without normalizing overloads."""

import argparse
import csv
from pathlib import Path


def inventory(folder: Path, version: str):
    path = folder / f"{version}.tsv"
    rows = {}
    with path.open(encoding="utf-8", newline="") as data:
        for module, mvid, token, state in csv.reader(data, delimiter="\t"):
            if (module, mvid, token, state) == ("module", "mvid", "token", "binding"):
                continue
            key = (module, mvid, token)
            if key in rows or state not in ("candidate", "unbound"):
                raise ValueError(f"{path}: unexpected or duplicate row {key} {state}")
            rows[key] = state
    missing = (folder / f"{version}.missing").read_text(encoding="utf-8").splitlines()
    count = sum(status == "unbound" for status in rows.values())
    if not rows or len(missing) != count:
        raise ValueError(f"{path}: found {count} unbound rows, {len(missing)} names")
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("result", type=Path)
    parser.add_argument("--version", default="2018.2.21f1")
    parser.add_argument("--require-zero", action="store_true")
    args = parser.parse_args()
    before = inventory(args.reference, args.version)
    after = inventory(args.result, args.version)
    changed = before.keys() ^ after.keys()
    if changed:
        raise SystemExit(f"{len(changed)} changed MethodDef identities, first {min(changed)}")
    regressions = sum(before[k] == "candidate" and v != "candidate" for k, v in after.items())
    prior = sum(v == "unbound" for v in before.values())
    current = sum(v == "unbound" for v in after.values())
    print(f"{args.version} same {len(after)} module/MVID/token identities, "
          f"unbound {prior} -> {current}, regressions {regressions}")
    if regressions or (args.require_zero and current):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
