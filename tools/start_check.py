"""Check what the app shows when it starts, without showing a window.

    python tools/start_check.py

The introduction opens once per version: with no settings, and with those of an
older version. The next start shows the start window. A file given at the start
is opened, and the introduction waits for the next start without one.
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
EXE = ROOT / "target/shot/debug" / ("vnomen.exe" if os.name == "nt" else "vnomen")
FILE = ROOT / "examples/beam.vnomen"
LAST_LINE = "Ctrl+N to make a new file"
OLD = {"recent": [], "autosave_minutes": 7, "dark": True}  # as 0.5.1 wrote them

# name: (settings before, for each start: is a file given, and what must show)
CASES = {
    "new install": (None, [(False, "introduction"), (False, "start window")]),
    "update from 0.5.1": (OLD, [(False, "introduction"), (False, "start window")]),
    "a file first": (None, [(True, "file"), (False, "introduction"), (False, "start window")]),
}


def start(folder: Path, number: int, with_file: bool) -> str:
    sheet = folder / f"{number}.vnomen"
    env = {k: v for k, v in os.environ.items() if not k.startswith("VNOMEN_")}
    env |= {
        "VNOMEN_SCREENSHOT": str(folder / f"{number}.png"),
        "VNOMEN_PREFS": str(folder / "settings.json"),
        "VNOMEN_SHEET": str(sheet),
        "VNOMEN_START": "1",
        # nor may a worksheet from a real crash be offered here
        "APPDATA": str(folder),
        "XDG_CONFIG_HOME": str(folder),
    }
    if with_file:
        env["VNOMEN_OPEN"] = str(FILE)
    subprocess.run([str(EXE)], env=env, timeout=60, check=True, stdout=subprocess.DEVNULL)
    if not sheet.exists():
        return "start window"  # it has no worksheet to write
    return "introduction" if LAST_LINE in sheet.read_text(encoding="utf-8") else "file"


def check(name: str) -> list[str]:
    before, starts = CASES[name]
    problems = []
    with tempfile.TemporaryDirectory(prefix="vnomen-start-") as tmp:
        folder = Path(tmp)
        settings = folder / "settings.json"
        if before:
            settings.write_text(json.dumps(before))
        for i, (with_file, want) in enumerate(starts):
            got = start(folder, i, with_file)
            if got != want:
                problems.append(f"start {i + 1} shows the {got}, expected the {want}")
        after = json.loads(settings.read_text(encoding="utf-8"))
        problems += [f"setting {k} was lost" for k, v in (before or {}).items() if after.get(k) != v]
    return problems


def main() -> int:
    with ThreadPoolExecutor(3) as pool:
        found = dict(zip(CASES, pool.map(check, CASES)))
    for name, problems in found.items():
        print(f"{'WRONG' if problems else 'ok   '} {name}" + "".join(f"\n      {p}" for p in problems))
    return 1 if any(found.values()) else 0


if __name__ == "__main__":
    hidden.rerun()
    sys.exit(main())
