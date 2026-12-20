#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Prepare an explicit Application.Quit probe using the synthetic scenes."""
import argparse
from pathlib import Path
from lifecycle_smoke import build

FORMATS = {
    "5.5.6f1": 17,
    "5.6.2f1": 17,
    "5.6.7f1": 17,
    "2017.4.24f1": 17,
    "2018.2.21f1": 17,
    "2019.4.9f1": 21,
}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--version", choices=FORMATS, required=True)
    p.add_argument("--managed", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--mcs", default="mcs")
    args = p.parse_args()
    event_profiles = ("2018.2.21f1", "2019.4.9f1")
    defines = ["CRYS_QUIT_EVENTS"] if args.version in event_profiles else []
    if args.version.startswith("2019."):
        defines.append("CRYS_QUIT_EXIT_CODE")
    build(args.out.resolve(), args.managed.resolve(), args.version,
          FORMATS[args.version], 19, args.mcs, False,
          source=Path(__file__).with_name("LifecycleQuit.cs"), defines=defines,
          compile_refs=("System.Core.dll",) if defines else ())


if __name__ == "__main__":
    main()
