# Getting started

## The window

- **Introduction:** the first start of a new version opens a worksheet that shows how to use vNomen, with things to try. It is always at Help → **Introduction**.
- **Start window:** opens when vNomen starts after that. It has **New**, **Open…**, **New from template…** and the worksheets you used recently.
- **Ribbon:** the tabs across the top.
  - **Home:** new, open, save and PDF, undo, find, lining up regions, calculating, and the fonts of text and math.
  - **Insert:** math, text, plots, tables, pictures, and the definitions of another worksheet.
  - **Math:** what you type into a formula: roots, fractions, Greek letters, functions, loops.
  - **Solve:** equations, integrals, derivatives, sums, and symbolic math.
  - **Matrix:** matrices and vectors, their rows, columns and functions.
  - **Units:** the variables and units there are, a converter, and the common units.
  - **Page:** what the printed page looks like: paper, margins, header and footer.
  - **View:** what only the screen shows: page view, zoom, grid, sections, theme.
  - **Help:** the introduction, this guide, the syntax reference, and **About** (what vNomen is, and the licences).
  - **Plot** and **Table** appear at the end, in blue, while a plot or a table is selected.

  Double-click a tab to fold the ribbon away, and again to bring it back. In a narrow window, scroll a tab with the mouse
  wheel or the arrows at its ends.
- **File (blue tab):** New, Open, Save, Save as, Save as template. It also has four pages: **Recent**, **New from template**, **Export** (PDF, Word, web page) and **Settings**.
- **The page:** a sheet with a dot grid, where your regions sit.
- **Status bar:** messages, the number of regions, errors and overlaps (click them to jump there), calculation time and page zoom.

### Where commands moved in 0.6

| Command | Was on | Now on |
|---|---|---|
| Header, footer, project details | Header & Footer | **Page** |
| Page setup: paper, margins | View, Header & Footer | **Page** → Paper |
| Programming (`if`, loops), complex numbers | Solve | **Math** |
| `lsolve` | Matrix | **Solve** → Equations |
| *Evaluate* and *Show in unit* | Math, Units | **Math**, one button: `=` |
| Formula – Substitution – Answer (FSA) | Math | **Home** → Calculate |
| Math font | Math | **Home** → Font |
| Plot tools | Plot, always there | **Plot**, while a plot is selected |

## Your first calculation

![Defining values and showing a result](img/first-calculation.gif)

1. Click anywhere on the page. A blinking cursor shows a new **math region**.
2. Type `F=12 kN`. A new name followed by `=` becomes a definition, `F := 12 kN`.
3. Press **Enter** to finish the region, and **Enter** again to start a new one just below.
4. Type `L=5 m`, then `M=F*L/4`. Typing `/` makes a real fraction.
5. Type `M=`. `M` already has a value, so `=` now means *show it*: vNomen writes `15000 N·m`.
6. Type `kN*m` after the `=` to see the result in kilonewton-metres: `M = 15 kN·m`.

Now change `F` to `20 kN`: `M` follows at once. **F9** recalculates by hand when *Automatic*
(Home → Calculate) is off.

## Moving things around

- **Select a region:** click it. Drag it by its edge to move it. **Delete** removes it.
- **Select several:** drag a rectangle around them on empty space, and hold Shift to add to the selection. **Shift+click** adds one region, or takes it out. Then move them together.
- **Copy a region:** Alt+drag it.
- **Undo, redo:** Ctrl+Z and Ctrl+Y undo and redo anything.
- **Overlaps:** regions that overlap are outlined in orange. The status bar counts them, and clicking the count jumps to the next one.

## Saving

- **Save:** Ctrl+S saves to a `.vnomen` file, and Ctrl+Shift+S saves under a new name.
- **What's in the file:** the regions, their positions and the page settings. It's plain JSON, which is easy to keep in version control.
- **Opening:** Ctrl+O, a double-click on the file, or drop it on the window.
- **Changed elsewhere:** when another program or window has changed the file since you opened it, Save asks
  whether to replace it or to use another name, and auto-save leaves it alone.
- **From a newer version:** what this version does not know is kept when you save, and named when you open the file. A file
  it cannot keep whole does not open: "needs a newer vNomen".
- **Auto-save:** with auto-save on (File → Settings), your work is saved every few minutes. An untitled worksheet is kept as a copy listed under File → Recent.
- **After a crash:** changes that were not saved are kept. vNomen offers to open them, at once or at the next start.
- **Long calculations:** after a second, *Stop* in the status bar (or Esc) ends one. What is done stays; F9 calculates again.

## Templates

File → **New from template** starts a new, untitled worksheet from a finished one. Five are built in: the
introduction, a concrete beam of a special moment frame, a concrete column, a 3-storey concrete frame in an
earthquake, and a retaining wall. Your own are listed below them.

To make one, open a worksheet and choose File → **Save as template…**. Templates are ordinary
`.vnomen` files in one folder (`%APPDATA%\vNomen\templates` on Windows): delete or rename them there.
A template that reads other files (`include`, `READCSV`) needs their full path, or the new worksheet
saved next to them.

## If something goes wrong

- **A region shows an error:** it's underlined in red, with the message below it, such as `'L' is not defined`. Regions after it are still calculated.
- **A file does not open:** the message says why and what you can do. In a damaged file it names the region.
- **The app hits an unexpected error:** it keeps the worksheet, saves a rescue copy and says where it is. A report is
  written beside it, in `%APPDATA%\vNomen\crashes` on Windows.
- **Tell us:** Help → **About** has *Report a problem* and *Suggest a feature*. They open a form on GitHub with your
  version and system filled in. Nothing is sent until you submit it there.

Next: [Writing math](writing-math.md).
