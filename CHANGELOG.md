# Changelog

All notable changes to vNomen. Downloads for each version are on the
[Releases page](https://github.com/tsumive/vnomen/releases).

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
