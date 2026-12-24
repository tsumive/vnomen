<p align="center"><img src="assets/icon_256.png" width="96" alt="vNomen icon"></p>

<h1 align="center">vNomen</h1>

<p align="center"><b>Engineering calculations on a worksheet</b>: write formulas anywhere on the page, with units, and see the results update as you type.</p>

---

vNomen is a desktop calculator laid out like a sheet of paper. You click anywhere on the
page and type `F := 12 kN`, `L := 5 m`, `M := F*L/4`, then `M = kN*m`, and the page shows
**M = 15 kN·m** as proper 2-D math: fractions, roots, powers, matrices and subscripts.
Change `F` and everything below it recalculates. The page you work on is the report you hand in.

Everything is written in Rust, including the math engine: the parser, units,
matrices, symbolic algebra and plotting are all part of this project.

## What it does

- **Formulas where you put them.** Regions sit freely on the page and are evaluated in reading
  order (top to bottom, then left to right). A name must be defined above or to the left of where it is used,
  just as on paper.
- **Units that check your work.** Every quantity carries its dimension: `5 kN / 2 m^2` gives
  `2.5 kPa`, adding metres to seconds is an error, and you choose the unit a result is shown in
  (`M = kN*m`). SI and US customary units, prefixes, and a conversion table are built in; define
  your own (`unit tonf := 9.80665 kN`), and show every result in kN·m, N·mm, kip·ft or kip·in.
- **Formula – Substitution – Answer.** One click shows a calculation the way a checker wants it:
  `M := F·L/4 = 12 kN·5 m/4 = 15 kN·m`, with the `=` signs lined up.
- **Checks.** `M_u <= φM_n =` reads **OK** in green or **NOT OK** in red, and the status bar counts the
  ones that fail.
- **Matrices, complex numbers, functions.** `A := [1, 2; 3, 4]`, `A^-1`, `det(A)`, user functions
  (`f(x) := x^2 + 1`), recursion, `if`, ranges, sums, numeric solvers and integrals.
- **Engineering tools.** Systems of nonlinear equations (`find`), interpolation in code tables
  (`linterp`, `cspline`, `lookup`, two-way tables), statistics, differential equations
  (`odesolve`), and data from CSV files (`READCSV`), all with units.
- **Shared worksheets.** `include "materials.vnomen"` brings in the definitions of another worksheet,
  and follows it when it changes.
- **Symbolic math.** `diff(x^3, x) →` gives `3·x^2`; also simplify, expand, exact roots up to degree 4,
  linear systems, and matrices of symbols (`det([a, b; c, d]) →`).
- **Plots** of functions and points, with zoom and pan, axis titles and units, log axes and a second
  y-axis; and of two variables, as a **3-D surface** you turn with the mouse or as **contour lines**.
- **Tables** of text, results and checks; rows copied in Excel paste as a table.
- **Text and pictures** between the math, with fonts, bold/italic, sub/superscript and alignment.
- **Sections** that fold away or are left out of the calculation, page view with paper size and
  margins, and Ctrl+F search.
- **Ready for reports:**
  - **Headers and footers** with project, title, date and page numbers, and **templates** to start from.
  - **PDF**: pages as they print, with searchable text.
  - **Word (.docx)**: every formula becomes a real, editable Word equation, tables become Word tables, and
    plots become images.
  - **Copy and paste into Word**: copied regions arrive as Word equations, not pictures.
  - **Web page**: one HTML file with 2-D math and plots.
- **A command line and an AI tool.** `vnomen-cli` runs the same engine without a window: evaluate
  formulas, recalculate a worksheet, export it, or serve it to scripts and AI assistants
  (JSON lines or MCP). See [docs/CLI.md](docs/CLI.md).

## Try it

Download the latest build from the
**[Releases page](https://github.com/tsumive/vnomen/releases/latest)**.

### Windows (10 or 11, 64-bit)

1. Download one of:
   - `vnomen-<version>-windows-x64.msi`, the **installer**. It installs vNomen for all users, adds
     it to the Start menu, opens `.vnomen` files and puts `vnomen-cli` on the PATH. A newer MSI
     upgrades it in place; uninstall from Settings → Apps.
   - `vnomen-<version>-windows-x64.zip`, the **portable** build: unzip it anywhere and run
     `vnomen.exe`. There is nothing to install.
2. The first start opens an **introduction** to try things in (later: Help → Introduction). Ctrl+N makes a
   new worksheet. File → New from template has the examples of the `examples` folder:
   - `rc_beam_smf.vnomen`: a reinforced-concrete beam of a special moment frame (ACI 318-19), from
     flexure to hoop spacing, with drawings;
   - `rc_column_aci.vnomen`: a reinforced-concrete column (ACI 318-19) with its P–M interaction
     diagram and the load cases checked against it;
   - `frame_seismic.vnomen`: a 3-storey concrete frame in an earthquake (ASCE 7-16): vibration modes,
     response spectrum, drift checks and the movement over time;
   - `retaining_wall.vnomen`: a cantilever retaining wall: earth pressure, stability, the width of the
     base and the reinforcement of the stem (ACI 318-19).

Windows SmartScreen may warn about an unknown publisher, because the build is not code-signed.
Choose *More info → Run anyway*.

### Learning vNomen

Press **F1** (or Help → **User guide**) for the user guide. It opens in your browser and works
offline. It covers typing math, units, functions and matrices, text and pages, plots, export,
every shortcut, the settings and the AI-agent integration, with short animations of the
essentials. You can search it as you type. The same chapters are in
[docs/manual](docs/manual/index.md).

### Linux (Fedora and other x86-64 distributions)

```sh
tar xf vnomen-<version>-linux-x86_64.tar.gz
cd vnomen-<version>-linux-x86_64
./vnomen
```

To add vNomen to your application menu, run `./install.sh` from the same folder. It copies the
app to `~/.local/bin` and adds a menu entry with the icon; nothing needs root.
vNomen runs on Wayland and X11. File dialogs use your desktop's portal (GNOME, KDE and
others), so they look native. Pasting formulas into LibreOffice in a Wayland session is untested.

### macOS (preview)

vNomen also builds and starts on macOS, but as a **preview**: nobody has tried it on a real Mac yet, and changes are
not checked there automatically. There is no download yet; to try it, build it from source (below). Please
[report](https://github.com/tsumive/vnomen/issues) what does not work.

**[What 1.0 promises](docs/manual/promises.md):** worksheets keep opening and keep their results, and scripts keep working.

What changed in each version: [CHANGELOG.md](CHANGELOG.md).

## Build from source

You need [Rust](https://rustup.rs) (stable, 2024 edition).

```sh
git clone https://github.com/tsumive/vnomen.git
cd vnomen
cargo run --release -p app          # the desktop app
cargo run --release -p cli -- eval "F := 12 kN; L := 5 m; M := F*L/4; M = kN*m"
cargo test --workspace
```

On Fedora, install the build tools first:
`sudo dnf install gcc pkg-config libxkbcommon-devel wayland-devel libX11-devel fontconfig-devel`.

## How it is built

| Crate | What it holds |
|---|---|
| `engine` | The math: lexer, parser, evaluator, units, matrices, symbolic algebra, plots, worksheet model, file format, and the HTML and Word export. No GUI code, fully unit-tested. |
| `app` | The desktop app (egui): page canvas, structured math editor, ribbon, PDF output, clipboard. |
| `cli` | `vnomen-cli`: the engine from the command line, as a JSON-lines server and as an MCP server. |

Worksheets are saved as `.vnomen` files (JSON), which are easy to diff, script and generate:
[docs/FILE-FORMAT.md](docs/FILE-FORMAT.md). What vNomen has to do, and which test shows it: [docs/SRS.md](docs/SRS.md).

## Licence

vNomen is open source under the [MIT licence](LICENSE). It is built on open-source fonts and
libraries, each under its own licence: Help → **About** in the app lists them with links, and
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) holds every licence text. After changing
dependencies, run `python tools/third_party.py` to update both.

## Why "vNomen"?

**nomen** */ˈnoʊ.mən/* (*noun*, Latin, literally "a name"). It is the label that turns a lonely
`42` into `load_max = 42`, giving a number an identity, a paper trail, and a reason to behave.
Naming quantities is what a calculation sheet is for.
