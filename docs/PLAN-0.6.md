# vNomen 0.6.0 build plan: a ribbon in order, 3-D plots, Σ and Π, and an introduction

Drafted 2026-12-24 from the v0.6.0 section of [ROADMAP.md](ROADMAP.md) (pull request 2), the requests of the
same day, and the source at dc50edb (0.5.1).

Sizes are relative: **S** small, **M** medium, **L** large.

## What was asked, and where it is

| # | Request | Phase |
|---|---|---|
| 1 | Merge the roadmap pull request | 0 |
| 6 | Section name cannot be edited in its menu | 1 |
| 9 | Shift+click adds a region to the selection | 1 |
| 8 | Regions to the right of the page cannot be selected and moved | 2 |
| 3 | Ribbon in the order of the roadmap | 3 |
| 7 | Σ and Π in natural notation | 4 |
| 2 | 3-D surface and contour plots | 5 |
| 5 | Example: 3-storey RC frame | 6 |
| – | Example: cantilever retaining wall (on the roadmap for 0.6) | 6 |
| 4 | Introduction worksheet, shown at the first start | 7 |

The introduction comes last because it describes the new ribbon, plots and shortcuts.

## Decisions

"Proposed" is a choice made in this plan; change it before its phase starts.

| # | Question | Decision |
|---|---|---|
| 1 | How does the introduction end? | With "Ctrl+N to make a new file". Confirmed 2026-12-24. |
| 2 | When does the introduction show? | Proposed: once per version, at the first start after installing or updating. Opening a worksheet directly shows that worksheet; the introduction then waits for the next plain start. |
| 3 | How are Σ and Π saved? | Proposed: as today, `sum(f, k, a, b)` and `product(f, k, a, b)`. Only display and editing are new, so existing worksheets show Σ and Π at once and the file format stays. |
| 4 | How are Σ and Π typed? | Proposed: `\sum` and `\prod`, like Greek letters, or the buttons on Solve. |
| 5 | How are regions beside the page reached? | Proposed: the page grows to the right to hold them (phase 2). |
| 6 | Are 3-D plots a new kind of region? | Proposed: no, a plot gets a type: curve, surface or contour. One surface per plot in 0.6. |
| 7 | Shortcuts for plot and table (there are none; the introduction needs them) | Proposed: Ctrl+G for a plot (graph), Ctrl+T for a table. |

## Phase 0: groundwork (S)

- Merge pull request 2 into `main` by rebase, so that the history stays linear.
- Branch `v0.6` from `main`; every phase is at least one commit there.
- Save this plan in the branch and add requests 2, 4 and 6 to 9 to the v0.6.0 section of the roadmap.

## Phase 1: section name, Shift+click (S)

**Section name.** Cause: the right-click menu uses egui's default, which closes it on *any* click, also one in the
Title field (`menu::show`, `app/src/menu.rs`). Commands already close the menu themselves.

- Menus holding the section commands close only on a click outside, on Esc, or by a command. This covers all three
  places: the section bar, its triangle, and the "Section N" submenu of the empty page.
- Enter in the field accepts the name and closes the menu.
- Renaming becomes one undo step; today it is not on the undo list at all.

**Shift+click.**

- Shift+click on a region adds it to the selection; on a selected region it takes it out. The region does not open for
  typing.
- Works for every kind of region: math, text, plot, picture, table.
- A region being typed in is finished first and stays selected.
- With nothing selected, Shift+click selects that one region.
- Unchanged: Shift+click *inside* the formula or text being typed selects part of it, and Shift+drag moves straight.

Done when: a test covers add, take out and "finish typing first", and a section can be renamed from all three places.

## Phase 2: regions to the right of the page (M)

Cause: with page view off the page has a fixed width (`PAGE_WIDTH`). Regions beyond it are drawn, but a selection box
can only start on the page, and the view cannot scroll far enough to reach them.

**Proposed: the page grows.** With page view off, the white page reaches past the rightmost region, with some room to
spare, as it already does downwards.

- Everything that works on the page then works there: click to type, selection box, dragging, right-click, paste.
- The left edge stays where it is while the page grows, so nothing jumps sideways. The zoom animation uses the same width.
- A faint dashed line shows the normal page width: what is right of it does not fit on paper.
- A selection box or a drag near the edge of the window scrolls the view.
- **Ctrl+A** selects every region when nothing is being typed.
- The status bar shows "N regions right of the page"; a click selects them. **Move onto the page**, in the right-click
  menu, brings the selection back, keeping its arrangement. What would lie on another region goes below that row, row by
  row, so that nothing ends up above what it needs.

Considered and not chosen: allowing a selection box to start on the grey background. It is smaller, but regions far to
the right would still be out of reach.

Page view on stays as it is: it brings every region inside the margins.

Done when: a worksheet with regions at x = 1500 can be scrolled to, box-selected, moved and undone, at 50, 100 and 200 %.

## Phase 3: the ribbon (L)

As approved in the roadmap; its table says what goes on which tab. In this order:

1. **Sort the commands** of Home, Insert, Math, Solve, Matrix and Units; remove duplicates. *Align* moves onto Home,
   *FSA* joins Calculate, *Evaluate* and *Show in unit* become one command.
2. **Page tab** in place of Header & Footer: paper, orientation and margins in one click, *Page setup…*, the
   "Use 20 mm" warning beside the margins.
3. **Page view** on View, plus a button in the status bar beside the zoom.
4. **Plot and Table tabs** only while a plot or table is selected, at the end of the row in an accent colour. vNomen
   does not switch to them by itself, and returns to the previous tab when they go.
5. **Fit:** each tab is complete in a 1200-point window. On Home, *Copy results* becomes icon-only first.

A test lists every action on the ribbon and fails when one appears twice or a command of 0.5.1 has gone missing.

Done when: that test passes, and pictures of all tabs at 1200 points, light and dark, show nothing cut off.

## Phase 4: Σ and Π (M)

The engine already calculates both, with units. What is new is the notation.

- **Editing:** one structure with four places: index, lower bound, upper bound and the term. Tab and the arrow keys go
  from one to the next, ↑ and ↓ between the bounds. Each is a visible box while empty.
- **Drawing:** a large Σ or Π, the upper bound above it, `k = 1` below it, the term at its right.
- **Brackets** where the reading would be ambiguous: around a term such as `a + b`, and around the sum when it is
  multiplied, divided or raised to a power.
- `sum(v)` and `product(v)` of a vector stay functions.
- **Everywhere else:** HTML, PDF, Copy into Word and Word export show Σ and Π as real equation parts, also in FSA.
- Existing limits stay: bounds are whole numbers, and `→` does not work out a sum symbolically.

Done when: tests cover typing, reading back, nesting and an unchanged result for old worksheets; pasting into Word gives
one editable equation per region.

## Phase 5: surface and contour plots (L)

**Input:** an expression in `x` and `y` (`sin(x)*cos(y)`), a function of two variables, or a matrix of heights.
Insert → Plot offers *Curve*, *Surface* and *Contour*; the type can be changed later.

| | Surface | Contour |
|---|---|---|
| Drawn as | shaded, coloured mesh with three axes | lines at equal heights, filled or not, with values on them |
| Options | mesh lines, mesh fineness, contours on the floor | number of levels or your own, filled, labels |
| Mouse | drag turns it, wheel zooms, double-click resets the view | as in curve plots: drag, wheel, double-click |
| Both | ranges, titles and units of x, y and z; a colour scale; one colour map for light and dark | |

- The engine calculates the grid and the drawing (`engine/src/surface.rs`); the app, SVG, HTML, Word, PDF and the
  CLI all use the same one, so they cannot differ.
- Turning a surface only draws it again; the function is not recalculated.
- Undefined points leave a hole; a jump leaves a gap. Units are checked as in curve plots.
- The Plot tab and *Plot options…* show only what suits the type.
- The CLI and MCP server accept the new types. Worksheets without them are saved exactly as before; 0.5 opens one with
  them but shows an error in that plot.

Done when: a plane, a saddle and a dome are checked against known heights and contour positions, a surface turns
smoothly, and all exports show it.

## Phase 6: two examples (M)

- **Seismic analysis of a 3-storey RC frame**, `examples/frame_seismic.vnomen`: from the draft of 2026-12-23 (below),
  which still runs. To build: layout, headings and notes, plots of the mode shapes, the spectrum and the roof's
  movement, and the summary table. The base shear shows its shortfall as a ratio (0.92); only the scaled force is a check.
- **Cantilever retaining wall**, `examples/retaining_wall.vnomen`: as described in the roadmap. No draft yet.
- Both join File → New from template, in the style of the beam and column examples.
- **Code values are checked first**: ASCE 7 (R = 8, C_d = 5.5, the 2 % drift limit, scaling to 100 % of the static base
  shear) and ACI 318-19. What cannot be confirmed from a source is named in the worksheet as an assumption.
- Main results are compared with a separate Python calculation; CI runs both with `vnomen-cli run --checks`.

## Phase 7: the introduction (M)

`examples/introduction.vnomen`, built in as a template. Short sections, each with something to try and its shortcut:

| Section | Shows | Shortcut |
|---|---|---|
| Your first calculation | a math region, `=`, a unit, changing a value | click, Enter |
| Text | a text region and its formatting | `"` in a new region |
| Greek letters and structures | α, Δ, a fraction, a power, Σ | `\alpha`, `/`, `^`, `\sum` |
| Table | text and formula cells | Ctrl+T (new) |
| Plot | a curve and a surface | Ctrl+G (new) |
| Regions | select, add to the selection, move, copy | drag, Shift+click, Alt+drag |
| Last line | **Ctrl+N to make a new file** | Ctrl+N |

- Shown instead of the start page as in decision 2; the settings remember the version. Later starts show the start page.
- It opens as an untitled copy, so it cannot be overwritten, and closing it unchanged asks nothing.
- Always available from Help → Introduction and File → New from template.
- On macOS the shortcuts read ⌘, as in the rest of the program.

Done when: starts with no settings, with 0.5.1 settings, a second time and with a file each show the right thing.

## Phase 8: before the release (M)

- User guide: moved commands, Σ and Π, 3-D plots, new shortcuts, new pictures. Changelog and version 0.6.0.
- Formatting, clippy and all tests on Windows and Linux in CI; `tools/shot_check.py`, `undo_check.py` and
  `motion_check.py`, on the hidden desktop.
- The beam, column and 0.5.1 worksheets give the same results as before.
- **Then stop and ask.** Updating `main` and publishing 0.6.0 happen only when asked for. macOS stays an untested preview.

## Risks

| Risk | What is done about it |
|---|---|
| Ribbon: a command gets lost in the move | The test in phase 3 compares with the commands of 0.5.1 |
| Σ in the editor touches the caret, selection, copy and undo | Built on the same structure as fractions and roots, with their tests repeated for it |
| 3-D plots draw too slowly on weak graphics | Limited mesh; redrawn only while it is being turned |
| 3-D grows beyond 0.6 | Several surfaces, 3-D curves and lighting options go to the backlog |

## Appendix: draft of the RC frame calculation

Checked on 2026-12-24 with `vnomen-cli run`: periods 0.483, 0.175 and 0.125 s; base shear 632.7 kN against 686.7 kN
(ratio 0.921); roof movement +43.7 and −39.0 mm.

```text
f_c := 28 MPa
E_c := 4700*sqrt(f_c/MPa)*MPa = GPa
b_c := 500 mm
I_e := 0.7*b_c^4/12 = mm^4
h_s := 3.5 m
n_c := 6
k_s := n_c*12*E_c*I_e/h_s^3 = kN/m
det([2 - β, -1, 0; -1, 2 - β, -1; 0, -1, 1 - β]) ->
unit tonne3 := 1000 kg
M := [200, 0, 0; 0, 200, 0; 0, 0, 160] tonne3
K := k_s*[2, -1, 0; -1, 2, -1; 0, -1, 1]
λ := solve(det(K - x*M), x, 1/s^2, 4*k_s/M[3, 3]) =
ω := sqrt(λ) =
T_n := [2*π/ω[1]; 2*π/ω[2]; 2*π/ω[3]] = s
φ(i) := line(r := lsolve(submatrix(K - λ[i]*M, 1, 2, 1, 2), [0 N/m; k_s]), [r[1]; r[2]; 1])
Φ := augment(φ(1), φ(2), φ(3)) =
φ(1)^T*M*φ(2) =
ι := [1; 1; 1]
Γ(i) := (φ(i)*(M*ι))/(φ(i)*(M*φ(i)))
m_e(i) := (φ(i)*(M*ι))^2/(φ(i)*(M*φ(i)))
W := 560 tonne3*9.81 m/s^2 = kN
m_e(1)/(560 tonne3) =
(m_e(1) + m_e(2) + m_e(3))/(560 tonne3) =
S_DS := 1.0
S_D1 := 0.6
S_a(t) := if(t < 0.2*S_D1/S_DS*1 s, S_DS*(0.4 + 0.6*t/(0.2*S_D1/S_DS*1 s)), min(S_DS, S_D1*1 s/t))
R := 8
C_d := 5.5
g := 9.81 m/s^2
u(i) := Γ(i)*φ(i)*S_a(T_n[i])*g/λ[i]/R
u(1) = mm
Δ(i) := [u(i)[1]; u(i)[2] - u(i)[1]; u(i)[3] - u(i)[2]]
Δ_e := [sqrt(sum(Δ(i)[1]^2, i, 1, 3)); sqrt(sum(Δ(i)[2]^2, i, 1, 3)); sqrt(sum(Δ(i)[3]^2, i, 1, 3))] = mm
max(C_d*Δ_e/h_s) =
max(C_d*Δ_e/h_s) <= 0.02 =
V_b := sqrt(sum((m_e(i)*S_a(T_n[i])*g/R)^2, i, 1, 3)) = kN
V_ELF := S_DS*W/R = kN
V_b >= V_ELF =
V_b/V_ELF =
ζ := 0.05
a_0 := 2*ζ*ω[1]*ω[2]/(ω[1] + ω[2]) =
a_1 := 2*ζ/(ω[1] + ω[2]) =
C := a_0*M + a_1*K
a_g(t) := if(t < 3*T_n[1], 0.1*g*sin(ω[1]*t), 0*g)
acc(t, y) := -lsolve(M, K*submatrix(y, 1, 3, 1, 1) + C*submatrix(y, 4, 6, 1, 1)) - a_g(t)*ι
S := odesolve(stack(submatrix(y, 4, 6, 1, 1), acc(t, y)), t, y, [0 m; 0 m; 0 m; 0 m/s; 0 m/s; 0 m/s], 0 s, 4 s, 400)
max(col(S, 4)) = mm
min(col(S, 4)) = mm

```
