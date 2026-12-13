# Plots

![Plotting a function](img/plot.gif)

## Inserting a plot

Select a math region that defines a function, such as `f(x) := sin(x)*x`, and use Insert → **Plot**
(or Plot → **2-D plot**). A plot of that function appears below the region. On an empty selection you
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

## Working with a plot

| Do | Result |
|---|---|
| Mouse wheel (plot selected) | zoom; Shift: x only, Ctrl: y only |
| Drag inside | pan |
| Drag the margin | move the plot |
| Drag the corner | resize |
| Double-click | fit the y range to the curves |

The **Plot** tab has zoom, *Fit y*, *Reset view*, **Grid** and **Legend** for the selected plot.
Plots print and export to PDF, Word and the web page as you see them.

Next: [Printing and export](export.md).
