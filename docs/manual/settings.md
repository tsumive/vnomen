# Settings

Open the **File** tab and choose **Settings**.

## Saving

- **Auto-save:** Off, or every 1 to 30 minutes.
  - A worksheet with a file is saved to that file.
  - An untitled worksheet is saved as a copy in the vNomen auto-save folder (`%APPDATA%\vNomen\autosave` on Windows), listed under File → Recent.

## Results

- **Decimal places**: 0 to 15. Saved with the worksheet, and used for new worksheets. Trailing zeros
  are left out, so `0.850` shows as `0.85`.

## Names

- **Strict names:**
  - On: defining a name that is already in use is an error. That covers a variable defined above, a constant such as `e`, a function such as `sin` and a unit such as `m`.
  - Off: it is only a warning.

  Turn it on for worksheets that others check.

## Elsewhere

These settings are on the ribbon, and vNomen remembers them between sessions:

| Setting | Where |
|---|---|
| Automatic calculation | Home → Calculate → Automatic |
| Math font (built-in Libertinus Math, or any installed font) | Math → Math font |
| Text font and size of new text | Home → Text |
| Natural view (`:=` drawn as `=`) | View → Show |
| Dot grid, page view, paper and margins | View |
| Interface size | View → Interface size |
| Light or dark theme | View → Theme |
