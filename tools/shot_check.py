"""Screenshot tests: run the app on fixed worksheets and compare with stored results.

Each case opens a worksheet (or types keys into a new one) through the app's
screenshot mode (app/src/shot.rs), then checks:
  - the box of every region on the page (VNOMEN_RECTS), which must match within
    a point: layout changes show up here, on any machine;
  - the picture of the window, which may differ only in a few pixels: drawing
    changes show up here. Fonts, GPUs and screens differ between machines, so
    the pictures are kept on this PC only (not in git): the first run on a PC
    stores them. Refresh both with --update after a change you meant.

Usage (from the repository folder, after building the app):
    cargo build -p app --target-dir target/shot
    python tools/shot_check.py              # compare
    python tools/shot_check.py --update     # store the current results
    python tools/shot_check.py --exe path/to/vnomen.exe beam

Stored results live in tests/shots/. Needs Pillow (pip install pillow).
Not part of CI: it opens real windows (not shown, see hidden.py).
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageChops

import hidden

ROOT = Path(__file__).resolve().parent.parent
STORED = ROOT / "tests" / "shots"

# name → environment for the app (on top of VNOMEN_SCREENSHOT and VNOMEN_RECTS)
CASES = {
    "beam": {"VNOMEN_OPEN": "examples/beam.vnomen"},
    "rc_beam_smf": {"VNOMEN_OPEN": "examples/rc_beam_smf.vnomen"},
    "rc_column_aci": {"VNOMEN_OPEN": "examples/rc_column_aci.vnomen"},
    "introduction": {"VNOMEN_OPEN": "examples/introduction.vnomen", "VNOMEN_TAB": "help"},
    "frame_seismic": {"VNOMEN_OPEN": "examples/frame_seismic.vnomen"},
    "retaining_wall": {"VNOMEN_OPEN": "examples/retaining_wall.vnomen"},
    "beam_dark": {"VNOMEN_OPEN": "examples/beam.vnomen", "VNOMEN_DARK": "1"},
    "typing": {"VNOMEN_KEYS": "M:=12 kN*5 m/4{right}{enter}M=kN*m{enter}x^2{right}+1/2"},
    "lone_unit": {"VNOMEN_OPEN": "tests/shots/lone_unit.vnomen"},
    # headings, answers with units and checks in a table; one check fails
    "table": {"VNOMEN_OPEN": "tests/shots/table.vnomen"},
    # checks (OK, NOT OK, a chain), header and footer in page view, axes with units
    "report": {"VNOMEN_OPEN": "tests/shots/report.vnomen", "VNOMEN_PAGES": "1"},
    # a log-log plot with a second y-axis and named points
    "log_plot": {"VNOMEN_OPEN": "tests/shots/log_plot.vnomen"},
    # definitions of another worksheet: a function, a variable and a unit
    "include": {"VNOMEN_OPEN": "tests/shots/include.vnomen"},
    # the status bar's "Fix 2 units shown alone", clicked
    "lone_unit_fixed": {"VNOMEN_OPEN": "tests/shots/lone_unit.vnomen", "VNOMEN_KEYS": "{!fixunits}"},
    # a dialog in front of the page, a window beside it, a tab too wide for the window
    "page_setup": {"VNOMEN_OPEN": "tests/shots/report.vnomen", "VNOMEN_KEYS": "{!pagesetup}", "VNOMEN_SHOT_FRAME": "60"},
    "names": {"VNOMEN_OPEN": "tests/shots/report.vnomen", "VNOMEN_KEYS": "{!names}", "VNOMEN_SHOT_FRAME": "60"},
    "small_file": {"VNOMEN_OPEN": "examples/beam.vnomen", "VNOMEN_TAB": "file", "VNOMEN_FILE_PAGE": "settings", "VNOMEN_ZOOM": "2.0"},
    "small_pdf": {"VNOMEN_OPEN": "examples/beam.vnomen", "VNOMEN_PRINT": "1", "VNOMEN_ZOOM": "2.0", "VNOMEN_SHOT_FRAME": "60"},
    # page view, half typed near the right margin: neither the region being typed nor
    # the one that has an error because of it may move (their notes reach past the margin)
    "page_typing": {"VNOMEN_OPEN": "tests/shots/page_edge.vnomen", "VNOMEN_PAGES": "1", "VNOMEN_STEPS": "1", "VNOMEN_SHOT_FRAME": "110",
        "VNOMEN_KEYS": "{dclick:277,210}{end}+zz_name{esc}{esc}{new:600,120}long_name+3{wait}{wait}"},
    # right-click menus: five regions selected, and a table with a submenu open
    "menu_align": {"VNOMEN_OPEN": "tests/shots/report.vnomen", "VNOMEN_STEPS": "1", "VNOMEN_SHOT_FRAME": "75",
        "VNOMEN_KEYS": "{move:212,185}{press:212,185}{move:300,350}{move:500,470}{release:500,470}{wait}{rclick:260,340}{wait}{wait}"},
    "menu_table": {"VNOMEN_OPEN": "tests/shots/table.vnomen", "VNOMEN_STEPS": "1", "VNOMEN_SHOT_FRAME": "75", "VNOMEN_DARK": "1",
        "VNOMEN_KEYS": "{rclick:330,271}{wait}{wait}{move:389,391}{wait}{wait}{wait}"},
    # the page grown to the right, and what is there
    "beyond": {"VNOMEN_OPEN": "tests/shots/beyond.vnomen", "VNOMEN_CANVAS_ZOOM": "0.5"},
    # fonts of the axis titles and numbers: usual, large, small
    "plot_fonts": {"VNOMEN_OPEN": "tests/shots/plot_fonts.vnomen", "VNOMEN_CANVAS_ZOOM": "0.6"},
    "surfaces": {"VNOMEN_OPEN": "tests/shots/surfaces.vnomen"},
    # sub- and superscripts in text: line spacings, sizes, on their own, wrapped
    "scripts": {"VNOMEN_OPEN": "tests/shots/scripts.vnomen"},
    "sums": {"VNOMEN_OPEN": "tests/shots/sums.vnomen"},
    "narrow": {"VNOMEN_OPEN": "examples/beam.vnomen", "VNOMEN_TAB": "units", "VNOMEN_ZOOM": "1.5"},
}

BOX_TOLERANCE = 1.0  # points
PIXEL_THRESHOLD = 40  # a channel differing by more than this counts as changed
CHANGED_PIXELS_ALLOWED = 0.005  # share of the picture


def run_case(exe: Path, name: str, out: Path) -> tuple[Path, Path]:
    png, rects = out / f"{name}.png", out / f"{name}.json"
    env = {k: v for k, v in os.environ.items() if not k.startswith("VNOMEN_")}
    env.update(CASES[name])
    if "VNOMEN_OPEN" in env:
        env["VNOMEN_OPEN"] = str(ROOT / env["VNOMEN_OPEN"])
    env["VNOMEN_SCREENSHOT"] = str(png)
    env["VNOMEN_RECTS"] = str(rects)
    subprocess.run([str(exe)], env=env, cwd=ROOT, timeout=180, check=True)
    if not png.exists() or not rects.exists():
        raise RuntimeError(f"{name}: the app wrote no screenshot")
    return png, rects


def boxes(path: Path) -> list[list[float]]:
    # region ids depend on load order, so compare the boxes, sorted
    return sorted(json.loads(path.read_text()).values())


def compare_boxes(got: Path, want: Path) -> str | None:
    a, b = boxes(got), boxes(want)
    if len(a) != len(b):
        return f"{len(a)} regions, expected {len(b)}"
    for x, y in zip(a, b):
        if any(abs(p - q) > BOX_TOLERANCE for p, q in zip(x, y)):
            return f"region box {x} expected {y}"
    return None


def compare_pictures(got: Path, want: Path, diff_to: Path) -> str | None:
    a, b = Image.open(got).convert("RGB"), Image.open(want).convert("RGB")
    if a.size != b.size:
        return f"picture is {a.size[0]}x{a.size[1]}, expected {b.size[0]}x{b.size[1]}"
    diff = ImageChops.difference(a, b)
    mask = diff.convert("L").point(lambda v: 255 if v > PIXEL_THRESHOLD else 0)
    changed = mask.histogram()[255] / (a.size[0] * a.size[1])
    if changed > CHANGED_PIXELS_ALLOWED:
        mask.save(diff_to)
        return f"{changed:.2%} of the picture changed (see {diff_to})"
    return None


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("cases", nargs="*", help=f"some of: {', '.join(CASES)}")
    ap.add_argument("--exe", type=Path, default=ROOT / "target" / "shot" / "debug" / "vnomen.exe")
    ap.add_argument("--update", action="store_true", help="store the current results")
    args = ap.parse_args()
    exe = args.exe if args.exe.exists() else args.exe.with_suffix("")
    if not exe.exists():
        print(f"no app at {args.exe}: build it first", file=sys.stderr)
        return 2
    names = args.cases or list(CASES)
    unknown = [n for n in names if n not in CASES]
    if unknown:
        print(f"unknown case(s): {', '.join(unknown)}", file=sys.stderr)
        return 2
    STORED.mkdir(parents=True, exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix="vnomen-shots-"))
    failed = 0
    # several windows at once: a case takes seconds, mostly waiting
    with ThreadPoolExecutor(5) as pool:
        done = list(pool.map(lambda n: run_case(exe, n, out), names))
    for name, (png, rects) in zip(names, done):
        want_png, want_rects = STORED / f"{name}.png", STORED / f"{name}.json"
        if args.update or not want_png.exists():
            Image.open(png).save(want_png, optimize=True)
            shutil.copy(rects, want_rects)
            print(f"stored  {name}")
            continue
        problems = [
            p
            for p in (
                compare_boxes(rects, want_rects),
                compare_pictures(png, want_png, out / f"{name}-diff.png"),
            )
            if p
        ]
        if problems:
            failed += 1
            print(f"CHANGED {name}: " + "; ".join(problems))
            print(f"        new picture: {png}")
        else:
            print(f"ok      {name}")
    if failed:
        print(f"\n{failed} of {len(names)} changed. If you meant it: python tools/shot_check.py --update")
    return 1 if failed else 0


if __name__ == "__main__":
    hidden.rerun()
    sys.exit(main())
