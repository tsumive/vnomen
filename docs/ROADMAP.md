# vNomen roadmap and feature list

Drafted 2026-12-13, after the v0.2.0 release. Sources: the v0.2.0 SRS (section 6.2, known
limitations), the v0.2.0 feature update list, the CHANGELOG, the source tree and the
GitHub repository (no open issues or pull requests yet).

Version numbers and priorities below are proposals. Tick a box when a feature ships, and move
items between versions as plans change.

Priority: **H** essential for that version, **M** important, **L** convenience.
Effort: **S** about a day, **M** a few days, **L** a week or more.

---

## Where v0.2.0 stands

Every item on the v0.2.0 feature update list shipped, and each one traces to the SRS:

| v0.2.0 request | Shipped as | SRS |
|---|---|---|
| Window listing the variables defined so far | Variables & units window (F3) | FR-UN-9 |
| Window listing the units the engine knows | Same window, units tab | FR-UN-9 |
| A name that starts a region is a variable, even if it is a unit name | Variable and unit can share a name | FR-UN-6, FR-UN-7 |
| Dot / scatter plots | Trace style: line, dots, both | FR-PL-3, FR-CL-6 |
| Auto-added result shown grey while typing | Grey result while typing | FR-ME-8 |
| Setting for keeping `:=` on copy, with a notice | Keep := when copying + status-bar notice | FR-IO-11 |
| Caret sized to sub/superscript | Caret size | FR-ME-9 |
| Help → About with description and licences | About window, MIT licence | FR-HS-2, NFR-LE-1 |

The start-window ASCII mark and the *nomen* dictionary entry are also in (`app/src/start.rs`).

---

## v0.2.1: hardening (patch) — shipped 2026-12-16

Nothing new for users to learn; makes 0.2.0 safer to build on.

- [x] **CI on every push and pull request** (H, S). Today `release.yml` runs only on version tags,
      so tests run only when releasing. Add a workflow that runs `cargo fmt --check`,
      `cargo clippy -- -D warnings` and `cargo test --workspace` on Windows and Linux.
      *Shipped as `.github/workflows/ci.yml`; the workspace was formatted with rustfmt first
      (one commit, listed in `.git-blame-ignore-revs`).*
- [x] **Helper for the CR-2 behaviour change** (M, S). When an older file has regions that hold only
      a unit (`A =`) and now show "not defined", say why in the error and offer a one-click fix.
      *Shipped as a clearer error and the status-bar link "Fix N units shown alone" (`1 A =`,
      undoable); results carry the fix as `fix` in JSON for `vnomen-cli` too.*
- [x] **More tests in the app crate** (M, M). The engine is well covered; the app has tests mainly in
      `editor.rs`. Add tests for selection, suggestions, clipboard round trips and the
      variable/unit name rule, and screenshot tests through `shot.rs`.
      *App tests 27 → 40. Screenshot tests: `tools/shot_check.py` (local, not in CI: it needs a
      window); region boxes are stored in `tests/shots/`, pictures stay on the PC that made them.*
- [x] **Bug reports from the field** (H, ongoing). Add issue templates (bug, feature) to the
      GitHub repository and link "Report a problem" from Help → About.
      *Bug reports keep coming in, so this stays open as a habit: read new issues each week.*

Also in 0.2.1 (found while testing):
- [x] The suggestion list moves above the region, or stays inside the page, instead of covering the
      ribbon or the status bar.
- [x] The page scrolls under the empty corner beside the suggestion list.

## v0.3.0: engine power — shipped 2026-12-18

Removes the known limitations in SRS 6.2 and adds the functions design calculations reach for most.

Symbolic algebra
- [x] **→ with matrix variables** (M, L): symbolic transpose, products, determinant and inverse of
      matrices that hold symbols. (Known limitation 1.)
      *Shipped: `A^T`, `A*B`, `A^n`, `det`, `inverse`, `trace` under →; det up to 6×6, inverse up to
      5×5 (`symbolic/matrix.rs`).*
- [x] **expand, factor, simplify, substitute without →** (L, M): numeric-mode versions, or a clear
      message pointing to →. (Known limitation 2.)
      *Shipped: with `=` they give the value; with symbols left over the error points to →.*
- [x] **Exact solve for cubics and quartics** and for systems of linear equations (L, M).
      (Known limitation 3.)
      *Shipped: Cardano / trigonometric form for cubics, biquadratic and Ferrari for quartics
      (`symbolic/exact.rs`; decimals when the exact quartic is longer than 600 characters);
      `solve([eqs], [vars]) →` by Cramer's rule.*

Numerics
- [x] **Systems of nonlinear equations** (H, L): a solve block (`given … find`) with several unknowns,
      units kept.
      *Shipped as the function `find([eq1; eq2], [x; y])` (Levenberg–Marquardt, start values from the
      definitions above) and as the `given … find` block, with inequalities.*
- [x] **Interpolation and lookup** (H, M): `linterp`, `cspline`, `lookup` on tables, for code
      tables and charts.
      *Shipped with `linterp2` (two-way tables) and `vlookup`; no extrapolation (`tables.rs`).*
- [x] **Statistics** (M, S): `mean`, `median`, `stdev`, `var`, `percentile`, `count`.
- [x] **Ordinary differential equations** (L, L): `odesolve` with a fixed-step RK4 and an adaptive solver.
      *Shipped as `odesolve` (Dormand–Prince 5(4)) and `rkfixed` (RK4); they return a table of t and y.*

Units
- [x] **User-defined units** (H, M): e.g. `tonf := 9.80665 kN` usable as a unit, saved with the worksheet.
      *Shipped with the keyword: `unit tonf := 9.80665 kN` (before 0.3 that line was a syntax error, so
      no older worksheet changes meaning).*
- [x] **Default unit system per worksheet** (M, M): show results without a typed unit in SI, kN-m,
      or US (kip-ft) instead of base SI.
      *Shipped with N-mm and kip-in too; stored as `format.units`, so `file_version` stays 1 (older
      versions ignore it and show SI).*

Data
- [x] **Read CSV into a matrix** (M, M): `READCSV("file.csv")`, path relative to the worksheet,
      re-read on recalculation.
      *Adds text literals (`"…"`) to the language, used only for file names.*

### Added before release (were 0.3.x)

- [x] **`given … find` solve block** spanning several regions: `given`, then one condition per region
      (equations and inequalities), then `find(x, y)`. Inequalities choose between solutions.
- [x] **File names with spaces typed in the app**: quoted text keeps spaces and is drawn as typed.

## v0.4.0: reports — shipped 2026-12-23

What a checker sees: page furniture, tables and pass/fail at a glance.

- [x] **Headers, footers and page numbers** (H, M) on page view, PDF and Word export, with fields for
      project, title, author, date and "page n of m".
- [x] **Table region** (H, L): rows and columns of text, numbers and results, exported to Word as a
      real table.
- [x] **Check display** (M, M): a comparison such as `η ≤ 1` shown as OK / NOT OK in colour, and listed in
      a summary of failed checks in the status bar.
- [x] **Plots for reports** (M, M): axis titles with units, log axes, a second y-axis, text labels on
      points, and Copy plot as picture.
- [x] **Rich clipboard on Linux** (M, M): equations for LibreOffice/Word on the Linux clipboard
      (`text/html` with MathML). (Known limitation 4.) Not yet tried with LibreOffice on a real desktop.
- [x] **Worksheet references** (M, L): include the definitions of another `.vnomen` file (e.g. a
      shared materials sheet), recalculated when it changes.
- [x] **Templates** (L, S): File → New from template, with the bundled RC examples as the first ones.

## v0.5.1: polish, motion and macOS preview — shipped 2026-12-23

There is no v0.5.0 release: its work comes out together with the animations (decided 2026-12-23). The
calculation engine gets no new features here.

Build plan: [PLAN-0.5.md](PLAN-0.5.md).

- [x] **Edge cases** (H, M): first the ones that can lose work (auto-save of untitled worksheets, a file
      changed by another program), then misleading results and messages.
- [x] **Polish** (M, M): go through every window, tab and message on all three systems, and fix what looks or
      behaves unevenly.
- [ ] **macOS build, preview** (H, L): it builds from source; the universal binary, the `.dmg` and a rich
      clipboard for macOS are still open. Marked as a preview, because nobody has tried it by hand on a real Mac. Since 2026-12-23 it is not part of the
      automatic checks either.
      Out of scope in SRS 1.2; the scope change was decided on 2026-12-23.

Decided on 2026-12-23: **vNomen does not need to be code-signed**, on any system. Windows SmartScreen and
macOS keep warning the first time, and the README says how to go on. (Known limitation 5 stays.)

### Motion

Animation throughout the program, following the
[Fluent 2 motion principles](https://fluent2.microsoft.design/motion). In 0.4 only a few things
moved (caret, page zoom, the flash on "go to error", the loading look, the start backdrop), each with its own timing.

| Principle | In vNomen |
|---|---|
| **Functional** | Motion explains what happened: where a region went, what recalculated, which check failed. Nothing moves only for show. |
| **Natural** | Things speed up and slow down as real objects do. Small things move faster than large ones. |
| **Consistent** | One shared set of durations and curves. The same action moves the same way everywhere. |
| **Appealing** | Smooth and quiet, with a little delight where it does not get in the way, such as the start page. |

- [x] **Shared motion module** (H, M): Fluent's durations and curves in one place (`app/src/motion.rs`). The canvas takes half of
      Fluent's times. The
      caret's blink and the loading look keep their own rhythm.
- [x] **Animation setting** (H, S): on, off, or as the system says ("Animation effects" in Windows, "Reduce
      motion" on macOS). With it off everything still works and nothing is hidden.
- [x] **Windows, menus and messages** (H, M): dialogs and menus appear and leave softly; tooltips, the
      suggestion list and status messages appear softly.
- [x] **Ribbon, File window and start page** (M, M): a quick fade between tabs and pages, not large slides;
      hover states of buttons.
- [x] **The worksheet** (H, L): regions glide when others make room, on undo and redo, and when dropped; new
      regions appear and deleted ones fade; scrolling to a search result or an error eases.
- [x] **Results and checks** (M, M): a changed result is briefly marked; OK turning into NOT OK is noticeable.
- [x] **Plots and panels** (L, M): zoom and "fit" of plots, the Syntax panel.
- [ ] **Table rows** (L, S): a new row grows in. For now it is there at once, and what is below glides.

`tools/motion_check.py` looks at the animations half-way, and that nothing but the drawing changes.

Rules for all of it: typing, the caret and calculation never wait for an animation; a new action cuts a
running one short; nothing flashes; an idle window draws nothing extra (0.3 worked to get the graphics load
down); PDF, Word, print and screenshot runs never catch a half-finished animation.

### Also asked for

- [x] **Align regions** (H, S): left, on their `=`, in the middle, right, from the right-click menu.
- [x] **Right-click menus** (M, S): icons, shortcuts, headings and submenus, modelled on Word's.

## v0.6.0: a ribbon in order, 3-D plots, Σ and Π, and an introduction — shipped 2026-12-24

Build plan: [PLAN-0.6.md](PLAN-0.6.md).

### The ribbon

Approved on 2026-12-23. Today some commands are on two tabs, some are on the wrong one, the Units tab is cut off in a
1200-point window, and the Plot tab is grey most of the time. Worksheets, exports and calculations do not change.

Rules, also for commands added later:

1. Each command has one place on the ribbon. Shortcuts and right-click menus may repeat it.
2. Tabs follow the work: write, calculate, lay out, view.
3. What is saved in the worksheet and changes the printed page is on **Page**; what only changes the screen is on
   **View**.
4. Tools for one kind of object show only while that object is selected.

| Tab | Groups | What changes |
|---|---|---|
| **Home** | Worksheet, Edit, Arrange, Calculate, Font | *Align* is new; *FSA* joins Calculate; the math font sits under the text font |
| **Insert** | Regions, Pictures, Other worksheet | *Include* gets its own group |
| **Math** | Operators, Greek, Functions, Programming, Complex | everything typed into a formula |
| **Solve** | Equations, Calculus, Symbolic | gains `lsolve` and `==`, loses Programming and Complex |
| **Matrix** | Insert, Rows & columns, Matrix functions, Vectors | loses `lsolve` and the duplicates |
| **Units** | Tools, SI groups, US customary | *Variables & units*, *Conversion table* and *All units* come first; US units are together |
| **Page** | Paper, Header & footer, Texts, Project details | replaces Header & Footer |
| **View** | Layout, Page zoom, Show, Interface | *Page setup* leaves; *Sections* joins Show |
| **Help** | Help | no change |
| **Plot** (selected) | View, Style, Report | the mouse hints move to a tooltip and the user guide |
| **Table** (selected) | Rows, Columns, Delete | new, with the commands of the right-click menu |

- [x] **Page tab** (H, M): paper size, orientation and margins in one click each, *Page setup…* for exact values, and
      the "Use 20 mm" warning beside the margins.
- [x] **Page view in one place** (H, S): on View, plus a button in the status bar beside the zoom, so that it is in
      reach from every tab. Switching on a header or footer still switches page view on.
- [x] **Commands sorted, duplicates removed** (H, M): Home, Insert, Math, Solve, Matrix and Units as in the table.
      *Evaluate* and *Show in unit* become one command.
- [x] **Plot and Table tabs only when selected** (M, M): at the end of the row in an accent colour. vNomen does not
      switch to them by itself.
- [x] **Everything fits** (M, S): each tab is complete in a 1200-point window. On Home, *Copy results* becomes
      icon-only first.
- [x] **User guide and pictures** (M, S): where each moved command is now.

### Added on 2026-12-24

- [x] **Surface and contour plots** (H, L): of a function of x and y or a matrix of heights, in every export too.
- [x] **Σ and Π in natural notation** (H, M): index, bounds and term are typed where they stand.
- [x] **Introduction worksheet** (H, M): how to use vNomen, with the shortcuts; shown at the first start of a new version.
- [x] **Regions right of the page** (H, M): with page view off the page grows to hold them, so they can be selected and
      moved.
- [x] **Shift+click** (M, S) adds a region to the selection, or takes it out.
- [x] **Section names** (H, S) can be typed again: the menu closed at a click into the field.
- [x] **Text boxes** (H, S): handles set the width, the font stays; text at the page's edge does the same as a formula.
- [x] **Sub- and superscripts in text** (H, S) are off the baseline at every line spacing.
- [x] **Fonts in plots** (M, S): font, size, bold and italic of the axis titles and of the numbers.

### Two more examples

Added on 2026-12-23. The beam and column examples check sections; neither uses symbolic math, solve blocks, linear
systems or differential equations. Two worksheets in the same style show these, and join File → New from template.

- [x] **Seismic analysis of a 3-storey RC frame** (M, M), `examples/frame_seismic.vnomen`: storey stiffness, the
      frequency equation with `→`, periods and mode shapes, an ASCE 7 design spectrum, drift checks, the base shear
      scaled to the static method, and the roof's movement over time with `odesolve`.
- [x] **Cantilever retaining wall** (M, M), `examples/retaining_wall.vnomen`: earth pressure with a surcharge, the
      safety against overturning and sliding, bearing pressure under the base, the base width from a solve block, the
      stem's reinforcement (ACI 318-19), and the wall and its pressures drawn to scale.
- [x] **Results confirmed** (H, S): the code factors compared with published summaries of ASCE 7 and
      ACI 318-19 (not the standards themselves; the worksheets say so), the main results compared
      with a calculation made outside vNomen, and both worksheets run in CI with `vnomen-cli run --checks`.

## v1.0.0: stable — shipped 2026-12-24

Build plan: [PLAN-1.0.md](PLAN-1.0.md).

- [x] File format frozen: `file_version` changes only with a migration that older files go through.
- [x] CLI, JSON-lines and MCP commands frozen and versioned.
- [x] The user guide covers every feature added since 0.2.0, with an updated SRS.
- [x] No known data-losing bugs; crash reports (FR-HS-4) reviewed. The graphics card was lost in NVIDIA's
      Vulkan driver; Windows now draws with DirectX 12, and a worksheet survives such a crash.

---

## Backlog (not scheduled)

| Idea | Area | Notes |
|---|---|---|
| Collaborative editing | Product | Out of scope in SRS 1.2. |
| Cloud storage | Product | Out of scope in SRS 1.2; conflicts with NFR-SE-1. |
| Localised interface | UI | Strings are in the code today; would need extraction first. |
| Units in matrix columns | Units | Different unit per column, e.g. a load table. |
| Excel export of results | IO | Names, values and units as rows. |
| More MCP tools | CLI | e.g. `export_docx`, `export_pdf`, `list_units`. |
| Flatpak or AppImage | Linux | Was in v0.5. AppImage first: Flathub refuses AI-written manifests and very new projects. |
| Update notice | App | Was in v0.5. Opt-in and off by default, or only a link to the releases page: NFR-SE-1 promises no network connections. |

## How to update this list

1. When a version is planned, copy its items into a "feature update list" like the v0.2.0 one.
2. When it ships, tick the boxes here, add the CHANGELOG entry, and trace new requirements in the SRS
   (section 6.3).
