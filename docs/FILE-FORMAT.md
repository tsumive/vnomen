# The worksheet file (`.vnomen`)

A `.vnomen` file is the worksheet as the app saves it: JSON in UTF-8, pretty-printed, safe to read and write from
scripts. It holds what was written, not the results; those are calculated again when it is opened. This page
describes file versions 1 and 2, which vNomen 1.0 reads and writes.

```json
{
  "app": "vNomen",
  "file_version": 1,
  "regions": [
    { "id": 0, "x": 0, "y": 0,  "kind": { "type": "math", "source": "F := 12 kN" } },
    { "id": 1, "x": 0, "y": 30, "kind": { "type": "text", "text": "Beam check" } },
    { "id": 2, "x": 0, "y": 60, "kind": { "type": "plot", "traces": ["sin(x)"], "x_min": -3, "x_max": 3 } }
  ],
  "format": { "decimals": 3 }
}
```

The easiest way to make one is `vnomen-cli export script.txt sheet.vnomen`: the lines of the script are laid out one
under another, each as tall as its math needs.

## What is promised from 1.0 on

- **Every worksheet saved by any version opens in every later 1.x**, and gives the same results. A result changes only
  to correct an error, and the changelog names it. Worksheets of all releases are checked on every change
  ([tests/archive](../tests/archive)).
- **Fields are only added.** None is removed or gets another meaning before 2.0, and a new one is optional.
- **What a version does not know is kept.** Fields of a newer version, or a program's own, are saved again, and vNomen
  names them when it opens the file. A field goes with the thing it is in: along when a region is moved or copied, away
  when it is deleted. In a list inside a region (`runs`, `paragraphs`, `columns`) it stays as long as that entry is not
  changed.
- **What cannot be kept is refused**, with "needs a newer vNomen": a newer `file_version`, an unknown kind of region, or an
  unknown word where only certain ones are allowed. vNomen 0.6 and older drop unknown fields without a word.

## Rules

- Sizes and positions are in points of 1/96 inch, from the top left corner of the area inside the margins of the first
  page. `y` grows downwards.
- Regions are calculated from top to bottom, then from left to right.
- "Since" is the release that brought the field; 0.1.1 is the oldest one published.
- "Default" is what a missing field means. vNomen leaves out most fields that have their default.
- A number too large for a page is brought back to the edge of what can be shown.

## Fields

### The file

| Field | Default | Since | |
|---|---|---|---|
| `app` | `"vNomen"` | 0.1.1 | Another name is refused (`"RustMath"`, the first name of vNomen, is not) |
| `file_version` | `2` | 0.1.1 | See [Versions](#versions) |
| `regions` | `[]` | 0.1.1 | List of [regions](#a-region) |
| `format` | [format](#format) | 0.1.1 | How numbers are shown |
| `sections` | `[]` | 0.1.1 | List of [sections](#a-section) |
| `page` | [page](#page) | 0.1.1 | Paper and margins |
| `report` | [report](#report) | 0.4.0 | Header and footer |
| `text_default` | [text_default](#text_default) | 0.1.1 | What new text starts with |
| `next_id` | `0` | 0.1.1 | Read but not used by files of today; the ids in the file decide |

### A region

| Field | Default | Since | |
|---|---|---|---|
| `id` | required | 0.1.1 | Whole number below 2⁵³, its own for each region. A second region with the same one gets a new one when the file is read |
| `x` | required | 0.1.1 | |
| `y` | required | 0.1.1 | |
| `kind` | required | 0.1.1 | What it is: `{"type": …}` with one of the five types below |
| `fsa` | `false` | 0.1.1 | Show Formula – Substitution – Answer |

### Type `math`

| Field | Default | Since | |
|---|---|---|---|
| `type` | required | 0.1.1 | `"math"` |
| `source` | required | 0.1.1 | One statement, as in a script: `M := F*L/4 = kN*m` |

### Type `text`

| Field | Default | Since | |
|---|---|---|---|
| `type` | required | 0.1.1 | `"text"` |
| `text` | required | 0.1.1 | The plain text; paragraphs end with `\n` |
| `format` | [text format](#text-format) | 0.1.1 | |

### Text format

| Field | Default | Since | |
|---|---|---|---|
| `runs` | `[]` | 0.1.1 | Stretches of characters with a style of their own: a list of [runs](#a-run) |
| `paragraphs` | `[]` | 0.1.1 | One [paragraph](#a-paragraph) style for each paragraph, from the first; missing ones have the default |
| `width` | `null` | 0.1.1 | Width at which lines wrap; `null`: they do not |

### A run

| Field | Default | Since | |
|---|---|---|---|
| `start` | required | 0.1.1 | The first character, counted from 0 |
| `end` | required | 0.1.1 | The character after the last one |
| `bold` | `false` | 0.1.1 | |
| `italic` | `false` | 0.1.1 | |
| `underline` | `false` | 0.1.1 | |
| `script` | `"normal"` | 0.1.1 | `"normal"`, `"super"` or `"sub"` |
| `font` | `null` | 0.1.1 | Name of the font; `null`: Plus Jakarta Sans |
| `size` | `null` | 0.1.1 | In points of 1/72 inch; `null`: 12 |

### A paragraph

| Field | Default | Since | |
|---|---|---|---|
| `align` | `"left"` | 0.1.1 | `"left"`, `"center"`, `"right"` or `"justify"` |
| `spacing` | `1.15` | 0.1.1 | Height of a line, × single |

### Type `plot`

| Field | Default | Since | |
|---|---|---|---|
| `type` | required | 0.1.1 | `"plot"` |
| `traces` | required | 0.1.1 | A list of expressions in `x`, names of functions, or matrices of points. A row `[NaN, NaN]` in a matrix breaks the line, so that one trace can hold several shapes |
| `x_min` | required | 0.1.1 | |
| `x_max` | required | 0.1.1 | |
| `y_min` | `null` | 0.1.1 | `null`: fits the curves |
| `y_max` | `null` | 0.1.1 | |
| `width` | `360` | 0.1.1 | |
| `height` | `240` | 0.1.1 | |
| `grid` | `true` | 0.1.1 | |
| `legend` | `true` | 0.1.1 | |
| `styles` | `[]` | 0.2.0 | For each trace `"auto"`, `"line"`, `"dots"` or `"both"`; missing ones are `"auto"` |
| `x_title` | `""` | 0.4.0 | |
| `y_title` | `""` | 0.4.0 | |
| `y2_title` | `""` | 0.4.0 | Title of the second y-axis, at the right |
| `x_unit` | `""` | 0.4.0 | Unit of the axis: `"kN*m"`. The ranges are in it, and `x` has it in the traces |
| `y_unit` | `""` | 0.4.0 | |
| `y2_unit` | `""` | 0.4.0 | |
| `x_log` | `false` | 0.4.0 | Logarithmic scale |
| `y_log` | `false` | 0.4.0 | |
| `y2_log` | `false` | 0.4.0 | |
| `y2_min` | `null` | 0.4.0 | |
| `y2_max` | `null` | 0.4.0 | |
| `right` | `[]` | 0.4.0 | For each trace: `true` reads it on the second y-axis |
| `labels` | `[]` | 0.4.0 | For each trace, the names of its points: `"LC1; LC2"` |
| `form` | `"curve"` | 0.6.0 | `"curve"`, `"surface"` or `"contour"`. The last two draw the first trace, a function of `x` and `y` or a matrix of heights, over `x_min` … `y_max` |
| `surface` | [surface](#surface) | 0.6.0 | For surfaces and contours |
| `title_font` | [font](#font) | 0.6.0 | Of the titles of the axes |
| `number_font` | [font](#font) | 0.6.0 | Of the numbers on the axes |

### Surface

| Field | Default | Since | |
|---|---|---|---|
| `z_title` | `""` | 0.6.0 | |
| `z_unit` | `""` | 0.6.0 | |
| `z_min` | `null` | 0.6.0 | `null`: fits the heights |
| `z_max` | `null` | 0.6.0 | |
| `turn` | `-60` | 0.6.0 | Where it is seen from, round the z-axis, in degrees |
| `tilt` | `30` | 0.6.0 | And above the floor |
| `zoom` | `1` | 0.6.0 | |
| `mesh` | `true` | 0.6.0 | Surface: draw the edges of the pieces |
| `floor` | `false` | 0.6.0 | Surface: contour lines on the floor |
| `fineness` | `null` | 0.6.0 | Pieces along each axis, 4 to 120; `null`: 40 for a surface, 60 for contours |
| `level_count` | `10` | 0.6.0 | About how many contour lines, at round heights |
| `levels` | `[]` | 0.6.0 | Or the heights themselves: `[0, 5, 10]` |
| `filled` | `true` | 0.6.0 | Contour: colour between the lines |
| `labels` | `true` | 0.6.0 | Contour: heights written on the lines |
| `scale` | `true` | 0.6.0 | The colour scale at the right |

### Font

| Field | Default | Since | |
|---|---|---|---|
| `bold` | `false` | 0.6.0 | |
| `italic` | `false` | 0.6.0 | |
| `underline` | `false` | 0.6.0 | Not used in plots |
| `script` | `"normal"` | 0.6.0 | Not used in plots |
| `font` | `null` | 0.6.0 | `null`: the usual one |
| `size` | `null` | 0.6.0 | `null`: the usual one |

### Type `image`

| Field | Default | Since | |
|---|---|---|---|
| `type` | required | 0.1.1 | `"image"` |
| `format` | required | 0.1.1 | `"png"`, `"jpeg"` or `"svg"` |
| `data` | required | 0.1.1 | The picture file, in base64 |
| `width` | required | 0.1.1 | As shown on the page |
| `height` | required | 0.1.1 | |

### Type `table`

| Field | Default | Since | |
|---|---|---|---|
| `type` | required | 0.4.0 | `"table"` |
| `cells` | required | 0.4.0 | A list of rows, each a list of texts. One that begins with `=` is a formula: `"=M_u = kN*m"`. Shorter rows are filled up |
| `columns` | `[]` | 0.4.0 | List of [columns](#a-column); missing ones have the default |
| `header_rows` | `1` | 0.4.0 | How many rows at the top are headings |
| `borders` | `true` | 0.4.0 | |

### A column

| Field | Default | Since | |
|---|---|---|---|
| `width` | `110` | 0.4.0 | At least 30 |
| `align` | `"left"` | 0.4.0 | `"left"`, `"center"` or `"right"` |

### Format

| Field | Default | Since | |
|---|---|---|---|
| `decimals` | `6` | 0.1.1 | The most decimal places; zeros at the end are left out |
| `sci_above` | `1e12` | 0.1.1 | From here on numbers are written as `1.5e12` |
| `sci_below` | `1e-4` | 0.1.1 | And below here |
| `units` | `"si"` | 0.3.0 | Units of results without a unit of their own: `"si"`, `"kn_m"`, `"n_mm"`, `"kip_ft"` or `"kip_in"`. Older versions show SI |

### A section

A region belongs to the last section whose `y` is at or above its own.

| Field | Default | Since | |
|---|---|---|---|
| `y` | required | 0.1.1 | Where its line is; the first section is at 0, and they are in order |
| `title` | `""` | 0.1.1 | |
| `collapsed` | `false` | 0.1.1 | Folded away in the app |
| `excluded` | `false` | 0.1.1 | Not calculated: its regions have no results |

### Page

| Field | Default | Since | |
|---|---|---|---|
| `paper` | `"A4"` | 0.1.1 | `"A4"`, `"A3"`, `"A5"`, `"B5"`, `"Letter"`, `"Legal"`, `"Tabloid"` or `"AnsiC"` |
| `landscape` | `false` | 0.1.1 | |
| `margins` | [margins](#margins) | 0.1.1 | |

### Margins

In millimetres. Without `margins`, each is 10.58 (40 points).

| Field | Default | Since | |
|---|---|---|---|
| `top` | required | 0.1.1 | |
| `bottom` | required | 0.1.1 | |
| `left` | required | 0.1.1 | |
| `right` | required | 0.1.1 | |

### Report

The texts may hold `{project}`, `{title}`, `{author}`, `{date}`, `{file}`, `{page}` and `{pages}`.

| Field | Default | Since | |
|---|---|---|---|
| `project` | `""` | 0.4.0 | |
| `title` | `""` | 0.4.0 | Empty: the name of the file |
| `author` | `""` | 0.4.0 | |
| `date` | `null` | 0.4.0 | `null`: the day it is shown or printed |
| `header` | `["", "", ""]` | 0.4.0 | Left, centre and right |
| `footer` | `["", "", ""]` | 0.4.0 | |
| `header_off` | `false` | 0.4.0 | Keep the texts without showing them |
| `footer_off` | `false` | 0.4.0 | |

### Text_default

What the next new text gets, in the app.

| Field | Default | Since | |
|---|---|---|---|
| `font` | `"Plus Jakarta Sans"` | 0.1.1 | |
| `size` | `12` | 0.1.1 | |
| `align` | `"left"` | 0.1.1 | |
| `spacing` | `1.15` | 0.1.1 | |

## Versions

`file_version` tells older programs whether they can show the worksheet correctly. vNomen writes the lowest one that
does, and refuses a file with a higher one than it knows.

| Version | Written since | For |
|---|---|---|
| 1 | 0.1.1 | Every worksheet that does not need version 2 |
| 2 | 0.4.0 | A table, a surface or contour plot, a plot with units on its axes or a second y-axis. vNomen 0.3 and older refuse it; 0.4 and 0.5 show an error in surfaces and contours |

A worksheet with fields its program did not know keeps the version it came with. When a later version changes how
something is written, vNomen brings older files up to date as it opens them.

Files with the extension `.rmath` are from before vNomen had its name, and open too. So does a plain text script, one
statement on each line: it becomes a new worksheet.
