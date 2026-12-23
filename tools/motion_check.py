"""Check the animations in the real app (app/src/motion.rs).

    cargo build -p app --target-dir target/shot
    python tools/motion_check.py [--keep folder] [name ...]

Each case plays a key script twice with motion slowed down, once photographed
half-way and once at the end, and once without motion. Half-way must look
different from the end, the end must look the same as without motion, and the
boxes of the regions must be the same in all three: motion is only drawn.
Then an untouched window with motion on must not draw all the time.

It opens real windows (not shown, see hidden.py). Not part of CI.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageChops

import hidden

ROOT = Path(__file__).resolve().parent.parent
EXE = ROOT / "target/shot/debug" / ("vnomen.exe" if os.name == "nt" else "vnomen")
REPORT = "tests/shots/report.vnomen"
CLICK = "{move:440,210}{press:440,210}{release:440,210}{wait}{esc}{wait}{esc}"

# name: (worksheet, keys, frames after the last key for the half-way picture)
CASES = {
    "glide": (REPORT, CLICK + "{!fsa}", 14),
    "undo": (REPORT, CLICK + "{del}{wait}{wait}{!undo}", 6),
    "delete": (REPORT, CLICK + "{del}", 6),
    "dialog": (REPORT, "{!pagesetup}", 6),
    "help": (REPORT, "{!help}", 6),
    "file": (REPORT, "{!file}", 4),
    "zoom": (REPORT, "{!zoomin}", 2),
    "result": (REPORT, "{dclick:440,210}{end}+1 m{esc}{wait}{esc}", 12),
    "plot": ("tests/shots/log_plot.vnomen",
             "{move:300,500}{press:300,500}{release:300,500}{wait}{!plotzoom}", 8),
}
SLOW = 4


def play(name, out, motion, late):
    sheet, keys, half = CASES[name]
    # a step is a token or a character
    steps = len(re.findall(r"\{[^}]*\}|.", keys))
    env = {k: v for k, v in os.environ.items() if not k.startswith("VNOMEN_")}
    env |= {
        "VNOMEN_OPEN": str(ROOT / sheet),
        "VNOMEN_STEPS": "1",
        "VNOMEN_KEYS": keys,
        "VNOMEN_SHOT_FRAME": str(3 + 3 * steps + (700 if late and motion else 240 if late else half)),
        "VNOMEN_SCREENSHOT": str(out),
        "VNOMEN_RECTS": str(out.with_suffix(".json")),
    }
    if motion:
        env["VNOMEN_MOTION"] = str(SLOW)
    subprocess.run([EXE], env=env, timeout=90, capture_output=True, check=False)
    return Image.open(out).convert("RGB"), json.loads(out.with_suffix(".json").read_text())


def differ(a, b):
    """Pixels that are clearly different."""
    # not the time the calculation took (status bar), nor the scroll bar, which
    # like the outline under the pointer goes with the real mouse of this PC
    area = (0, 0, a.width - 20, a.height - 34)
    a, b = a.crop(area), b.crop(area)
    d = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > 8 else 0)
    return d.histogram()[255]


def same(r1, r2):
    return r1.keys() == r2.keys() and all(
        abs(a - b) < 0.1 for k in r1 for a, b in zip(r1[k], r2[k])
    )


def case(name, folder):
    half, r1 = play(name, folder / f"{name}-half.png", True, False)
    end, r2 = play(name, folder / f"{name}-end.png", True, True)
    still, r3 = play(name, folder / f"{name}-still.png", False, True)
    moved, left = differ(half, end), differ(end, still)
    bad = []
    if moved < 40:
        bad.append("nothing moves half-way")
    if left > 40:
        bad.append("the end is not the same as without motion")
    if not same(r2, r3) or (name != "zoom" and not same(r1, r3)):
        bad.append("the boxes of the regions differ")
    return name, bad, f"{moved} px half-way, {left} px at the end"


def idle():
    """Frames per second of a window nobody touches."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("VNOMEN_")}
    env |= {"VNOMEN_MOTION": "1", "VNOMEN_FPS": "1"}
    p = subprocess.Popen([EXE, ROOT / REPORT], env=env, stderr=subprocess.PIPE, text=True)
    time.sleep(14)
    p.kill()
    return [int(n) for n in re.findall(r"(\d+) frames/s", p.communicate()[1])]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("names", nargs="*")
    ap.add_argument("--keep", type=Path)
    args = ap.parse_args()
    failed = False
    with tempfile.TemporaryDirectory() as tmp:
        folder = args.keep or Path(tmp)
        folder.mkdir(parents=True, exist_ok=True)
        with ThreadPoolExecutor(3) as pool:
            for name, bad, note in pool.map(lambda n: case(n, folder), args.names or CASES):
                failed |= bool(bad)
                print(f"{name:10} {'FAILED: ' + '; '.join(bad) if bad else 'ok'}  ({note})", flush=True)
    if not args.names:
        frames = idle()
        # the log speaks once a second only while frames are drawn
        busy = len(frames) > 6 or any(n > 20 for n in frames[4:])
        failed |= busy
        print(f"{'idle':10} {'FAILED' if busy else 'ok'}  (frames/s: {frames})")
    return failed


if __name__ == "__main__":
    hidden.rerun()
    sys.exit(main())
