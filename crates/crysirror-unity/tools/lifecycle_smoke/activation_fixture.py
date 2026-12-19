#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Build an authored Win64 Mono scene-activation fixture, not a native Unity export."""
import argparse
from pathlib import Path
from lifecycle_smoke import build

FORMATS = {"2017.4.24f1": 17, "2018.2.21f1": 17, "2019.4.9f1": 21}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--version", choices=FORMATS, default="2019.4.9f1")
    p.add_argument("--managed", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--mcs", default="mcs")
    args = p.parse_args()
    build(args.out.resolve(), args.managed.resolve(), args.version,
          FORMATS[args.version], 19, args.mcs, False,
          source=Path(__file__).with_name("SceneActivation.cs"),
          compile_refs=("System.Core.dll",))


if __name__ == "__main__":
    main()
