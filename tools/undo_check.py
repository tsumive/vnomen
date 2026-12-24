"""Check that undo and redo work after every kind of edit, in the real app.

    python tools/undo_check.py [--motion] [name ...]

Each case plays a key script (see app/src/shot.rs) on tests/shots/report.vnomen,
then the same script with Undo, and with Undo and Redo, and compares the
worksheets; `--motion` with animations running. `undos` is the number of steps the edit counts for.
"""

import json
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import hidden

ROOT = Path(__file__).resolve().parent.parent
SHEET = ROOT / "tests/shots/report.vnomen"
EXE = ROOT / "target/shot/debug" / ("vnomen.exe" if os.name == "nt" else "vnomen")
CLICK_L = "{move:440,210}{press:440,210}{release:440,210}{wait}{esc}{wait}{esc}"
# five regions, selected with a box
BOX = "{move:212,185}{press:212,185}{move:300,350}{move:500,470}{release:500,470}{wait}"
TEXTBOX = "{wait}{click:400,263}{wait}{esc}{wait}{wait}"
BEYOND = "{click:640,808}{wait}{wait}{wait}"

# name: (script, undos, does it change the worksheet)
CASES = {
    "type math": ("{new:420,40}a:=1{esc}", 1, True),
    "type a sum": ("{new:420,40}a:=\\sumk=1 3 k{esc}", 1, True),
    "empty region": ("{new:420,40}{esc}", 1, False),
    "text": ("{!text}abc{esc}", 1, True),
    "plot": ("{!plot}{wait}{esc}{esc}", 1, True),
    "table": ("{!table}xy{tab}z{wait}{esc}{esc}", 3, True),
    "fsa": ("{!fsa}", 1, True),
    "decimals": ("{!decimals}", 1, True),
    "units": ("{!unitsystem}", 1, True),
    "edit math": ("{dclick:440,210}{end}+1{enter}", 1, True),
    "region below": ("{dclick:440,210}{end}{enter}{enter}b:=2{esc}{esc}", 1, True),
    "delete": (CLICK_L + "{wait}{del}", 1, True),
    "move": (
        "{move:440,211}{press:440,211}{move:440,230}{move:440,300}{move:440,411}{release:440,411}{wait}",
        1,
        True,
    ),
    "align left": (BOX + "{rclick:260,340}{wait}{press:315,533}{release:315,533}{wait}", 1, True),
    "align on =": (BOX + "{rclick:260,340}{wait}{press:368,533}{release:368,533}{wait}", 1, True),
    "align on the page": ("{rclick:440,210}{wait}{press:585,425}{release:585,425}{wait}", 1, True),
    "plot style": ("{move:300,500}{press:300,500}{release:300,500}{wait}{!dots}", 1, True),
    "plot fonts": ("{move:300,500}{press:300,500}{release:300,500}{wait}{!titlefont}{wait}{!numbersize}{wait}", 2, True),
    "matrix": ("{new:420,40}{!matrix}1{esc}", 1, True),
    "paste table": ("{paste:a\\tb\\nc\\td}{wait}{esc}", 1, True),
    "setting while typing": ("{new:420,40}a:=1{!decimals}{wait}+2{esc}{esc}", 3, True),
    # one step for settings changed quickly, but not across an undo or another edit
    "two settings": ("{!decimals}{!unitsystem}", 1, True),
    "setting after an undo": ("{!decimals}{wait}{!undo}{!unitsystem}", 1, True),
    "setting, edit, setting": ("{!decimals}{wait}{!fsa}{wait}{!unitsystem}", 3, True),
    "plot option after an undo": (
        "{move:300,500}{press:300,500}{release:300,500}{wait}{esc}{!plotoptions}{wait}{wait}{click:622,393}{wait}{!undo}{wait}{click:672,393}{wait}",
        1,
        True,
    ),
    # Shift + click adds two regions to the one being typed in, then takes one out
    "shift click": ("{click:440,210}{wait}{sclick:260,265}{wait}{sclick:620,210}{wait}{sclick:260,265}{wait}{del}", 1, True),
    # the name of a section, from its own menu and from the one of its triangle
    "section name": ("{click:960,294}{wait}{click:1100,345}{wait}{end} two{wait}{enter}{wait}", 1, True),
    "section name, triangle": ("{rclick:187,301}{wait}{wait}{click:333,343}{wait}{end} two{wait}{enter}{wait}", 1, True),
    "section name, page menu": (
        "{rclick:700,520}{wait}{wait}{move:760,649}{move:770,650}{wait}{wait}{wait}{click:770,650}{wait}{wait}"
        "{move:700,652}{move:600,668}{wait}{click:600,668}{wait}{end} two{wait}{enter}{wait}",
        1,
        True,
    ),
    # the ribbon: the Table tab with a cell open, paper on the Page tab, Align on Home
    "table tab, row below": ("{!table}{wait}{wait}{click:573,18}{wait}{click:91,60}{wait}", 2, True),
    "table tab, delete column": ("{!table}{wait}{wait}{click:573,18}{wait}{click:361,60}{wait}", 2, True),
    "page tab, landscape": ("{click:419,18}{wait}{click:173,64}{wait}", 1, True),
    "ribbon, align right": ("{ctrl+A}{wait}{click:480,60}{wait}{wait}{click:510,209}{wait}", 1, True),
    # regions right of the page: a click in the status bar selects and shows them
    "beyond, onto the page": (BEYOND + "{rclick:705,210}{wait}{wait}{click:806,441}{wait}", 1, True),
    "beyond, box and drag": (
        BEYOND + "{click:660,500}{wait}{esc}{esc}"
        "{move:650,185}{press:650,185}{move:700,250}{move:960,335}{release:960,335}{wait}"
        "{move:705,210}{press:705,210}{move:660,215}{move:500,300}{move:400,350}{release:400,350}{wait}",
        1,
        True,
    ),
    "beyond, select all": ("{ctrl+A}{wait}{del}", 1, True),
    # a drag turns a surface, a double-click goes back (the wheel runs on the clock: not here)
    "surface, turn": ("{move:400,380}{press:400,380}{move:420,380}{move:460,350}{release:460,350}{wait}", 1, True),
    "surface, usual view": (
        "{move:400,380}{press:400,380}{move:420,380}{move:460,350}{release:460,350}{wait}"
        "{click:400,380}{wait}{dclick:400,380}{wait}{esc}{esc}",
        2,
        False,
    ),
    "surface to contours": ("{click:400,380}{esc}{wait}{click:573,18}{wait}{click:158,60}{wait}{esc}{wait}", 1, True),
    "surface, contour moved": ("{move:800,380}{press:800,380}{move:780,380}{move:740,360}{release:740,360}{wait}", 1, True),
    # a text box made narrower by its right and by its left edge: what is below moves with it in one step
    "textbox, right edge": (TEXTBOX + "{move:752,263}{press:752,263}{move:700,263}{move:480,263}{wait}{release:480,263}{wait}{wait}{wait}", 1, True),
    "textbox, left edge": (TEXTBOX + "{move:341,263}{press:341,263}{move:400,263}{move:560,263}{wait}{release:560,263}{wait}{wait}{wait}", 1, True),
    "new worksheet": ("{!new}{wait}a:=1{esc}{esc}", 1, True),
}


# worksheets other than report.vnomen
SHEETS = {n: ROOT / f"tests/shots/{w}.vnomen" for w in ("sections", "beyond", "surfaces", "textbox") for n in CASES if n.startswith(w.rstrip("s"))}


def play(script: str, out: Path, sheet: Path):
    """The worksheet after `script`."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("VNOMEN_")}
    # a step every 3 frames, some time to start and to finish
    steps = script.count("{") + sum(len(p.split("{")[0]) for p in script.split("}"))
    env |= {
        "VNOMEN_OPEN": str(sheet),
        "VNOMEN_STEPS": "1",
        "VNOMEN_KEYS": script,
        "VNOMEN_SHOT_FRAME": str(30 + 3 * steps),
        "VNOMEN_SHEET": str(out),
        "VNOMEN_SCREENSHOT": str(out.with_suffix(".png")),
    }
    if "--motion" in sys.argv:
        env["VNOMEN_MOTION"] = "1"
    r = subprocess.run([str(EXE)], env=env, timeout=60, capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        raise SystemExit(f"vNomen stopped on {script}\n{r.stderr[-1500:]}")
    sheet = json.loads(out.read_text(encoding="utf8"))
    # the file version depends on what is in it
    return {k: v for k, v in sheet.items() if k not in ("next_id", "file_version")}


def main() -> int:
    subprocess.run(
        ["cargo", "build", "-q", "-p", "app", "--target-dir", "target/shot"],
        cwd=ROOT,
        check=True,
    )
    names = [a for a in sys.argv[1:] if a != "--motion"] or list(CASES)
    jobs = [("start", "", "{wait}")]
    jobs += [(n, "start", "{wait}") for n in names if n in SHEETS]
    for n in names:
        script, undos, _ = CASES[n]
        back = "{wait}{!undo}" * undos
        jobs += [
            (n, "do", script + "{wait}"),
            (n, "undo", script + back + "{wait}"),
            (n, "redo", script + back + "{wait}{!redo}" * undos + "{wait}"),
        ]
    with tempfile.TemporaryDirectory(prefix="vnomen-undo-") as tmp:
        with ThreadPoolExecutor(5) as pool:
            done = pool.map(
                lambda j: play(j[2], Path(tmp) / f"{j[0]}-{j[1]}.json".replace(" ", "_"), SHEETS.get(j[0], SHEET)),
                jobs,
            )
            got = {(n, what): sheet for (n, what, _), sheet in zip(jobs, done)}
    bad = 0
    for n in names:
        # a new worksheet starts empty; the others from the file
        start = got.get((n, "start"), got["start", ""]) if n != "new worksheet" else None
        do, undo, redo = got[n, "do"], got[n, "undo"], got[n, "redo"]
        wrong = []
        if start is None:
            if undo["regions"]:
                wrong.append("undo leaves something")
        else:
            if (do != start) != CASES[n][2]:
                wrong.append("the edit did not do what it should")
            if undo != start:
                wrong.append("undo does not restore the worksheet")
        if redo != do:
            wrong.append("redo does not bring the edit back")
        bad += bool(wrong)
        print(f"{'FAILED' if wrong else 'ok':8}{n}" + (": " + "; ".join(wrong) if wrong else ""))
    return 1 if bad else 0


if __name__ == "__main__":
    hidden.rerun()
    sys.exit(main())
