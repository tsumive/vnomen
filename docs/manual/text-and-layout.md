# Text, pictures, sections and pages

## Text regions

![A text region and a math region](img/text.gif)

You can start a text region in three ways:
- type `"` in a new region;
- use Insert → **Text**;
- type a word followed by a space: `Beam ` becomes text by itself, because math does not start like that.

Text is not calculated. Home → **Text** formats it:
- font and size;
- **bold**, *italic* and underline;
- superscript and subscript (x², x₂);
- alignment;
- line spacing.

The text font, Plus Jakarta Sans, is built into vNomen, so a worksheet looks the same on every computer.

## Pictures

Insert → **Picture** adds a PNG, JPEG or SVG file. You can also drop files on the page, or paste a
copied picture with Ctrl+V. Drag the corner of a picture to resize it. Pictures are stored inside the
worksheet file.

## Sections

Sections split a long worksheet into parts such as Input, Design and Drawings. To add one, hover the
blank margin left of the page and click **Add section** at the height where it should start.
View → **Sections** shows or hides the section lines.

- Click the arrow in the margin to **fold a section away**. Its regions are hidden and the page below moves up. They are still calculated: the RC examples keep their drawing helpers in a folded section.
- Right-click the margin or the triangle for the section menu: **leave it out of the calculation** (for example while trying an alternative) or remove the line.

## Page view and paper

- **Page view** (View tab) shows the worksheet as sheets of paper. Regions stay inside the margins, and you see where the pages break.
- **Page setup** sets the paper size (A4, A3, Letter, …), the orientation and the margins.

## Finding things

![Finding text with Ctrl+F](img/search.gif)

- **Ctrl+F** opens the find bar at the top right. It searches formulas, results and text, without regard to case.
- Every match is outlined. Enter or Shift+Enter, or the arrows, step through them; **Esc** closes the bar.

## Zoom

- **Page zoom:** Ctrl+Plus, Ctrl+Minus or Ctrl+wheel, or the slider at the bottom right. Ctrl+0 returns to 100 %.
- **Interface size:** View → Interface size scales the ribbon and menus. The page has its own zoom.

Next: [Plots](plots.md).
