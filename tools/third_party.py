"""Lists the open-source code inside the vNomen programs, for Help → About.

Run from the repository root after changing dependencies:

    python tools/third_party.py

Writes
  app/assets/third_party.json     every crate compiled into vnomen / vnomen-cli
                                  (name, version, licence, link), shown in About
  THIRD-PARTY-LICENSES.txt        the licence texts those crates ship, identical
                                  texts given once, plus the fonts and the installer
Only code that ends up in the programs counts (normal dependencies, every
target platform); build tools such as pulldown-cmark are listed separately.
"""
import json
import os
import re
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|copyright|unlicense|authors)", re.I)

# not crates: shipped inside the programs or the installer
EXTRA = [
    ("Libertinus Math", "", "OFL-1.1", "https://github.com/alerque/libertinus", "app/assets/fonts/OFL-Libertinus.txt",
     "The math font."),
    ("Plus Jakarta Sans", "", "OFL-1.1", "https://github.com/tokotype/PlusJakartaSans", "app/assets/fonts/OFL-PlusJakartaSans.txt",
     "The text font."),
    ("WiX Toolset", "3.14", "MS-RL", "https://github.com/wixtoolset/wix3", None,
     "Builds the Windows installer; its standard setup dialogs are part of the .msi."),
]
# build-time only: not inside the programs, credited all the same
BUILD_TOOLS = [("pulldown-cmark", "build-dependency of the app: turns the user guide into a web page"),
               ("winresource", "build-dependency of the app: puts the icon and version into the .exe")]


def run(*args):
    return subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8").stdout


def main():
    meta = json.loads(run("cargo", "metadata", "--format-version", "1"))
    members = set(meta["workspace_members"])
    by_key = {(p["name"], p["version"]): p for p in meta["packages"] if p["id"] not in members}
    tree = run("cargo", "tree", "-e", "normal", "--target", "all", "--prefix", "none", "-f", "{p}", "-p", "app", "-p", "cli")
    shipped = set()
    for line in tree.splitlines():
        m = re.match(r"^(\S+) v(\S+)", line.strip())
        if m and (m[1], m[2]) in by_key:
            shipped.add((m[1], m[2]))
    for name, _ in BUILD_TOOLS:
        shipped |= {k for k in by_key if k[0] == name}

    crates, texts = [], {}
    for key in sorted(shipped, key=lambda k: (k[0].lower(), k[1])):
        p = by_key[key]
        url = p.get("repository") or p.get("homepage") or f"https://crates.io/crates/{p['name']}"
        build = next((why for n, why in BUILD_TOOLS if n == p["name"]), None)
        crates.append({"name": p["name"], "version": p["version"], "license": p.get("license") or "see link", "url": url,
                       **({"note": build} if build else {})})
        folder = os.path.dirname(p["manifest_path"])
        found = []
        for dirpath in [folder, os.path.join(folder, "LICENSES")]:
            if os.path.isdir(dirpath):
                found += [os.path.join(dirpath, f) for f in sorted(os.listdir(dirpath))
                          if LICENSE_FILE.match(f) and os.path.isfile(os.path.join(dirpath, f))]
        if not found:
            texts.setdefault(f"(no licence file in the package; licence: {p.get('license')}, see {url})", []).append(
                f"{p['name']} {p['version']}")
        for f in found:
            with open(f, encoding="utf-8", errors="replace") as fh:
                text = fh.read().strip()
            texts.setdefault(text, []).append(f"{p['name']} {p['version']}")

    extra = [{"name": n, "version": v, "license": lic, "url": url, "note": note} for n, v, lic, url, _, note in EXTRA]
    with open(os.path.join(ROOT, "app", "assets", "third_party.json"), "w", encoding="utf-8") as fh:
        json.dump({"other": extra, "crates": crates}, fh, indent=1, ensure_ascii=False)

    out = ["vNomen: third-party licences",
           "=" * 28,
           "",
           "vNomen itself is under the MIT licence (see LICENSE). The programs contain the",
           f"open-source work below: {len(crates)} Rust crates, two fonts, and, in the Windows",
           "installer, setup dialogs of the WiX Toolset. Each licence text is given once,",
           "followed by every component it applies to.",
           ""]
    for n, v, lic, url, path, note in EXTRA:
        out += ["-" * 78, f"{n} {v} ({lic}) {url}".replace("  ", " "), note, ""]
        if path:
            with open(os.path.join(ROOT, path), encoding="utf-8") as fh:
                out += [fh.read().strip(), ""]
        else:
            out += ["Microsoft Reciprocal License (MS-RL): https://opensource.org/license/ms-rl-html", ""]
    for text, users in sorted(texts.items(), key=lambda t: t[1][0].lower()):
        out += ["-" * 78, "Applies to: " + ", ".join(users), "", text, ""]
    with open(os.path.join(ROOT, "THIRD-PARTY-LICENSES.txt"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(out))
    print(f"{len(crates)} crates, {len(texts)} distinct licence texts")


if __name__ == "__main__":
    main()
