# vNomen 0.4.0 build plan: reports

Drafted 2026-12-22 from the v0.4.0 section of [ROADMAP.md](ROADMAP.md) and the source at 390f9eb
(0.3.0). Goal: a worksheet that can be handed to a checker as it is, with page furniture, tables and
pass/fail at a glance.

Sizes are relative: **S** small, **M** medium, **L** large.

## Decisions to confirm

These end up in saved worksheets, so they are hard to change after release. Each has a default that
the rest of the plan assumes.

| # | Question | Default |
|---|---|---|
| 1 | Which comparisons become checks? | Every region whose result is a comparison (`η <= 1 =`), also in older worksheets: they show OK / NOT OK instead of 1 / 0. The value stays 1 or 0 in formulas and in JSON. |
| 2 | What can a table cell hold? | Text, or a formula starting with `=` that uses the names defined above. Cells cannot define names or refer to each other (no A1 references). |
| 3 | How is another worksheet referenced? | A math region `include "materials.vnomen"`. It brings in variables, functions and units under their own names, without a prefix. |
| 4 | When does the file version rise? | Files are written as version 2 only if they hold a table, or a plot with axis units or a second y-axis. All others stay version 1 and open in 0.3. |

Why version 2 at all: 0.3 rejects a file with an unknown region type as "the file is damaged". With
version 2 it says "this file needs a newer vNomen". `include` needs no new version, because 0.3 shows
it as an error in that region.

## Phase 0: groundwork (S)

Two existing bugs would undermine the new features, so they go first.

- [ ] **Chained comparisons are wrong.** `0 < x < 2` with x = 5 gives 1 (true), because it is read as
      `(0 < x) < 2`. With units it is an error. Make a chain mean `0 < x and x < 2`, also in `given`
      blocks. Without this fix a failing check could show OK. (`parser.rs`, `ast.rs`, `eval.rs`,
      `mathbox.rs`, app `math_render.rs`, `editor.rs`)
- [ ] **Page setup changes do not count as unsaved.** `Saved` in `app/src/files.rs` compares regions,
      number format and sections only, so a changed paper size can be lost on close. Headers would be
      lost the same way. Compare everything that is saved.
- [ ] **Dates are in UTC** (`today()` in `print.rs`): at UTC+7 the date is a day behind until 07:00.
      Use local time before a date is printed in a header.
- [ ] `file_version` written as 1 or 2 depending on content, with tests for both.

## Phase 1: checks (M)

First, because tables show checks too.

- [ ] `RegionResult.check: Option<bool>`, set when the statement is a comparison. Conditions of a
      `given` block are not checks.
- [ ] Green OK / red NOT OK after the formula, on the page and in PDF, Word and HTML. The words are
      always there, so it also reads in greyscale.
- [ ] Status bar: "2 checks failed", which steps through them like the error link does.
- [ ] CLI: OK / NOT OK in text output, `check` in JSON, and `run --checks`, which exits with 1 when a
      check fails. Without the flag the exit code stays as it is.

Done when: `M_u <= φM_n =` shows the right verdict in all four outputs, and a failing middle term of
a chained comparison gives NOT OK.

## Phase 2: headers, footers, page numbers (M)

- [ ] New `Worksheet.report`: project, title, author, date (automatic or fixed), and left / centre /
      right text for header and footer, with the fields `{project} {title} {author} {date} {file}
      {page} {pages}`. It cannot go in `PageSetup`, which is a small `Copy` type.
- [ ] A "Header and footer" part in the Page setup window, with a one-click standard layout. Offer to
      raise the top and bottom margins when they are too small (the default is 10.6 mm).
- [ ] Page view and PDF: drawn in `paint_sheets` and `render_sheets`, so the PDF text stays
      searchable. The page count comes from `sheet_count`, because page view shows one spare sheet.
- [ ] The print preview must refresh when a field changes (add `report` to its key), and the
      dialog's own page-number label must not print a second number.
- [ ] Word: real `header1.xml` / `footer1.xml` parts with PAGE and NUMPAGES fields.
- [ ] HTML: header once at the top and footer once at the bottom, without page numbers.

Done when: a three-page sheet shows "page n of 3" in page view, PDF and Word.

## Phase 3: plots for reports (M)

The plot is drawn by two separate painters (`to_svg` in the engine, `paint` in the app), so scales and
ticks move into shared engine code first. Otherwise each feature is written twice and can drift.

- [ ] Shared axis type: linear or log scale, ticks, data-to-page mapping.
- [ ] Axis titles, and **axis units**. Today x is a plain number and y is always base SI, so a moment
      diagram reads in N·m. With `x in m` and `y in kN*m` the curve is sampled and shown in those
      units, and a trace of the wrong dimension is an error.
- [ ] Log axes, sampled evenly in log space. A range that reaches zero or below is a clear error.
- [ ] Second y-axis, chosen per trace. Zoom, pan and "auto y" must handle both axes.
- [ ] Text labels on data points (`LC1; LC2; LC3`).
- [ ] Copy plot as picture, through the SVG-to-PNG path that Word export uses.
- [ ] Move the plot panel's extra options into a small window; the strip under the plot is full.

Done when: the P–M diagram of `rc_column_aci` has axis titles in kN and kN·m and labelled load cases,
and looks the same on the page, in PDF, Word and HTML.

## Phase 4: table region (L)

The largest item: a new region type touches every place that handles regions (page, clipboard, search,
Word, HTML, CLI server).

- [ ] Model: `RegionKind::Table` with column widths, alignment per column, number of header rows,
      borders and cells. Formula cells run through `evaluate_one`, so units (`=M = kN*m`) and checks
      work without extra code.
- [ ] Editing: click a cell, Tab / Enter / arrows to move, right-click to add or remove rows and
      columns, drag a border to resize. One undo step per cell edit.
- [ ] Paste rows from Excel (tab-separated text) as a table.
- [ ] Failed cells count in the errors and failed checks of the status bar.
- [ ] Export: a real Word table with repeating header rows, and `<table>` in HTML.
- [ ] CLI server / MCP: add, read and update tables.

Done when: a load table with a text column, computed values and an OK / NOT OK column survives save and
open, undo, copy and paste, and arrives in Word as an editable table.

Not in 0.4: merged cells, sums over cells, and splitting a long table over pages in page view and PDF.

## Phase 5: worksheet references (L)

- [ ] `include "file.vnomen"`: runs that worksheet and adds its definitions at this point. Paths are
      relative to the worksheet, as with `READCSV`, and files it reads resolve from its own folder.
- [ ] Errors: missing file, an error inside the file, and files that include each other (the message
      names the chain).
- [ ] Suggestions, Variables & units and Formula–Substitution–Answer know the included names. Typing
      must stay fast, so the parsed file is kept until it changes on disk.
- [ ] Recalculate when an included file changes: check its modification time every few seconds. This
      needs no new dependency.
- [ ] Double-click the region to open the file. The region shows how many definitions it brought in.

Done when: saving a change to f'c in a shared materials sheet updates an open beam sheet by itself.

## Phase 6: templates and Linux clipboard (S + M)

- [ ] **Templates.** File → New from template: the bundled RC examples (built into the program) and
      the user's own in `%APPDATA%\vNomen\templates`, plus "Save as template". A template opens as a
      new, untitled worksheet.
- [ ] **Linux clipboard.** `arboard`, already a dependency, can put HTML and plain text on the
      clipboard together. It has no private formats, so the regions travel inside the HTML; this also
      stops other programs from pasting raw JSON.

The Linux part is the riskiest item: it cannot be tested on this Windows PC, and native Wayland may need
an extra `arboard` feature that not every desktop supports. Try it on a real Linux desktop with
LibreOffice before building it fully. If it does not work there, move it to 0.4.x instead of holding the
release.

## Phase 7: examples, docs, release (M)

- [ ] Use the new features in both RC examples: real checks instead of typed "≤ 1 required" notes, a
      header and footer, a summary table. Keep `η_max` in the column example; `release.yml` looks for it.
- [ ] User guide chapters, CLI reference, README, CHANGELOG, roadmap boxes.
- [ ] New cases in `tools/shot_check.py`: checks, header and footer, table, log plot.
- [ ] Release as usual: CI green on the pushed branch, fast-forward `main`, tag `v0.4.0`.

## Working order

Branch `v0.4` from 390f9eb, with at least one commit per phase.

- Phase 0 → 1 → 4 is a fixed chain. Phases 2, 3, 5 and 6 depend only on phase 0.
- If 0.4 has to be cut short, phases 0 to 4 still make a complete reports release. Phases 5 and 6 can
  become 0.4.1.
- After each phase: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace` (146
  tests pass today) and the local screenshot check. Word output is also opened in Word.
- `examples/rc_beam_smf.vnomen` has uncommitted layout changes from before this plan. Commit or discard
  them before phase 7 edits that file.
