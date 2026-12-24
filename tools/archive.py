"""Put the worksheets of a release, and the results it gives, in tests/archive.

    python tools/archive.py 1.0.0 path/to/vnomen-cli [folder of that release]

Run it once for every release, with the vnomen-cli of that release (and, for an
old one, its source folder: `git archive v0.4.0 | tar -x -C folder`). It copies
the examples and the test worksheets, lets that program write
`functions.vnomen` from tests/archive/functions.txt, and stores what it
calculates. engine/tests/archive.rs checks that they keep opening and keep
their results. What is in the archive is never made again with a newer version.
"""

import json
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KEEP = ("value", "imag", "display", "unit", "matrix", "cells", "symbolic", "check", "substituted")


def short(r):
    """What a reader of the worksheet sees of a result."""
    out = {"id": r["id"], "input": r["input"], "kind": r["kind"]}
    out |= {k: r[k] for k in KEEP if r.get(k) is not None}
    if r.get("error"):
        out["error"] = r["error"]["message"]
    if r.get("plot"):
        out["plot"] = {k: v for k, v in r["plot"].items() if k in ("x_range", "y_range", "y2_range")}
    if r.get("table"):
        out["table"] = [{"row": c["row"], "col": c["col"], "result": short(c["result"])} for c in r["table"]]
    return out


def main():
    version, cli = sys.argv[1], str(Path(sys.argv[2]).resolve())
    source = Path(sys.argv[3]) if len(sys.argv) > 3 else ROOT
    folder = ROOT / "tests/archive" / version
    if folder.exists():
        sys.exit(f"{folder} is there already; the archive is not made again")
    folder.mkdir(parents=True)
    for place in ("examples", "tests/shots"):
        for f in sorted((source / place).glob("*.vnomen")):
            shutil.copyfile(f, folder / f.name)
    script = ROOT / "tests/archive/functions.txt"
    # exit code 1: some of its statements are errors, on purpose or in old versions
    subprocess.run([cli, "export", str(script), str(folder / "functions.vnomen")], capture_output=True)
    # the same in the two unit systems furthest apart, if this release has them
    usage = subprocess.run([cli, "--help"], capture_output=True, encoding="utf-8")
    if "--units" in usage.stdout + usage.stderr:
        for units in ("kn_m", "kip_in"):
            sheet = json.loads((folder / "functions.vnomen").read_text(encoding="utf-8"))
            sheet["format"]["units"] = units
            text = json.dumps(sheet, indent=1, ensure_ascii=False) + "\n"
            (folder / f"functions_{units}.vnomen").write_text(text, encoding="utf-8", newline="\n")
    for f in sorted(folder.glob("*.vnomen")):
        # `run` shows 6 decimals and SI units, whatever the worksheet says
        style = json.loads(f.read_text(encoding="utf-8")).get("format", {})
        flags = [str(x) for k in ("decimals", "units") if k in style for x in (f"--{k}", style[k])]
        run = subprocess.run([cli, "run", str(f), "--json", *flags], capture_output=True, encoding="utf-8")
        if not run.stdout.strip():
            sys.exit(f"{f}: {run.stderr}")
        results = [short(r) for r in json.loads(run.stdout)]
        lines = ",\n".join(json.dumps(r, ensure_ascii=False) for r in results)
        f.with_suffix(".json").write_text(f"[\n{lines}\n]\n", encoding="utf-8", newline="\n")
        errors = sum("error" in r for r in results)
        print(f"{version} {f.name}: {len(results)} results, {errors} errors")


if __name__ == "__main__":
    main()
