# vNomen user guide

vNomen is a calculator laid out like a sheet of paper. You write formulas anywhere on the page, with
units, and see the results as proper 2-D math. When you change a value, everything below it is
recalculated. The page you work on is the report you hand in.

![Three definitions and a result with units](img/first-calculation.gif)

## Contents

1. [Getting started](getting-started.md): the window, your first calculation, saving.
2. [Writing math](writing-math.md): how typing turns into fractions, powers and roots; Greek letters; definitions, results and checks.
3. [Units](units.md): quantities with units, showing a result in the unit you want, units of results, your own units.
4. [Functions, matrices and solving](functions-matrices.md): your own functions, matrices, tables, statistics, CSV files, definitions from another worksheet, solvers, differential equations, symbolic math.
5. [Text, tables, sections and pages](text-and-layout.md): writing the report around the math, with headers and footers.
6. [Plots](plots.md): graphs of functions and of point lists.
7. [Printing and export](export.md): PDF, Word with editable equations, web page, copying into Word.
8. [Keyboard shortcuts](shortcuts.md): every key in one table.
9. [Settings](settings.md): auto-save, decimal places, units of results, strict names, animation, appearance.
10. [Scripts and AI agents](agents.md): `vnomen-cli`, JSON output, and the MCP server for AI assistants.
11. [Function reference](functions.md): every built-in function, with an example.
12. [What 1.0 promises](promises.md): what stays the same in every 1.x.

## Ideas in one minute

- A **math region** holds one statement: `x := 5` defines, `x =` shows a value, `f(x) := x^2` defines a function.
- Regions are calculated in **reading order**: top to bottom, then left to right. A name must be defined above, or to the left of, where it is used.
- Every quantity carries its **unit**. Adding metres to seconds is an error, and you can show any result in any fitting unit (`M = kN*m`).
- **Text regions** hold words, and nothing in them is calculated.
- **Sections** group the page, and can be folded away or left out of the calculation.

The examples folder next to the program holds finished worksheets: a simple beam, a reinforced-concrete beam, a
reinforced-concrete column with its P–M interaction diagram, a 3-storey frame in an earthquake and a retaining wall.
