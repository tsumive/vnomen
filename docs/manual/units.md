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

Without a unit, vNomen picks the SI unit, which might be `15000 N·m`. The unit you typed stays editable: click
it and change it.

## Checks for free

- **Mismatched units:** adding or comparing quantities whose units do not match is an error, for example `5 m + 2 s`. This catches many slips, such as a forgotten `/1000` or a moment mixed with a force.
- **Functions:** `sqrt` and powers work on units: `sqrt(4 m^2) = 2 m`.
- **Unit-free math:** functions such as `sin` or `ln` need a number without a unit. Divide by the unit first, as in `sqrt(f_c/MPa)*MPa`, the way design codes write it.

## Converting

Units → **Conversion** opens a small converter: type a value, pick two units, and copy the result.

## Avoiding clashes

Some short names are units: `m`, `s`, `h` (hour), `t` (tonne), `N`, `A`, `K`… If you define one, such
as `h := 500 mm`, it hides the unit from there on and vNomen warns you. Give the quantity a subscript
instead: `h_c`, `t_w`, `A_s`.

Next: [Functions, matrices and solving](functions-matrices.md).
