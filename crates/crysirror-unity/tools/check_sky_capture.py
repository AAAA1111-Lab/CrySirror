#!/usr/bin/env python3
"""Validate the 1100-frame AI Mono title, including the sky seen through the gate."""

import argparse
import json
from pathlib import Path

from PIL import Image, ImageStat


def check_image(path):
    with Image.open(path) as image:
        if image.size != (1920, 1080):
            raise ValueError(f"{path} requires a 1920×1080 capture")
        # Use patches away from foliage and the animated prompt. Individual
        # stars and small GPU rounding differences must not decide the test.
        def mean(box):
            return ImageStat.Stat(image.crop(box)).mean[:3]

        upper = mean((910, 14, 930, 34))
        lower = mean((920, 495, 940, 515))
        logo = mean((815, 187, 835, 247))
        if any(b < 75 or b - g < 10 for _, g, b in [upper, lower]):
            raise ValueError(f"missing blue sky in {path} at {upper} or {lower}")
        if lower[1] - upper[1] < 8:
            raise ValueError(f"flat sky in {path}")
        if min(logo) < 175:
            raise ValueError(f"missing title foreground in {path}")
        return upper, lower


def check_capture(folder):
    upper, lower = check_image(folder / "title.png")
    draws = (folder / "draw").read_text()
    if "sky_passes=2" not in draws or "imgTitle tex=AI_title_00_00" not in draws:
        raise ValueError(f"expected both camera passes and title in {folder}")
    stats = json.loads((folder / "run.json").read_text())["stats"]["programs"]
    if stats["errors"] or stats["draws"] < 2:
        raise ValueError(f"program submission failed in {folder} with {stats}")
    if any(
        "Enviro/ShadowCookie" in line and "copies its source" in line
        for line in (folder / "log").read_text().splitlines()
    ):
        raise ValueError(f"shadow material fell back to a copy in {folder}")
    print(folder, stats, "upper", upper, "gate", lower)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("captures", nargs="+", type=Path)
    for capture in parser.parse_args().captures:
        check_capture(capture)
