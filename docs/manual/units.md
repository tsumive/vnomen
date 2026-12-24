# Units

Every number in vNomen can carry a unit, and the unit stays with it through the calculation.

```
F := 12 kN        A := 300 mm^2        σ := F/A =  →  40 MPa
```

## Writing units

- **After a number:** write the unit after it, as `12 kN`, `5 m`, `9.81 m/s^2` or `35 kN/m`. A space or `*` between them is optional.
- **Prefixes:** they work on SI units: `mm`, `cm`, `km`, `kN`, `MN`, `kPa`, `MPa`, `GPa`, `kg`, `t`, `ms`…
- **US customary units:** they are built in too: `ft`, `in`, `lbf`, `kip`, `psi`, `ksi`…
- **Finding a unit:** the **Units** tab lists them by quantity (length, force, pressure, …), and clicking one inserts it.

## Showing a result in a unit

After the `=` of a result, type the unit you want:

```
M = kN*m          →  M = 15 kN·m
σ = MPa           →  σ = 40 MPa
```

Without a unit, vNomen picks the SI unit, which might be `15000 N·m`, or the unit of the worksheet's
unit system (below). The unit you typed stays editable: click it and change it.

## Units of results for the whole worksheet

File → Settings → **Units of results** sets the units results are shown in when no unit is typed after `=`:

| Setting | Force | Length | Moment | Line load | Stress, pressure |
|---|---|---|---|---|---|
| SI (the default) | N | m | N·m | N/m | Pa |
| kN, m | kN | m | kN·m | kN/m | kPa |
| N, mm | N | mm | N·mm | N/mm | MPa |
| kip, ft | kip | ft | kip·ft | klf | ksf |
| kip, in | kip | in | kip·in | kip/in | ksi |

Areas, section moduli and moments of inertia follow the length unit (`mm^2`, `mm^4`). Quantities that are not
built from force and length (mass, time, speed, temperature, current) stay in SI. A unit typed after `=` always
wins. The setting is saved with the worksheet; only how results are shown changes, never their values.

## Checks for free

- **Mismatched units:** adding or comparing quantities whose units do not match is an error, for example `5 m + 2 s`. This catches many slips, such as a forgotten `/1000` or a moment mixed with a force.
- **Functions:** `sqrt` and powers work on units: `sqrt(4 m^2) = 2 m`.
- **Unit-free math:** functions such as `sin` or `ln` need a number without a unit. Divide by the unit first, as in `sqrt(f_c/MPa)*MPa`, the way design codes write it.

## Converting

Units → **Conversion table** opens a small converter: type a value, pick two units, and copy the result.

## A variable and a unit with the same name

Some short names are units: `m`, `s`, `h` (hour), `t` (tonne), `N`, `A` (ampere), `K`… You can still
use them as variables, and the unit stays available:

```
A := 300 mm^2          a variable A (an area)
I := 2 A               after a number, A is the ampere
σ := F/A = MPa         elsewhere, A is the variable
```

- **The name that starts a region is always a variable.** Typing `A=` makes `A :=`, a new
  variable, even though `A` is also a unit.
- **A unit on its own is not a value.** A region `A =` with no variable `A` above says
  `'A' is not defined`; write `1 A =` to see the unit itself. In a worksheet from before 0.2 the status bar offers
  **Fix N units shown alone**, which writes all of them that way.
- **After a number** (`5 A`, `2 m`) and **after the `=` of a result** (`I = A`) a name is always the unit.
- **Anywhere else** a name means the variable when one is defined above, and the unit otherwise,
  as in `sqrt(f_c/MPa)`.

Units → **Variables & units** (F3) lists the variables defined so far and every unit vNomen knows.

## Your own units

Define a unit with the word `unit` in front of the definition:

```
unit tonf := 9.80665 kN
P := 12 tonf
P = kN                →  P = 117.6798 kN
P = tonf              →  P = 12 tonf
unit kips := 1 kip
```

- The size is any quantity with a unit (`9.80665 kN`, `0.3048 m`, `1/60 s`), or a plain number for a unit
  without dimension. It cannot be zero.
- The new unit works everywhere a built-in one does: after a number, after the `=` of a result, in a
  compound unit (`tonf/m^2`). It is offered while you type, coloured as a unit, and listed in
  Variables & units under "this worksheet".
- It is saved with the worksheet as an ordinary region, and works from that region down.
- A built-in unit cannot be redefined (`unit kN := …` is an error), and SI prefixes do not apply to your
  units (`ktonf` is not a unit).
- `unit` on its own is still an ordinary name: `unit := 4` defines a variable.

Next: [Functions, matrices and solving](functions-matrices.md).
