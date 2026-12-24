# Changelog

All notable changes to vNomen. Downloads for each version are on the
[Releases page](https://github.com/tsumive/vnomen/releases).

## 1.0.0

The worksheet file, the command line, the JSON lines and the MCP tools are now a promise: what works with 1.0 works with
every 1.x. See [FILE-FORMAT.md](docs/FILE-FORMAT.md) and [CLI.md](docs/CLI.md).

### New
- **Stop a calculation** that takes longer than a second: *Stop* in the status bar, or Esc. What was calculated by then
  stays; the other regions say that they were stopped. A change to the worksheet also ends the calculation before it,
  which used to go on in the background.
- **Worksheets of newer versions lose nothing.** Fields this version does not know are kept when it saves the file, and
  named when it opens it.
- **The user guide is complete:** a [function reference](docs/manual/functions.md) has every built-in function with an
  example, and what was added since 0.2 has its place. [What 1.0 promises](docs/manual/promises.md) says what stays the
  same. For contributors, [docs/SRS.md](docs/SRS.md) lists what vNomen has to do and the test that shows it.
- `vnomen-cli --timeout SECONDS` stops a calculation; with `serve`, each request.
- `vnomen-cli --version`. The answer to `commands` and the MCP server's details have a protocol number, 1.

### Changed
- **After a crash** vNomen can start again with the worksheet, and otherwise offers it at the next start. It opens as the
  changed state of its own file, so that Save puts it where it belongs.
- **`vnomen-cli run` shows the worksheet's own decimals** instead of always 6; `--decimals` still sets them. `value` in
  `--json` is the same as before.
- **A mistyped flag of `vnomen-cli` is an error** (exit code 2), and so is an argument too many. `run sheet.vnomen
  --chekcs` used to go on without the checks. A wrong call now gives a short message instead of the whole help.
- **A mistyped parameter in JSON lines and MCP is an error** that names it, and so is one of the wrong type.
- Renamed in the replies of JSON lines and MCP, for programs that read them: the number of regions after `load` and
  `save` is `region_count` (was `regions`), and `remove_region` answers with `region_id` (was `removed`).
- Renamed, with the old names still working: the MCP tool `export_worksheet` (was `export_html`; it writes Word documents
  too), and `--y-min`, `--y-max`, `--z-min`, `--z-max` of `vnomen-cli plot` (were `--ymin`, …).
- An unknown kind of region, paper or plot is reported as "needs a newer vNomen" instead of as damage. A damaged file
  names the region.

### Fixed
- **Word documents:** a formula or plot with another region close below it could end up in a column too narrow to show
  it. Regions below each other now share a column, and a note beside a formula is as far down as on the page.
- A setting changed within a moment of an undo or of another edit could not be undone: decimals, units, paper, header and
  plot options.
- **`polyroots`, and `solve` where it uses it,** gave `NaN` for large coefficients or many roots. A root that occurs more
  than once could be off in the sixth digit, or complex. Both are right now, and `polyroots` says so if it ever does not
  find all roots.
- `vnomen-cli … | head` no longer ends with a crash message.
- **vNomen closed by itself now and then on computers with an NVIDIA card**, also in a sleeping laptop, because NVIDIA's
  Vulkan driver took the card away. On Windows it now draws with DirectX 12, which does not do that.
- A crash while the window was painted lost the changes that were not saved. They are kept now, and the crash report names
  the reason.
- Two regions with the same id in a file (made by a script) showed the result of the first one twice. The second now
  gets an id of its own when the file is opened, and vNomen says so.
- A position too large for a page was saved in a way that made the worksheet impossible to open again.
- A file asking for tens of thousands of decimal places crashed vNomen.
- A text script with a very long calculation opens; the window stood still before. Exporting to Word or as a web page
  no longer waits for such a calculation either.

## 0.6.0

A ribbon in order, 3-D plots, Σ and Π as you write them, and an introduction for new users. A worksheet with a
surface or contour plot needs 0.6.0 or newer; all others keep their format.

### New
- **Introduction:** the first start of a new version opens a worksheet that shows how to use vNomen, with things to
  try and their shortcuts. It is always at Help → Introduction.
- **Surfaces and contour lines** of a function of x and y, or of a matrix of heights: Insert → Plot. Drag a surface to
  turn it. Units, titles, own contour heights and a colour scale; in PDF, Word and web pages too, and in `vnomen-cli
  plot --surface` and `--contour`.
- **Σ and Π** look as they are written: `\sum` or `\prod`, then the index, both bounds and the term, each typed where it
  stands. Worksheets that use `sum(f, k, a, b)` show it at once.
- **Shift+click** adds a region to the selection, or takes it out.
- **Regions beside the page:** with page view off the page grows to the right to hold them, so they can be selected
  and moved back.
- **Fonts in plots:** font, size, bold and italic for the axis titles and for the numbers, on the Plot tab. In PDF, Word
  and web pages too.
- **Resize a text box** with the handles on its left and right edge: the lines wrap again and the font keeps its size.
  What the text would cover moves down, also while you type.
- **Two more examples:** a 3-storey concrete frame in an earthquake (ASCE 7-16) and a cantilever retaining wall
  (ACI 318-19), under File → New from template.
- **Ctrl+T** inserts a table and **Ctrl+G** a plot, of the selected function if there is one. **Ctrl+A** selects all
  regions.

### Changed
- **The ribbon is in order.** Every command has one place, and every tab fits a 1200-point window. A **Page** tab has the
  paper, margins, header and footer; **Plot** and **Table** tabs show while one is selected. The user guide lists what
  moved (Getting started → Where commands moved in 0.6).
- Page view has a button in the status bar.

### Fixed
- The name of a section can be typed again: a click into the field closed the menu. Renaming is one step for Undo.
- Text typed past the edge of the page ran off it. It now does the same as a formula: page view wraps it or moves it to
  the left margin, and without page view the page grows.
- Subscripts and superscripts in text are low and high beside the text, at every line spacing. They were small letters
  in the middle of the line.

## 0.5.1

Polish and motion: animation throughout the program, aligned regions, and many small fixes. There is no 0.5.0
release; its changes are in this one. Worksheets keep their format.

### New
- **Animation:** regions glide when others make room, on undo and redo, and when dropped; new ones appear and
  deleted ones fade. A changed result is marked for a moment, and a check that turns NOT OK gets a red outline.
  Dialogs, menus, ribbon tabs, the File window, the Syntax panel and the axes of plots move softly too, and going to
  a search result or an error scrolls there. Typing and calculating never wait for it.
- **Align regions:** select one or more, right-click, and line them up left, on their `=`, in the middle or right.
  A single region lines up on the page.
- **File → Settings → Animation:** on, off, or as the system says (Windows: Accessibility → Visual effects).
- **macOS, as a preview, to build from source** (see the README; there is no download): worksheets open from
  Finder, and Quit asks about unsaved changes. Nobody has tried it on a real Mac, and the later changes of this
  version have not been built there.
- A worksheet dropped on the window opens.

### Changed
- **Right-click menus** on the page have icons, shortcuts and more room. Those of a table are grouped.
- `tan(90 deg)` is an error instead of a very large number.
- A failed check whose two sides look the same after rounding (`1 ≤ 1`) shows the digits that differ.
- Clearer message when `→` cannot use a matrix.
- **Dialogs** keep the page behind them still, open clear of the ribbon, close with Esc and accept with Enter.
  Esc also closes Variables & units, Unit conversion and Plot options.
- **Narrow windows:** a ribbon tab that does not fit scrolls (arrows at its ends, or the mouse wheel), and the
  zoom slider no longer covers the status bar.
- Notes, captions and the dark theme's texts are easier to read; empty check boxes have an outline.
- Variables & units shows values as you typed them (28 MPa, not 28000000 Pa) and names with subscripts.
- Messages about files say what went wrong and what to do about it.
- New icons for the plot grid, legend and line styles.

### Fixed
- Page view: a region near the right margin jumped to the left edge while it was being typed, because of the error
  message under it. It now stays until you finish, and messages under a region no longer move it or others.
- Auto-save: a second untitled worksheet no longer overwrites the saved copy of the first one.
- Saving a file that another program or window has changed asks first, and auto-save leaves it alone.
- The Syntax panel was cut off at its left side.
- Undo takes back a new text region in one step, the room made for a new region, the first thing typed in a new
  worksheet, and changes of decimals and units. Clicking an empty spot of the page no longer clears Redo.
- The window no longer stands still for many seconds when a recent file is on a network drive that is gone.
- Linux and macOS: saving no longer replaces a read-only file. A failed save leaves no temporary file behind.
- Save as PDF warns about regions wider than the sheet, and leaves out the hint of an empty plot.
- Small windows and display scales up to 200 %: every ribbon tab, File command and dialog button can be reached.
- Crash reports no longer call the local time UTC.

## 0.4.0

Reports: what a checker sees at a glance. Checks that say OK or NOT OK, tables, headers and footers,
better plots, shared worksheets and templates.

### New
- **Checks.** A comparison shown as a result (`M_u <= φM_n =`) reads **OK** in green or **NOT OK** in
  red, on the page and in every export. The status bar counts the failed ones and steps through them.
  `vnomen-cli run --checks` exits with 1 when a check fails.
- **Tables.** Insert → Table, or paste rows from Excel. Cells hold text or formulas (`=M_u = kN*m`,
  `=M_u <= M_n`). Word gets a real table with a repeating heading.
- **Header & Footer tab.** Project, title, author, date, file and page numbers at the top and bottom of
  every page, in page view, PDF, Word and the web page. Each can be switched off without losing its texts.
- **Plots for reports.** Axis titles and units, logarithmic axes, a second y-axis, names beside points,
  and Copy as picture.
- **Shared worksheets.** `include "materials.vnomen"` brings in the variables, functions and units of
  another worksheet. When that file is saved, the open worksheet recalculates by itself. Double-click
  the region to open the file.
- **Templates.** File → New from template, with the two concrete examples and your own (File → Save as
  template).
- **Linux:** copied regions reach other programs as equations and plain text, as on Windows.
- `vnomen-cli serve`: `set_report` and tables; the MCP server has `add_table`.

### Changed
- A comparison alone in a region shows OK or NOT OK instead of 1 or 0. In formulas and in JSON its value
  is still 1 or 0.
- `a < b < c` now means `a < b` and `b < c`. Before, it compared the result of `a < b` with `c`, which
  could pass a check that fails.
- PDF pages: a region that would be cut by the end of a page moves to the next one, as in page view.
- A worksheet with a table, or a plot with axis units or a second y-axis, does not open in 0.3 or older.
- The concrete examples have checks, a summary table, and a header and footer.

### Fixed
- A changed paper size or margin counts as an unsaved change.
- Dates in print labels and file names use local time, not UTC.
- Names such as `h_b` or `A_top` after a number are no longer coloured as units.
- A file name with `_` or `/` in quotes is typed and drawn as it is.
- `vnomen-cli export` keeps the worksheet's decimal places and other number settings instead of
  resetting them to 6 decimals.
- Long text with a width stays inside the page in the web page export.

## 0.3.0

More engine: your own units, results in kN·m or kip·ft, code tables, statistics, systems of
equations, differential equations, data from CSV files, and more exact algebra. Older worksheets
calculate as before.

### New
- **Your own units.** `unit tonf := 9.80665 kN` defines a unit for the worksheet: `P := 12 tonf`,
  `P = tonf`. It is offered while typing, drawn as a unit, and listed in Variables & units.
- **Units of results** (File → Settings → Results): show results without a typed unit in kN and m
  (`15 kN·m`, `kPa`), N and mm (`N·mm`, `MPa`), kip and ft (`kip·ft`, `ksf`) or kip and in
  (`kip·in`, `ksi`) instead of base SI. Saved with the worksheet. `vnomen-cli --units` does the
  same on the command line.
- **Code tables:** `linterp` (straight lines), `cspline` (smooth), `linterp2` (two-way tables),
  `lookup` (the band a value falls in) and `vlookup`, with units. A value outside a table is an
  error, never a silent extrapolation.
- **Statistics:** `median`, `stdev`, `var`, `percentile`, `count` (next to `mean`).
- **Systems of equations:** `find([eq1; eq2], [x; y])` solves several equations, linear or not,
  from the start values defined above, with units. Or write them as a **solve block**: `given`,
  one equation per region, inequalities (`x < 0`) to pick a solution, then `find(x, y)`.
- **Differential equations:** `odesolve(f, t, y, y0, t0, t1)` solves y′ = f(t, y) (also systems,
  with a vector y) and gives a table of t and y; `rkfixed` uses fixed Runge–Kutta steps.
- **CSV files:** `READCSV("loads.csv")` reads a table next to the worksheet into a matrix. Heading
  rows are skipped, semicolon files with decimal commas work, and cells may carry units. The file is
  read again at every recalculation.
- **Exact algebra (→):**
  - cubics and quartics are solved exactly (`solve(x^3 - 2, x) →`);
  - linear systems too: `solve([x + y == 3; x - y == 1], [x; y]) →`;
  - matrices of symbols: `[a, b; c, d]^T`, products, powers, `det`, `inverse` and `trace`.

- **Start page:** a soft, slowly moving colour backdrop below the content (it rests after a minute
  without input), and one-colour icons that turn a strong blue when pointed at.

### Changed
- `expand`, `factor`, `simplify` and `substitute` with `=` now give the value (using the variables
  defined above) instead of asking for `→`.
- A matrix whose elements have different units shows each element in the worksheet's units of
  results.
- Text in quotes (a file name) is drawn as typed, spaces and dashes included.
- `given` alone in a region now opens a solve block; a variable named `given` still works with
  `given =` or in formulas.

### Fixed
- Less work for the graphics card:
  - vNomen draws on the card the screen is connected to. Before, it always asked for the
    high-performance one, which on most laptops wakes a separate GPU just to show a worksheet
    (`WGPU_POWER_PREF=low` or `high` still decides).
  - The blinking caret redrew the window at the screen's full rate during each fade (about 45
    frames a second on a 120 Hz screen); it now needs about 10.
- The Open button on the start page showed no icon.
- Windows (About, Variables & units) could be covered by grey while a slow calculation ran; the
  grey now stays on the page, below every window.
- The Variables & units window could not be made narrower than its widest row; long values are now
  cut short, with the whole value on hover.

### Behind the scenes
- New engine modules for tables, CSV files, symbolic matrices and exact roots; the numeric solvers
  gain Levenberg–Marquardt, RK4 and Dormand–Prince. Engine tests 79 → 98.

## 0.2.1

A patch release: nothing new to learn, a few rough edges fixed, and more checks behind each release.

### New
- **Fix units shown alone.** Since 0.2.0, a region such as `A =` asks for a variable `A`, so in
  older worksheets a unit on its own shows "not defined". The error now says why
  (`'A' is not defined (A is the ampere unit; since 0.2.0, write 1 A = to see it)`), and the
  status bar offers **Fix N units shown alone**: one click writes these regions as `1 A =`,
  which shows the unit. Ctrl+Z undoes it. `vnomen-cli` gives the same fix as `fix` in JSON.
- **Report a problem** and **Suggest a feature** in Help → About open a form on GitHub, with your
  vNomen version and operating system filled in. Nothing is sent until you submit it there.

### Fixed
- The list of suggestions while typing a name no longer covers the ribbon or the status bar:
  near the bottom of the window it opens above the region, and it always stays on the page.
- The page scrolls with the mouse wheel next to the suggestion list (under the box describing
  the chosen name); before, that corner did not take the wheel or clicks.

### Behind the scenes
- Every change to the code is now checked on Windows and Linux (formatting, lints and tests),
  not only when releasing.
- More tests: selection, suggestions, copying to Word and between windows, and screenshot checks
  of the example worksheets.

## 0.2.0

This version changes how a name that is both a variable and a unit is read (see Changed), so a few
older worksheets may show a new "not defined" error where a region held only a unit.

### New
- **New colour palette:** five hues (red, mustard, turquoise, azure, fuchsia) at matched
  lightness, with one tone for the light theme and one for the dark. Units, the `=` of results,
  errors, warnings, selection, links, the VAR / FUNC badges, plot traces and sections all use it.
- **Ribbon icons use colour only where it means something:** red for Delete and PDF, mustard for
  Open, turquoise for New, Recalculate, Picture, the CLI and the unit tools; the rest stay in the
  text colour. Unavailable buttons are all grey.
- **Page setup** has its own icon (a page with a gear), so it no longer looks like Page view.
- **Variables & units window** (Units → Variables & units, or F3):
  - the variables and functions defined so far, with their values; click one to go to it;
  - every unit vNomen knows, with its name and quantity; click one to insert it.
- **Select part of a formula** while typing: Shift+arrows, Shift+↑ for the structure around the
  caret, Ctrl+A, mouse drag, double- and triple-click. Selections always hold whole fractions, roots
  and matrices. Typing replaces the selection; `/` `^` `(` `\` `|` wrap it; Ctrl+C / X / V copy, cut
  and paste pieces between regions with their structure kept.
- **Suggestions while typing a name** in a math region: the variables defined above, the built-in
  and your own functions, and the matching units, each marked with a VAR, FUNC or UNIT badge, with the value or meaning beside the list.
  ↑ ↓ choose, Tab inserts, Esc hides. The list opens below the region, so it never covers an error.
- **Scatter plots.** A plot trace can be drawn as a line, as dots, or as both (Plot → Style, for
  every trace or for each one). Saved with the worksheet, and in `vnomen-cli` as `styles`.
- **About** (Help → About):
  - what vNomen is;
  - its licence;
  - every font and library inside it, with its licence and a link;
  - all licence texts.
- **vNomen is open source under the MIT licence** (`LICENSE`). `THIRD-PARTY-LICENSES.txt` comes with
  every download.
- **Setting: Keep := when copying** (File → Settings → Copying). Off by default: math pasted into
  Word writes a definition as `=`. Each copy says in the status bar which way it is set.

### Changed
- **A variable and a unit can share a name** (may change older worksheets).
  - `A := 300 mm^2` defines a variable even though `A` is the ampere, and no longer warns.
  - After a number (`2 A`) and after a result's `=` (`I = A`) the name is still the unit.
  - Typing `A=` turns into `A :=`.
  - A unit on its own (`A =` with no variable `A`) is "not defined" instead of showing the unit.
- Dragging inside the region you are typing in selects part of the formula; to move the region,
  press Esc first and then drag it.
- While you type a region, the result vNomen adds after `=` is grey. It turns black when you finish
  the region, so it is not mistaken for what you typed.
- The caret is as tall as the text beside it: small in a math subscript (`B_top`) and superscript,
  and next to superscript and subscript in a text region.

## 0.1.3

### New
- **User guide**, built into the app: Help → **User guide** or **F1** opens it in your browser,
  offline. It covers:
  - typing math, units, functions and matrices;
  - text, sections and pages, plots and export;
  - every shortcut, the settings, and scripts and AI agents (CLI, JSON, MCP).

  It has a chapter list, links between chapters, a search box that filters and highlights as you type, and
  short animations of the essentials. The chapters are also in `docs/manual`.
- **Windows installer** (`vnomen-…-windows-x64.msi`):
  - installs for all users into Program Files, with a Start menu entry;
  - opens `.vnomen` files with vNomen and shows its icon on them;
  - puts `vnomen-cli` on the PATH;
  - a newer MSI upgrades in place, and Settings → Apps uninstalls it.

  The zip stays as the portable build.
- **Plus Jakarta Sans is built in**: text regions look the same on every computer, with nothing to
  install. A Word export still names the font, so Word uses a similar font where it is not
  installed.
- Typing `"` in a new region makes it a text region, as the Insert → Text tooltip says.

### Changed
- The Syntax panel moved to **Shift+F1**. Help → **CLI / AI** opens the user guide's chapter on
  scripts and AI agents.
- Windows shows the app as **vNomen** in Task Manager and in file properties (it was "app").

## 0.1.2

### New
- **Example: RC column, ACI 318-19 (SI units)** (`examples/rc_column_aci.vnomen`). A tied rectangular
  column with bars on all four faces:
  - bar and tie limits;
  - the P–M interaction diagram by strain compatibility, nominal and design (φ, 0.80·P₀ cap);
  - each load case checked along its line from the origin, with the cases drawn on the diagram.
- New app icon.

### Improved
- **RC beam example** (`examples/rc_beam_smf.vnomen`) is easier to read:
  - every check shows demand next to capacity and a utilization η, and a result block lists the bars, hoop spacing and the largest η;
  - results show 3 decimals instead of 6;
  - spacing is even and nothing is cut at page breaks;
  - the helper definitions for the drawings sit in a folded section.
- Plots of computed point lists (curves, drawings) are drawn as clean lines. Dots now mark only
  small data sets of 30 points or fewer.

### Fixed
- The released Windows app no longer opens a console window next to it.
- Opening a saved PDF no longer flashes a console window.
- A plotted curve with repeated points no longer turns the whole plot black.

## 0.1.1

### New
- Ctrl+F search: finds text in formulas, results and text regions, outlines every match, and steps through them.
- File window redone: Recent, Export and Settings pages, settings grouped, version shown.
- Start window side by side, with the meaning of the name on the right.
- Downloads for Windows and Linux (Fedora and other x86-64 distributions).

### Improved
- Copy to Word and the Word export write a definition `:=` as `=`.
- The Math font choice moved to the Math tab; all ribbon tabs have the same height.

## 0.1.0

- First version: worksheet with units, matrices, symbolic math, plots, sections and pages;
  PDF, Word and HTML export; the `vnomen-cli` command line and MCP server.
