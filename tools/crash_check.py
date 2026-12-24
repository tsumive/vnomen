"""Check that a crash loses nothing and that a long calculation can be stopped,
without showing a window.

    python tools/crash_check.py [folder for the pictures]

The app crashes in its own code, in the graphics library while it paints, and
because the graphics card is gone. Each time the changes that were not saved must
be in a file, and the next start must offer them and open them.
"""

import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import hidden

ROOT = Path(__file__).resolve().parent.parent
EXE = ROOT / "target/shot/debug" / ("vnomen.exe" if os.name == "nt" else "vnomen")
TYPED = "typed_1:=4711"
SLOW = "a := 2 =\nsum(sum(i*j, i, 1, 900000), j, 1, 900000) =\na + 1 =\n"


def app(folder: Path, **settings) -> subprocess.CompletedProcess:
    """Run the app with settings of its own: nothing in the user's folder is touched."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("VNOMEN_")}
    env |= {"APPDATA": str(folder), "XDG_CONFIG_HOME": str(folder), "HOME": str(folder)}
    env |= {"VNOMEN_SCREENSHOT": str(folder / "shot.png")}
    env |= {f"VNOMEN_{k}": str(v) for k, v in settings.items()}
    return subprocess.run([str(EXE)], env=env, timeout=60, capture_output=True, text=True, errors="replace")


def crash(how: str, folder: Path, pictures: Path | None) -> list[str]:
    ran = app(folder, KEYS=TYPED, TEST_CRASH=how, SHOT_FRAME=10**9)
    if ran.returncode != 1:
        return [f"it ended with {ran.returncode}, not as a crash: {ran.stderr[-400:]}"]
    crashes = folder / "vNomen/crashes"
    reports, sheets = list(crashes.glob("crash *.txt")), list(crashes.glob("*recovered*.vnomen"))
    problems = [] if reports else ["no crash report"]
    if len(sheets) != 1 or "4711" not in sheets[0].read_text(encoding="utf-8"):
        said = [r.read_text(encoding="utf-8")[:1500] for r in reports]
        return [*problems, f"what was typed is not in a file ({len(sheets)} found)", *said]
    print(f"  {how}: {reports[0].read_text(encoding='utf-8').splitlines()[3][:110] if reports else ''}")

    # the next start: first only look, then open it
    prefs, waiting = folder / "settings.json", crashes / "unsaved.txt"
    prefs.write_text('{"introduced": "9"}')
    shot = pictures / f"offer_{how}.png" if pictures else folder / "offer.png"
    app(folder, PREFS=prefs, START=1, SCREENSHOT=shot)
    if not waiting.exists():
        problems.append("the offer was forgotten without an answer")
    sheet = folder / "reopened.vnomen"
    app(folder, PREFS=prefs, START=1, REOPEN=1, SHEET=sheet)
    if not sheet.exists() or "4711" not in sheet.read_text(encoding="utf-8"):
        problems.append("the next start does not open it")
    if waiting.exists():
        problems.append("it would be offered again")
    return problems


def stop(folder: Path, pictures: Path | None) -> list[str]:
    script = folder / "slow.txt"
    script.write_text(SLOW)
    shot = pictures / "stopped.png" if pictures else folder / "stopped.png"
    # Esc works after a second, however fast the frames are here
    keys = ("{wait}" * 20 + "{esc}") * 60
    late = {"STEPS": 1, "ASYNC": 1, "SHOT_FRAME": 60 * 21 * 3 + 60}
    ran = app(folder, OPEN=script, KEYS=keys, SCREENSHOT=shot, STATUS=folder / "status.txt", **late)
    status = folder / "status.txt"
    said = status.read_text(encoding="utf-8") if status.exists() else ""
    ok = ran.returncode == 0 and "Calculation stopped" in said
    if ok:
        return []
    # it may have crashed for another reason: the report says which
    reports = [r.read_text(encoding="utf-8") for r in (folder / "vNomen/crashes").glob("crash *.txt")]
    return [f"the calculation did not stop (exit {ran.returncode}, {said!r})", *reports, ran.stderr[-400:]]


def main() -> int:
    pictures = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else None
    if pictures:
        pictures.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="vnomen-crash-") as tmp, ThreadPoolExecutor(4) as pool:
        jobs = {}
        for how in ["ui", "paint", "device", "stop"]:
            folder = Path(tmp) / how
            folder.mkdir()
            jobs[how] = pool.submit(stop, folder, pictures) if how == "stop" else pool.submit(crash, how, folder, pictures)
        failed = 0
        for how, job in jobs.items():
            problems = job.result()
            failed += bool(problems)
            print(f"{'FAIL' if problems else 'ok  '} {how}: {'; '.join(problems)}")
    return 1 if failed else 0


if __name__ == "__main__":
    hidden.rerun()
    sys.exit(main())
