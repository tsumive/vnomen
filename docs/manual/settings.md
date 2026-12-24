# Settings

Open the **File** tab and choose **Settings**.

## Saving

- **Auto-save:** Off, or every 1 to 30 minutes.
  - A worksheet with a file is saved to that file.
  - An untitled worksheet is saved as a copy in the vNomen auto-save folder (`%APPDATA%\vNomen\autosave` on Windows), listed under File → Recent.

## Results

- **Decimal places**: 0 to 15. Saved with the worksheet, and used for new worksheets. Trailing zeros
  are left out, so `0.850` shows as `0.85`.
- **Units of results**: SI, kN and m, N and mm, kip and ft, or kip and in. Results shown without a
  typed unit use these units (`15 kN·m` instead of `15000 N·m`). Saved with the worksheet, and used for
  new worksheets. See [Units](units.md#units-of-results-for-the-whole-worksheet).

## Motion

- **Animation:**
  - As the system says (the default): follows Windows' **Animation effects** (Settings → Accessibility →
    Visual effects), the same setting in GNOME, and **Reduce motion** on a Mac.
  - On or Off: whatever the system says.

  A changed result is marked for a moment, and a check that turns NOT OK gets a red outline.

  With animation off everything still works, and changes show at once. A PDF or a printout never contains a
  half-finished movement.

## Copying

- **Keep := when copying:**
  - Off (the default): math copied into Word or another program writes a definition with `=`,
    as in `F = 12 kN`, the way a report reads.
  - On: it keeps `:=`, as in `F := 12 kN`.

  When you copy, the status bar says which of the two is on. Pasting into vNomen always gives back the
  regions as they were.

## Names

- **Strict names:**
  - On: defining a name that is already in use is an error. That covers a variable defined above, a constant such as `e` and a function such as `sin`. A unit name such as `A` may still be a variable (see [Units](units.md)).
  - Off: it is only a warning.

  Turn it on for worksheets that others check.

## Elsewhere

These settings are on the ribbon, and vNomen remembers them between sessions:

| Setting | Where |
|---|---|
| Automatic calculation | Home → Calculate → Automatic |
| Math font (built-in Libertinus Math, or any installed font) | Home → Font, second line |
| Text font and size of new text | Home → Font |
| Natural view (`:=` drawn as `=`) | View → Show |
| Dot grid, page view, section lines | View |
| Paper, margins, header and footer (saved in the worksheet) | Page |
| Interface size | View → Interface |
| Light or dark theme | View → Theme |

**Graphics card:** vNomen draws on the card the screen is connected to. To choose another one, set the environment
variable `WGPU_POWER_PREF` to `low` or `high` before starting it. On Windows it draws with DirectX 12; if a window
stays empty, try `WGPU_BACKEND` set to `vulkan` or `gl`.
