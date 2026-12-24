# Text, tables, sections and pages

## Text regions

![A text region and a math region](img/text.gif)

You can start a text region in three ways:
- type `"` in a new region;
- use Insert → **Text**;
- type a word followed by a space: `Beam ` becomes text by itself, because math does not start like that.

Text is not calculated. Home → **Font** formats it:
- font and size;
- **bold**, *italic* and underline;
- superscript and subscript (x², x₂);
- alignment;
- line spacing.

**Resize the text box:** a selected text region has a handle on its left and on its right edge. Drag one to make
the box narrower or wider: the lines wrap again, the font keeps its size, and the height follows the text, so that
nothing is cut off. What the text would cover moves down. Double-click a handle to make the box as wide as its
longest line again.

**At the edge of the page** text does the same as a formula. With page view on, text at the left margin wraps at the
right margin; other text that is too wide goes to the left margin when you finish typing. With page view off the page
grows to the right.

The text font, Plus Jakarta Sans, is built into vNomen, so a worksheet looks the same on every computer.

## Lining regions up

Select regions with a box (drag on the empty page) or with Shift+click, right-click one of them and choose under **Align**
(or use Home → **Align**):

| | Several regions | One region |
|---|---|---|
| **Left** | left edges in line with the leftmost | at the left margin |
| **On =** | each `=` or `:=` under the other; regions without one stay | – |
| **Middle** | middles in line | in the middle of the page |
| **Right** | right edges in line with the rightmost | at the right margin |

Regions only move sideways. If some stood side by side they overlap afterwards: the status bar says so, and
Ctrl+Z takes it back.

## Tables

Insert → **Table** (Ctrl+T) adds a table of 3 × 3 cells. You can also copy rows in Excel and paste them on the page.

A cell holds text, or a formula that begins with `=` and uses the names defined above the table:

| You type | The cell shows |
|---|---|
| `LC1: dead + live` | the text |
| `=M_u = kN*m` | the value of `M_u` in kN·m |
| `=M_u/M_n` | the utilization |
| `=M_u <= M_n` | **OK** or **NOT OK** |

- **Move:** Tab goes to the next cell, Enter to the one below. Tab in the last cell adds a row.
- **Right-click a cell**, or use the **Table** tab while you are in one, to add or delete rows and columns, align a column, choose how many rows are
  headings, or switch the borders off.
- **Drag a column's edge** to set its width.

A table cannot define names, and its cells cannot refer to each other. In Word a table arrives as a
real table, with its heading repeated on each page. vNomen's own pages do not repeat it.

## Pictures

Insert → **Picture** adds a PNG, JPEG or SVG file. You can also drop files on the page, or paste a
copied picture with Ctrl+V. Drag the corner of a picture to resize it. Pictures are stored inside the
worksheet file.

## Sections

Sections split a long worksheet into parts such as Input, Design and Drawings. To add one, hover the
blank margin left of the page and click **Add section** at the height where it should start.
View → **Sections** shows or hides the section lines.

- Click the **name** in the margin to change it, or for the other choices of a section.
- Click the arrow in the margin to **fold a section away**. Its regions are hidden and the page below moves up. They are still calculated: the RC examples keep their drawing helpers in a folded section.
- Right-click the margin or the triangle for the section menu: **leave it out of the calculation** (for example while trying an alternative) or remove the line.

## Page view and paper

- **Page view** (View tab, or the button beside the zoom at the bottom) shows the worksheet as sheets of paper. Regions stay inside the margins, and you see where the pages break.
- The **Page** tab sets the paper size (A4, A3, Letter, …), the orientation and the margins. **Page setup…** has a
  margin for each side.

**Regions beside the page.** With page view off, the page grows to the right to hold regions that are past its edge. They
calculate like the others, but a PDF cuts off what is past the edge of the sheet. The status bar counts them: click the count to select them, then drag them
back, or right-click → **Move onto the page**.

**Empty space.** Right-click the page to remove the blank space at that height, or every gap below it.

## Header and footer

The **Page** tab also sets what each page shows at its top and bottom.

- **Header** and **Footer** switch each one on or off. Switched off, the texts are kept for later. The
  first time you switch one on, it gets the usual texts.
- Each has three places: left, centre and right. Type a text, or use **Insert field** for one that fills
  itself in: `{project}`, `{title}`, `{author}`, `{date}`, `{file}`, `{page}` and `{pages}`.
- **Project details** are the values of those fields. Date is today's, unless you clear **Today** and
  type one.
- **Standard layout** puts back the usual texts.

You see them in page view. They go into PDF and Word on every page, and into the web page once at the
top and once at the bottom, without page numbers.

## Finding things

![Finding text with Ctrl+F](img/search.gif)

- **Ctrl+F** opens the find bar at the top right. It searches formulas, results and text, without regard to case.
- Every match is outlined. Enter or Shift+Enter, or the arrows, step through them; **Esc** closes the bar.

## Zoom

- **Page zoom:** Ctrl+Plus, Ctrl+Minus or Ctrl+wheel, or the slider at the bottom right. Ctrl+0 returns to 100 %.
- **Interface size:** View → Interface scales the ribbon and menus. The page has its own zoom.

Next: [Plots](plots.md).
