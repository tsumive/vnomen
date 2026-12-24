"""Edit, undo and save in one window for hours: no crash, no stop, nothing lost, memory level.

    cargo build --release -p app --target-dir target/soak
    python tools/soak_check.py [--minutes 240] [--log folder]

Three windows run at the same time (not shown, see hidden.py), each drawing in another way: "back" as
vNomen does by itself, "free" with DirectX 12 (on Windows the same), and "low" as "back" on the low-power
graphics chip. WGPU_BACKEND=vulkan, set for the whole check, compares Vulkan with it.
When the graphics card is lost (see docs/PLAN-1.0.md, phase 1) that is noted with the time,
what was unsaved must have been kept, and the window starts again:

- "back": edits from undo_check.py in random order, each undone, redone and undone
  again, then saved. Every saved file must be the worksheet it started with.
- "free": random typing, tables, plots, sections of text, moves, deletions and undos
  in calculating worksheets, with animations, and saved. Every saved file must open
  and calculate (vnomen-cli).

Memory is noted every minute in a CSV file. It must be level: the last quarter at most
15 % above the second quarter. Not part of CI.
"""

import argparse
import csv
import ctypes
import json
import os
import random
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes as w
from pathlib import Path

import hidden
from undo_check import CASES, ROOT, SHEETS

SUFFIX = ".exe" if os.name == "nt" else ""
EXE = ROOT / f"target/soak/release/vnomen{SUFFIX}"
CLI = ROOT / f"target/soak/release/vnomen-cli{SUFFIX}"
# a save every so many steps at most; no new file for this long means that the app stands still
STILL = 300
# steps a minute, a little more than a window can do (110 and 33 were seen), so that it does not run out of
# them; no more than that, because the window holds them in memory
STEPS = {"back": 130, "free": 45, "low": 130}
# these need the tab the ribbon starts with, or leave another worksheet open
NOT_BACK = {"new worksheet", "empty region"}


def back(rng: random.Random, n: int) -> str:
    names = [c for c in CASES if c not in NOT_BACK and c not in SHEETS and "{click:573,18}" not in CASES[c][0]]
    out = []
    for _ in range(n):
        script, undos, _ = CASES[rng.choice(names)]
        undo, redo = "{wait}{!undo}" * undos, "{wait}{!redo}" * undos
        # back to the Home tab, nothing selected; by way of the Page tab, because two quick clicks on
        # the same tab fold the ribbon, and then all later clicks hit something else
        out.append(script + undo + redo + undo + "{wait}{esc}{esc}{click:419,18}{wait}{click:92,18}{wait}{!save}{wait}{wait}")
    return "".join(out)


def free(rng: random.Random, n: int) -> str:
    formulas = [
        "a{i}:={r}{esc}", "b{i}:=a{i}*2 kN{esc}", "a{i}+1={esc}", "f{i}(x):=x^2+{r}{esc}", "f{i}(3)={esc}",
        "M{i}:=[1,2;3,{r}]{esc}", "M{i}^-1={esc}", "sqrt({r})/3={esc}", "s{i}:=\\sumk=1 {r} k{esc}", "1/0={esc}",
        "solve(x^2-{r},x)={esc}", "v{i}:=(1+", "integral(sin(x),x,0,{r})={esc}", "x{i}:=\u03b1+{bs}{bs}{bs}3 m={esc}",
    ]  # fmt: skip
    out = []
    for i in range(n):
        for _ in range(rng.randint(3, 8)):
            x, y = rng.randint(200, 760), rng.randint(180, 800)
            kind = rng.random()
            if kind < 0.45:
                text = rng.choice(formulas).replace("{i}", str(i % 7)).replace("{r}", str(rng.randint(1, 60)))
                out.append(f"{{new:{rng.randint(0, 560)},{rng.randint(20, 900)}}}{text}{{wait}}{{esc}}{{esc}}")
            elif kind < 0.6:
                other = rng.choice(["{!text}Some text here{bs}{bs}", "{!table}1{tab}2{tab}=A1+B1", "{!plot}", "{!matrix}4{tab}5", "{!surface}"])
                out.append(f"{{click:{x},{y}}}{{wait}}{{esc}}{other}{{wait}}{{esc}}{{esc}}")
            elif kind < 0.7:
                out.append(f"{{dclick:{x},{y}}}{{end}}+{rng.randint(1, 9)}{{esc}}{{esc}}")
            elif kind < 0.8:
                out.append(f"{{move:{x},{y}}}{{press:{x},{y}}}{{move:{x + 20},{y + 9}}}{{move:480,500}}{{release:480,500}}{{wait}}{{esc}}{{esc}}")
            elif kind < 0.9:
                out.append("{!undo}{wait}" * rng.randint(1, 6) + "{!redo}{wait}" * rng.randint(0, 6))
            else:
                out.append(rng.choice(["{!natural}", "{!fsa}", "{!decimals}", "{!unitsystem}", "{ctrl+C}{ctrl+V}", "{wheel:480,500,-300}", "{wheel:480,500,900}", "{!help}{wait}{!help}"]))
        # the page is emptied now and then, or it would only grow
        if i % 12 == 11:
            out.append("{esc}{esc}{!selectall}{wait}{!delete}{wait}" + ("{!undo}{wait}" if i % 24 == 11 else ""))
        out.append("{wait}{!save}{wait}{wait}")
    return "".join(out)


class Memory(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("faults", w.DWORD)] + [
        (n, ctypes.c_size_t) for n in ("peak", "working", "a", "b", "c", "d", "page", "peakpage", "private")
    ]


def memory(p: subprocess.Popen) -> tuple[float, int]:
    """Private memory in MB, and open handles."""
    if os.name != "nt":
        with open(f"/proc/{p.pid}/statm") as f:
            return int(f.read().split()[1]) * 4096 / 1e6, len(os.listdir(f"/proc/{p.pid}/fd"))
    handle, m, count = w.HANDLE(int(p._handle)), Memory(cb=ctypes.sizeof(Memory)), w.DWORD()
    ctypes.windll.kernel32.K32GetProcessMemoryInfo(handle, ctypes.byref(m), m.cb)
    ctypes.windll.kernel32.GetProcessHandleCount(handle, ctypes.byref(count))
    return m.private / 1e6, count.value


def content(path: Path) -> dict:
    sheet = json.loads(path.read_text(encoding="utf-8"))
    return {k: v for k, v in sheet.items() if k not in ("next_id", "file_version")}


DRAWN = {"back": {}, "free": {"WGPU_BACKEND": "dx12"}, "low": {"WGPU_POWER_PREF": "low"}}


def soak(name: str, exe: Path, cli: Path, folder: Path, log: Path, minutes: float) -> list[str]:
    """One window after the other until the time is over; a lost graphics card is no failure of its own."""
    end, lost, problems = time.time() + minutes * 60, [], []
    while (left := (end - time.time()) / 60) > 0.2 and not problems:
        part = folder / str(len(lost))
        part.mkdir(parents=True)
        problems, card = window(name, exe, cli, part, log, left, len(lost))
        if not card:
            break
        lost.append(card)
        print(f"lost {name}: {card}", flush=True)
    if lost:
        print(f"     {name}: the graphics card was lost {len(lost)} times", flush=True)
    return problems


def window(name: str, exe: Path, cli: Path, folder: Path, log: Path, minutes: float, part: int) -> tuple[list[str], str]:
    sheet, keys = folder / "sheet.vnomen", folder / "keys.txt"
    # written by vNomen itself, so that it has the defaults that the file leaves out
    subprocess.run([str(cli), "export", str(ROOT / "tests/shots/report.vnomen"), str(sheet)], check=True, capture_output=True)
    first = content(sheet)
    seed = random.randrange(10**6)
    script = (free if name == "free" else back)(random.Random(seed), int(minutes * STEPS[name]) + 200)
    keys.write_text(script, encoding="utf-8")
    env = {k: v for k, v in os.environ.items() if not k.startswith("VNOMEN_")}
    env |= {"APPDATA": str(folder), "XDG_CONFIG_HOME": str(folder), "HOME": str(folder)}
    env |= {"VNOMEN_OPEN": str(sheet), "VNOMEN_STEPS": "1", "VNOMEN_KEYS": f"@{keys}"}
    env |= {"VNOMEN_SHOT_AFTER": str(minutes * 60), "VNOMEN_SCREENSHOT": str(log / f"{name}.png")}
    env |= DRAWN[name] | ({"VNOMEN_FPS": "1"} if minutes < 1.1 else {})
    if name == "free":
        env |= {"VNOMEN_MOTION": "1", "VNOMEN_ASYNC": "1"}
    saves, wrong, problems, table = 0, [], [], []
    start = saved = noted = time.time()
    seen = sheet.stat().st_mtime_ns
    with open(folder / "err.txt", "w") as err:
        p = subprocess.Popen([str(exe)], env=env, stdout=err, stderr=err)
        while p.poll() is None:
            time.sleep(0.05)
            now = time.time()
            if now - noted >= 60 or not table:
                noted = now
                table.append((round((now - start) / 60, 1), *memory(p), saves, len(wrong)))
                with open(log / f"{name}-{part}.csv", "w", newline="") as f:
                    csv.writer(f).writerows([("minute", "private MB", "handles", "saves", "wrong"), *table])
            if sheet.exists() and sheet.stat().st_mtime_ns != seen:
                seen, saved, saves = sheet.stat().st_mtime_ns, now, saves + 1
                copy = folder / "copy.vnomen"
                for attempt in range(5):
                    try:
                        shutil.copy(sheet, copy)
                        break
                    except PermissionError:
                        # Windows: it is being replaced at this very moment
                        time.sleep(0.02)
                try:
                    now_is = content(copy)
                except (OSError, ValueError) as e:
                    problems.append(f"save {saves} cannot be read: {e}")
                    continue
                if name != "free":
                    if now_is != first:
                        wrong.append(saves)
                        shutil.copy(copy, log / f"{name}-{saves}.vnomen")
                        if len(wrong) > 20:
                            p.kill()
                elif saves % 10 == 0:
                    ran = subprocess.run([str(cli), "run", str(copy), "--timeout", "20"], capture_output=True, text=True, errors="replace")
                    if ran.returncode not in (0, 1):
                        problems.append(f"save {saves}: vnomen-cli ended with {ran.returncode}: {ran.stderr[-300:]}")
                        shutil.copy(copy, log / f"free-{saves}.vnomen")
            if now - saved > STILL:
                problems.append(f"nothing saved for {STILL} s after save {saves}")
                p.kill()
                break
        code = p.wait()
    lived = (time.time() - start) / 60
    crashes = folder / "vNomen/crashes"
    reports = [r.read_text(encoding="utf-8") for r in crashes.glob("crash *.txt")]
    signs = ("graphics card lost", "Failed to create staging buffer")
    card = next((line.strip() for sign in signs for r in reports for line in r.splitlines() if sign in line), "")
    if card:
        for r in crashes.glob("crash *.txt"):
            shutil.copy(r, log / f"{name} {r.name}")
        for kept in crashes.glob("*recovered*.vnomen"):
            ran = subprocess.run([str(cli), "run", str(kept), "--timeout", "20"], capture_output=True)
            card += f"; kept worksheet opens: {ran.returncode in (0, 1)}"
            problems += [] if ran.returncode in (0, 1) else ["the kept worksheet does not open"]
        code, reports = 0, []
    if code:
        problems.append(f"it ended with {code} after {lived:.1f} min")
        problems.append((folder / "err.txt").read_text(errors="replace")[-1500:])
    problems += [r[:3000] for r in reports]
    if wrong:
        problems.append(f"{len(wrong)} of {saves} saves are not the worksheet it started with: {wrong[:10]}")
    q = len(table) // 4
    note = "too short to judge memory"
    if q >= 3:
        early, late = (statistics.median(r[1] for r in part) for part in (table[q : 2 * q], table[-q:]))
        note = f"memory {early:.0f} MB in the second quarter, {late:.0f} MB in the last; handles {table[q][2]} and {table[-1][2]}"
        if late > early * 1.15:
            problems.append("memory grows")
    print(f"{'FAIL' if problems else 'ok  '} {name}: {lived:.1f} min, {saves} saves, seed {seed}; {note}", *problems, sep="\n     ", flush=True)
    return problems, card


def main() -> int:
    args = argparse.ArgumentParser()
    args.add_argument("--minutes", type=float, default=240)
    args.add_argument("--log", type=Path, default=ROOT / "target/soak/log")
    args.add_argument("--only")
    a = args.parse_args()
    a.log.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="vnomen-soak-", ignore_cleanup_errors=True) as tmp:
        # copies, so that a build in the meantime does not get in the way
        exe, cli = (Path(shutil.copy(f, tmp)) for f in (EXE, CLI))
        names = [a.only] if a.only else ["back", "free", "low"]
        with ThreadPoolExecutor(3) as pool:
            jobs = [pool.submit(soak, n, exe, cli, Path(tmp) / n, a.log.resolve(), a.minutes) for n in names]
            return 1 if any([j.result() for j in jobs]) else 0


if __name__ == "__main__":
    hidden.rerun()
    sys.exit(main())
