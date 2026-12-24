# Plots

![Plotting a function](img/plot.gif)

## Inserting a plot

Select a math region that defines a function, such as `f(x) := sin(x)*x`, and use Insert → **Plot** → **Curve**
or **Ctrl+G**. A plot of that function appears below the region. On an empty selection you
get an empty plot: click it and type what to draw.

## What a plot can draw

Each line of the plot's list is one **trace**:

| Trace | Draws |
|---|---|
| `sin(x)`, `x^2/10` | an expression in `x` |
| `f` | a function you defined |
| `P` (an N×2 matrix) | points (x, y), joined by lines; a row of `NaN` starts a new piece |
| `v` (a vector) | the values against 1, 2, 3, … |

Point lists are how the examples draw sections, bars and elevations to scale, and the P–M
interaction diagram of the column example. Lists of 30 points or fewer also get a dot at each point.

## Dots and scatter plots

Each trace is drawn as a line, as dots, or as both. Select the plot, then on the **Plot** tab:

- **Lines**, **Dots (scatter)** or **Lines and dots** set every trace at once;
- **Each trace ▾** sets one trace, for example measured points as dots with a fitted line through them.

```
P := [1, 2; 2, 3.5; 3, 3.1; 4, 5.2; 5, 4.8]       plot: P (as dots) and 0.7*x + 1 (as a line)
```

The style is saved with the worksheet, and the legend shows a dot for a scatter trace.

## Axes and labels for a report

Right-click the plot and choose **Plot options…** (or **Options…** in the strip under a selected plot):

- **Title** of each axis, such as `Moment M`.
- **Unit** of each axis. With `m` for x and `kN*m` for y, a moment diagram reads in those units. With a
  unit on x, `x` carries it in the formulas: `q*x*(L - x)/2`. A curve of another kind of quantity is an
  error.
- **Scale:** linear or logarithmic. The range of a logarithmic axis must be above zero.
- **Axis → right** reads a trace on a second y-axis, with its own title and unit.
- **Names of points:** `LC1; LC2; LC3` writes a name beside each point of a list.

**Copy as picture** puts the plot on the clipboard for Word, PowerPoint or an e-mail.

## Surfaces and contours

![A surface, turned, and as contour lines](img/surface.gif)

Insert → **Plot** → **Surface (3-D)** or **Contour** draws one function of `x` and `y`:

| Type `z =` | Draws |
|---|---|
| `sin(x)*cos(y)` | an expression in `x` and `y` |
| `w` | a function of two variables you defined: `w(x, y) := q*x*(L - x)*y*(L - y)/L^2` |
| `H` (a matrix) | heights: columns along x, rows along y, spread evenly over the ranges |

- A **surface** is seen in space. **Drag inside it to turn it**, use the wheel to come closer, and
  double-click for the usual view.
- A **contour** plot shows lines of equal height, with the height written on them. Drag and wheel work as in
  a curve plot.
- The three buttons at the start of the **Plot** tab change the type at any time.
- **Show** on the Plot tab has the mesh lines, contours on the floor under a surface, the colours between
  contour lines, their heights and the colour scale.
- **Axes & options** has a title and unit for x, y and z, the ranges, how many contour lines or which heights
  (`0; 2.5; 5`), and the fineness.

Where the function has no value there is a hole, and where it jumps a gap. Units work as in curve plots: with
`m` on x and y, both carry it in the formula. Turning a surface does not calculate it again.

## Working with a plot

| Do | Result |
|---|---|
| Mouse wheel (plot selected) | zoom; Shift: x only, Ctrl: y only |
| Drag inside | pan; a surface turns |
| Drag the margin | move the plot |
| Drag the corner | resize |
| Double-click | fit the y range to the curves; a surface: back to the usual view |

**Fonts:** **Font** on the Plot tab has a row for the **titles** of the axes and one for the **numbers**: font, size in
points, bold and italic. *Numbers* are also the heights on contour lines and the names of points. The plot makes room
for larger text; *Automatic* is the usual font and size.

While a plot is selected, the **Plot** tab at the end of the ribbon has zoom, *Fit y*, *Reset view*, **Grid** and **Legend** for the selected plot.
Plots print and export to PDF, Word and the web page as you see them.

Next: [Printing and export](export.md).
