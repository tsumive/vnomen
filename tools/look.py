"""One picture of the app after a key script, without showing a window.

    python tools/look.py out.png [NAME=value ...]

NAME is a setting of app/src/shot.rs without `VNOMEN_`, such as OPEN, KEYS or
TAB. Several pictures at once: separate them with `--`.
"""

import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import hidden

EXE = Path(__file__).resolve().parent.parent / "target/shot/debug" / ("vnomen.exe" if os.name == "nt" else "vnomen")


def look(args: list[str]):
    env = {k: v for k, v in os.environ.items() if not k.startswith("VNOMEN_")}
    env |= {"VNOMEN_SCREENSHOT": args[0]} | {f"VNOMEN_{k}": v for k, v in (a.split("=", 1) for a in args[1:])}
    if "VNOMEN_OPEN" in env:
        env["VNOMEN_OPEN"] = str(Path(env["VNOMEN_OPEN"]).resolve())
    subprocess.run([str(EXE)], env=env, timeout=60, check=True)


if __name__ == "__main__":
    hidden.rerun()
    jobs = [[]]
    for a in sys.argv[1:]:
        if a == "--":
            jobs.append([])
        else:
            jobs[-1].append(a)
    with ThreadPoolExecutor(5) as pool:
        list(pool.map(look, jobs))
