# Changelog

All notable changes to vNomen. Downloads for each version are on the
[Releases page](https://github.com/tsumive/vnomen/releases).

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
