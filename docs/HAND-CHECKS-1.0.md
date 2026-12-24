# vNomen 1.0.0: checks by hand

What a script cannot try. Each part stands alone; about 30 minutes for the first three. Note what is wrong with the
step number, and a picture if it is about how something looks.

**Stops the release:** a wrong number, or lost work. Anything else may wait for 1.0.1.

## 1. Paste into Word (10 min)

1. In vNomen: Help → Introduction. Select everything in part 3 with a rectangle: the table, σ_max, the root and Σ. Ctrl+C.
2. In Word: a new document, Ctrl+V. The formulas are equations (a click shows Word's equation frame) and the table is a
   table.
3. In vNomen, on empty space: `product(k, k, 1, 5) =`, and below it `A := [1, 2; 3, 4]` and `A^-1 =`. Copy the three
   and paste them. Π has its index and both bounds; the matrices have brackets.
4. In Word, change the 10 above Σ to 20, and a cell of the matrix. Both can be edited.
5. Save the document, close Word, open it again. Nothing has changed.
6. In vNomen: File → New from template → the 3-storey frame, then export it as a Word document. No formula or plot is cut
   off. (This was broken until 1.0; checked with Word's own PDF, not yet by eye in the window.)

## 2. Installer (10 min)

1. With 0.6.0 installed, run `vnomen-1.0.0-windows-x64.msi`. Windows may warn, because it is not signed: More info → Run
   anyway.
2. Settings → Apps shows one vNomen, version 1.0.0. The Start menu starts it, and it opens the introduction once.
3. Your settings and recent files are still there.
4. Double-click a `.vnomen` file in Explorer: it opens in vNomen.
5. In a new terminal, `vnomen-cli --version` says 1.0.0.
6. Uninstall it in Settings → Apps. The Start menu entry is gone; your worksheets are not. Install it again to go on.

## 3. A real project (as long as it takes)

1. File → New. Calculate something you need, from an empty page: values with units, a table, a plot, at least two pages.
2. Fill in the project details on the Page tab, with a header and a page number.
3. Compare the main results with a calculation you trust.
4. Save as PDF, and look at every page. Print one if you usually do.
5. Close vNomen, open the file again, change an input: the results follow.

## 4. LibreOffice on Linux (only if you have one)

1. Copy a formula and a table in vNomen and paste them into LibreOffice Writer, in a Wayland session.
2. If you cannot try this, nothing is needed: the README says that it is untested.

## Result

| Part | Date | Result |
|---|---|---|
| 1 Word | 2026-12-24 | OK |
| 2 Installer | 2026-12-24 | OK |
| 3 Real project | 2026-12-24 | OK |
| 4 LibreOffice | | to be tried later; the README says untested |
