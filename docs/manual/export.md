# Printing and export

All exports are in File → **Export**.

## PDF (Ctrl+P)

The pages exactly as they print, with searchable text. The print window lets you choose:
- the paper;
- which pages;
- grey or colour;
- booklet layouts (two pages a side, saddle stitch).

It also warns about errors, overlapping regions and regions wider than the sheet before you print.

A region that would be cut by the end of a page moves to the next page. A [header and
footer](text-and-layout.md#header-and-footer) print on every page.

## Word (.docx)

**Word document…** writes a `.docx` in which **every formula is a real Word equation**. You can edit it
in Word like any equation. Tables become Word tables, plots and pictures become images. Text keeps its fonts and formatting. The
header and footer become Word's own, with its page numbers.
Definitions `:=` are written as `=`, the way a report reads.

## Copy and paste into Word

Select regions and press **Ctrl+C**, then paste into Word: math arrives as editable equations, not
pictures. Pasting into vNomen again brings back the regions themselves.

A definition is pasted as `F = 12 kN` unless File → Settings → **Keep := when copying** is on. After
each copy the status bar says which way it is set.

On Linux the copy carries equations and plain text as well. How much of it a program takes depends on
the program and the desktop.

## Web page

**Web page…** writes one HTML file with 2-D math and plots. It opens in any browser, so you can send
it to someone without vNomen.

## Results as text

**Results as text** copies every result as one line of text, such as `M = 15 kN·m`, for an email or a
spreadsheet.

Next: [Keyboard shortcuts](shortcuts.md).
