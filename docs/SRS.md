# vNomen software requirements

What vNomen 1.0 has to do, and what shows that it does. This continues the requirements specification of version 0.2.0
(13 December 2026) and keeps its numbers; it follows the structure of IEEE Std 830-1998 and ISO/IEC/IEEE 29148:2018. It is
written for contributors, testers, and engineers who judge whether vNomen suits their calculation reports.

A test (`every_requirement_is_traced` in `engine/tests/documents.rs`) checks that every test and file named here exists.

## 1. Introduction

### 1.1 Scope

vNomen is a desktop engineering calculator laid out like a sheet of paper. Users place formulas anywhere on a page, with
physical units, and see results as 2-D math that recalculate as they type. The page is the report: it prints to PDF and
exports to Word with editable equations.

| Component | Program | Role |
|---|---|---|
| `engine` | library | Lexer, parser, evaluator, units, matrices, symbolic algebra, plots, worksheet model, file format, web page and Word export. No GUI. |
| `app` | `vnomen` | Desktop application: page, 2-D math editor, ribbon, PDF, clipboard. |
| `cli` | `vnomen-cli` | Command line, JSON-lines server and MCP server. |

Out of scope: working on one worksheet together, cloud storage, code signing. macOS is a preview, outside these
requirements.

### 1.2 Terms

| Term | Meaning |
|---|---|
| Worksheet | A document of regions on a page, saved as a `.vnomen` file |
| Region | One item on the page: math, text, plot, table or picture |
| Reading order | The order of calculation: top to bottom, then left to right |
| Section | A band of the page that can be folded away or left out of the calculation |
| Check | A comparison shown as a result, OK or NOT OK |
| FSA | Formula – Substitution – Answer |
| Trace | One curve or list of points in a plot |
| MCP | Model Context Protocol, for tools of AI assistants |

### 1.3 How to read the tables

- **Identifiers** are `FR-<area>-<n>` for functions and `NFR-<area>-<n>` for qualities. A number is never used again.
- **Priority:** High (vNomen is not usable for reports without it), Medium (important, with another way), Low (convenience).
- **Since:** the version that brought the requirement or last changed what it asks.
- **Shown by:** names of tests (`cargo test --workspace`), and checks of the real app in `tools/`, which run on a Windows PC
  with hidden windows, not in CI. **Inspection** and **Demonstration** mean that a person looked or tried; no test repeats it.

## 2. Overall description

### 2.1 The product

vNomen stands alone: no server, no account, no network. The engine is the only source of results. The app and
`vnomen-cli` are thin front ends over it, so a worksheet gives the same results in both. Results are never stored in a
file: they are calculated again when it is opened.

### 2.2 Users

| User | What they do | With |
|---|---|---|
| Practising engineer | Writes design calculations. Knows the math and the units, not programming. The most frequent user. | App |
| Checker | Reads and verifies calculations | App, PDF, Word |
| Script author | Calculates or exports from other programs | `vnomen-cli`, JSON lines |
| AI assistant | Drafts calculations for a user | MCP server |
| Contributor | Builds from source, extends the engine | Source code |

### 2.3 Environment

| Item | Requirement |
|---|---|
| Windows | 10 or 11, 64-bit; installer (MSI) or portable zip |
| Linux | x86-64; Wayland or X11; archive with `install.sh` |
| Graphics | A graphics card and driver that `wgpu` supports |
| Building | Rust stable, edition 2024; the packages named in the README |
| Optional | Word, LibreOffice or Google Docs for `.docx`; a browser for web pages and the guide; an MCP client |

### 2.4 Constraints and assumptions

- All code is Rust; the engine depends on no GUI library. The app uses egui/eframe 0.37, and `rfd` for file dialogs.
- The text font (Plus Jakarta Sans) and the math font (Libertinus Math) are built in.
- vNomen is under the MIT licence, and its builds are not code-signed.
- Users know engineering units and the reading order. Word reads Office Math in `.docx` and MathML from the clipboard;
  browsers draw MathML.

## 3. Interfaces

### 3.1 User interface

| ID | Interface |
|---|---|
| UI-1 | Introduction worksheet at the first start of a version; after that the start window with New, Open, templates and recent worksheets |
| UI-2 | Ribbon with the tabs File, Home, Insert, Math, Solve, Matrix, Units, Page, View and Help; Plot and Table while one is selected |
| UI-3 | Page with a dot grid; page view with sheets of paper; section margin at the left |
| UI-4 | Status bar: messages, counts of regions, errors, failed checks, overlaps and regions beside the page (click to go there), calculation time, *Stop*, page view and zoom |
| UI-5 | Windows and panels: Variables & units, Syntax, find bar, Unit conversion, print window, Plot options, About |
| UI-6 | User guide: one offline web page with a search box |
| UI-7 | Light and dark theme with five hues that carry meaning |
| UI-8 | Keyboard shortcuts as in the guide's [shortcut chapter](manual/shortcuts.md) |

### 3.2 Files and other programs

| Interface | Direction | Form |
|---|---|---|
| Worksheet | Read, write | `.vnomen` JSON, versions 1 and 2 ([FILE-FORMAT.md](FILE-FORMAT.md)); `.rmath` and text scripts are read |
| CSV | Read | Comma, semicolon or tab |
| Word | Write | `.docx` with Office Math equations, Word tables, header and footer, PNG plots |
| Web page | Write | One HTML file with MathML and SVG |
| PDF | Write | Pages with searchable text |
| Pictures | Read | PNG, JPEG, SVG from a file, a drop or the clipboard |
| Clipboard | Read, write | HTML with MathML, plain text, and the regions themselves; rows of a spreadsheet |
| Command line, JSON lines, MCP | Read, write | [CLI.md](CLI.md), protocol 1, over stdin and stdout only |

There is no special hardware, and there are no network connections.

## 4. Functions

Each requirement reads "The system shall …".

### 4.1 Worksheet and regions

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| FR-WS-1 | Create a math region where the user clicks on empty page space | High | 0.1 | `tools/undo_check.py` |
| FR-WS-2 | Hold math, text, plot, table and picture regions, each at a free position | High | 0.4 | `what_is_saved_can_be_opened`, `tools/shot_check.py` |
| FR-WS-3 | Calculate in reading order; a name is known only below or to the right of its definition | High | 0.1 | `order_is_top_to_bottom_then_left_to_right`, `definition_below_use_is_an_error` |
| FR-WS-4 | Recalculate after every edit while Automatic is on, and on F9 | High | 0.1 | `tools/motion_check.py`; F9: Demonstration |
| FR-WS-5 | Show an error at its region and go on with the later ones | High | 0.1 | `errors_do_not_stop_later_regions`, `error_span_points_at_problem` |
| FR-WS-6 | Select, move, copy and delete one or several regions, with the mouse and the keyboard | High | 0.6 | `tools/undo_check.py` |
| FR-WS-7 | Outline overlapping regions and count them | Medium | 0.1 | Demonstration |
| FR-WS-8 | Undo and redo the last 200 edits, each edit in one step | High | 0.5.1 | `tools/undo_check.py` |
| FR-WS-9 | Fold sections away (still calculated), leave them out of the calculation, and name them | Medium | 0.1 | `sections_split_and_exclude`, `folded_sections_move_the_rest_up`, `tools/undo_check.py` |
| FR-WS-10 | Find text in formulas, results and text, outline the matches and step through them | Medium | 0.1.1 | Demonstration |
| FR-WS-11 | Line regions up left, on their `=`, in the middle or right | Medium | 0.5.1 | `several_regions_line_up_with_each_other`, `one_region_lines_up_on_the_page` |
| FR-WS-12 | Without page view, grow the page to the right for regions past its edge, and move them back on request | Low | 0.6 | `the_page_grows_without_moving_its_left_edge`, `rows_in_the_way_keep_the_order_of_calculation` |
| FR-WS-13 | Bring in the variables, functions and units of another worksheet with `include`, and recalculate when that file is saved | Medium | 0.4 | `definitions_come_in_under_their_names`, `errors_name_the_file`, `paths_and_changes` |
| FR-WS-14 | Stop a long calculation on request, keep what is done, and end a calculation that an edit has overtaken | High | 1.0 | `long_calculations_stop`, `a_stop_ends_with_its_calculation`, `tools/crash_check.py` |

### 4.2 Math entry and display

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| FR-ME-1 | Build 2-D math while typing: fraction, power, root, absolute value, subscript, matrix, index, Greek letters, symbolic arrow | High | 0.1 | `typing_builds_structures`, `greek_commands`, `typing_matrices` |
| FR-ME-2 | Turn `name=` into `name :=` for a new name; a second `=` gives a plain one | High | 0.1 | `equals_defines_new_names` |
| FR-ME-3 | Accept `x := e`, `x =`, `e =`, `x := e =`, `f(x) := e` and `e →` | High | 0.1 | `statements`, `define_and_show` |
| FR-ME-4 | Make a region a text region when it begins with `"` or with a word and a space | Medium | 0.1.3 | `plain_words_become_text` |
| FR-ME-5 | Select part of a formula, always as whole fractions, roots, matrices and names | High | 0.2 | `selection_takes_whole_structures`, `selection_never_splits_roots_and_matrices`, `select_grow_steps_out_one_structure_at_a_time` |
| FR-ME-6 | Replace or wrap a selection by typing; copy, cut and paste pieces with their structure | High | 0.2 | `typing_over_and_wrapping`, `copy_and_paste_pieces`, `cut_and_paste_keeps_the_formula_whole` |
| FR-ME-7 | Suggest variables, functions and units that fit a typed name, without covering the ribbon or the region | Medium | 0.2.1 | `variables_then_functions_then_units`, `list_stays_off_the_ribbon_and_the_status_bar` |
| FR-ME-8 | Show the result vNomen adds in grey while the region is typed | Low | 0.2 | Demonstration |
| FR-ME-9 | Size the caret to the text beside it | Low | 0.2 | Demonstration |
| FR-ME-10 | Show calculations as Formula – Substitution – Answer, for all or one | High | 0.1 | `fsa_substitution`, `fsa_lines_up_at_the_signs` |
| FR-ME-11 | Offer Natural view: `:=` drawn as `=` | Low | 0.1 | Demonstration |
| FR-ME-12 | Let the user choose the math font | Low | 0.1 | `libertinus_has_math_italics`; choosing: Demonstration |
| FR-ME-13 | Type and draw Σ and Π with their index, bounds and term | Medium | 0.6 | `typing_sums_and_products`, `sums_open_as_they_were_typed`, `sums_get_brackets_where_the_term_would_not_end` |

### 4.3 Units

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| FR-UN-1 | Attach a unit to any number and carry it through every operation | High | 0.1 | `units`, `results_carry_units` |
| FR-UN-2 | Refuse to add or compare quantities of different kinds | High | 0.1 | `unit_errors` |
| FR-UN-3 | Know SI prefixes, US customary and other units | High | 0.1 | `lookup_with_prefixes`, `us_customary_units`, `table_is_complete_and_right` |
| FR-UN-4 | Show a result in the unit typed after `=` | High | 0.1 | `units`, `units_in_text_output` |
| FR-UN-5 | Ask for plain numbers in functions such as `ln`; carry units through roots, powers, solvers and integrals | High | 0.1 | `unit_errors`, `solvers`, `powers` |
| FR-UN-6 | Read a name as a variable where a region begins or one is defined, and as a unit after a number and after the `=` of a result | High | 0.2 | `variables_and_units_share_names` |
| FR-UN-7 | Say why a unit alone has no value, and offer to write it as `1 A` | Medium | 0.2.1 | `lone_unit_says_why_and_offers_a_fix`, `units_shown_alone_are_fixed` |
| FR-UN-8 | Convert between metric and US customary units | Medium | 0.1 | `table_is_complete_and_right`; the window: Demonstration |
| FR-UN-9 | List the variables with their values, and all units | Medium | 0.5.1 | `values_are_shown_as_typed_when_there_is_nothing_to_calculate`, `subscripts_of_names_are_lowered` |
| FR-UN-10 | Let a worksheet define units of its own | Medium | 0.3 | `user_units` |
| FR-UN-11 | Show results without a typed unit in SI, kN·m, N·mm, kip·ft or kip·in, as saved in the worksheet | High | 0.3 | `unit_systems`, `unit_system_of_the_worksheet` |

### 4.4 Calculation

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| FR-CA-1 | Calculate with real and complex numbers and the constants π, e and i | High | 0.1 | `arithmetic`, `complex_numbers`, `complex_arithmetic` |
| FR-CA-2 | Calculate with matrices and vectors | High | 0.1 | `matrices`, `linear_algebra`, `every_function_is_in_the_guide_with_a_true_example` |
| FR-CA-3 | Support user functions, also recursive, up to 100 calls deep | High | 0.1 | `variables_and_functions`, `endless_recursion_is_an_error` |
| FR-CA-4 | Support conditions, steps and loops; end a loop after 1,000,000 rounds | High | 0.1 | `programming`, `comparisons` |
| FR-CA-5 | Find roots, integrals, derivatives, sums and products numerically, with units | High | 0.1 | `solvers`, `roots`, `integrals_and_derivatives`, `polynomial_roots` |
| FR-CA-6 | Give exact results with `→`: simplify, expand, factor, substitute, derive, integrate, solve up to degree 4, linear systems and matrices of symbols | Medium | 0.3 | `algebra`, `calculus`, `solving`, `exact_cubic_and_quartic`, `linear_systems`, `algebra_functions_with_equals` |
| FR-CA-7 | Show 0 to 15 decimal places, without trailing zeros, and powers of ten for very large and small numbers | High | 0.1 | `formatting`, `numbers` |
| FR-CA-8 | Warn when a name in use is defined again; with Strict names, refuse it | Medium | 0.2 | `redefinitions_warn_or_fail_when_strict` |
| FR-CA-9 | Show a comparison as OK or NOT OK, chains included, and count the ones that fail | High | 0.4 | `comparisons_are_checks`, `chained_comparisons`, `a_failed_check_that_looks_equal_says_why` |
| FR-CA-10 | Read tables of values: straight lines, spline, two-way, bands; a value outside a table is an error | High | 0.3 | `interpolation`, `two_way_table`, `band_lookup` |
| FR-CA-11 | Give median, standard deviation, variance, percentile and count | Medium | 0.3 | `statistics` |
| FR-CA-12 | Solve systems of equations with `find`, also as a solve block with inequalities | Medium | 0.3 | `systems_of_equations`, `given_find_blocks` |
| FR-CA-13 | Solve differential equations and systems of them | Medium | 0.3 | `differential_equations` |
| FR-CA-14 | Read a matrix from a CSV file beside the worksheet, with units | Medium | 0.3 | `plain_numbers_and_headings`, `units_in_cells`, `files_next_to_the_worksheet` |
| FR-CA-15 | Give an error, not a number, where a function has no value (`tan(90 deg)`, division by zero) | High | 0.5.1 | `tan_has_no_value_at_a_right_angle`, `errors` |

### 4.5 Plots

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| FR-PL-1 | Draw expressions in x, functions, lists of points and vectors | High | 0.1 | `samples_functions`, `data_points_and_svg` |
| FR-PL-2 | Take more points where a curve bends, and leave a gap where it has no value or jumps | High | 0.1 | `gaps_and_poles` |
| FR-PL-3 | Draw each trace as a line, as dots or both | Medium | 0.2 | `data_points_and_svg`, `tools/undo_check.py` |
| FR-PL-4 | Zoom, pan and fit a plot; show or hide grid and legend | Medium | 0.1 | `zoom_and_pan` |
| FR-PL-5 | Insert a plot of the selected function | Low | 0.1 | Demonstration |
| FR-PL-6 | Give axes a title, a unit, a logarithmic scale and a second y-axis, and points a name | High | 0.4 | `axis_units`, `log_axes`, `second_axis_and_point_names`, `tools/shot_check.py` |
| FR-PL-7 | Draw a function of x and y, or a matrix of heights, as a surface that can be turned or as contour lines | Medium | 0.6 | `functions_units_and_matrices`, `levels_are_round_or_given`, `gaps_at_jumps_and_poles`, `turning_only_draws_again` |
| FR-PL-8 | Set font, size, bold and italic of titles and numbers | Low | 0.6 | `fonts_of_titles_and_numbers`, `tools/shot_check.py` |
| FR-PL-9 | Copy a plot as a picture | Low | 0.4 | Demonstration |

### 4.6 Text, tables, pictures and pages

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| FR-TX-1 | Format text: font, size, bold, italic, underline, super- and subscript, alignment, line spacing | Medium | 0.1 | `runs_round_trip`, `scripts_are_off_the_baseline` |
| FR-TX-2 | Insert PNG, JPEG and SVG pictures, resize them, and keep them inside the worksheet | Medium | 0.1 | `round_trip`; inserting: Demonstration |
| FR-TX-3 | Offer page view with paper size, orientation and margins, and keep regions inside the margins | High | 0.6 | `a4_default`, `tools/shot_check.py` |
| FR-TX-4 | Zoom the page apart from the size of the interface | Low | 0.1 | `plus_and_minus_walk_every_step` |
| FR-TX-5 | Hold tables of text, results and checks; take rows from a spreadsheet | High | 0.4 | `cells_hold_text_and_formulas`, `rows_and_columns`, `spreadsheet_text` |
| FR-TX-6 | Print a header and a footer with project, title, author, date, file and page numbers | High | 0.4 | `fields_are_filled_in`, `switched_off_lines_keep_their_text` |
| FR-TX-7 | Resize a text box; its lines wrap again and nothing is cut off | Medium | 0.6 | `a_text_box_keeps_its_other_edge`, `tools/undo_check.py` |

### 4.7 Files, output and clipboard

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| FR-IO-1 | Save and open worksheets as readable JSON, without results | High | 0.1 | `roundtrip`, `the_document_names_every_field_and_its_default` |
| FR-IO-2 | Refuse other programs' files and what only a newer version can read, and say what to do | High | 1.0 | `rejects_other_files`, `what_cannot_be_kept_needs_a_newer_version`, `problems_with_files_say_what_to_do` |
| FR-IO-3 | Read `.rmath` files from before the program was renamed | Medium | 0.1 | `opens_files_from_before_the_rename` |
| FR-IO-4 | Write a file whole or not at all, and leave a read-only file alone | High | 0.5.1 | `atomic_write`, `a_read_only_file_is_kept` |
| FR-IO-5 | Save by itself every 1 to 30 minutes when switched on; keep a copy of untitled work | Medium | 0.5.1 | Demonstration |
| FR-IO-6 | Save as PDF with paper, page range, grey or colour, several pages a sheet and booklets; warn about errors, overlaps and regions too wide | High | 0.5.1 | `writes_a_valid_looking_pdf`, `page_ranges`, `layouts` |
| FR-IO-7 | Export to Word with editable equations, Word tables, header and footer, text and pictures | High | 0.4 | `document_has_equations_tables_text_and_pictures`, `tables_are_word_tables`, `headers_and_footers_are_word_parts` |
| FR-IO-8 | Export one web page with 2-D math and plots | Medium | 0.1 | `page_has_math_plots_and_errors` |
| FR-IO-9 | Copy all results as lines of text | Low | 0.1 | Demonstration |
| FR-IO-10 | Copy regions so that Word gets equations, other programs text, and vNomen the regions | High | 0.4 | `copies_as_mathml_for_word_and_as_plain_text`, `regions_go_round_the_clipboard_unchanged`, `linux_clipboard_holds_html_text_and_regions` |
| FR-IO-11 | Write a copied definition with `=` or `:=`, as set | Low | 0.2 | `copies_as_mathml_for_word_and_as_plain_text` |
| FR-IO-12 | Start a worksheet from a built-in or own template | Medium | 0.4 | `built_in_templates_calculate_without_errors`, `own_templates_are_listed_by_name` |
| FR-IO-13 | Ask before replacing a file that something else has changed | High | 0.5.1 | `a_file_changed_elsewhere_is_noticed` |
| FR-IO-14 | Keep the fields of a file it does not know, and name them | High | 1.0 | `what_is_not_known_is_kept`, `unknown_fields_go_where_their_thing_goes` |
| FR-IO-15 | Give regions with a doubled id an id of their own, and say so | High | 1.0 | `doubled_ids_get_their_own` |

### 4.8 Command line and servers

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| FR-CL-1 | Offer the commands and flags of [CLI.md](CLI.md), and refuse any other | High | 1.0 | `command_line`, `mistyped_arguments`, `help_and_documentation_name_what_there_is` |
| FR-CL-2 | End with 0 when all is well, 1 when a statement (or, with `--checks`, a check) fails, 2 when called wrongly or a file fails | High | 1.0 | `command_line` |
| FR-CL-3 | Give every result as JSON with the documented fields | High | 0.1 | `documentation_names_every_field_of_a_reply`, `command_line` |
| FR-CL-4 | Serve the JSON-lines commands over one worksheet kept in memory; a refused request changes nothing | High | 1.0 | `json_lines`, `stdio_session_keeps_definitions`, `a_refused_request_changes_nothing` |
| FR-CL-5 | Serve the same session as MCP tools, with readable text and structured content | High | 1.0 | `mcp`, `mcp_handshake_and_tools`, `mcp_tables` |
| FR-CL-6 | Take the style of each trace | Low | 0.2 | `json_lines` |
| FR-CL-7 | Stop a calculation after a given time | Medium | 1.0 | `a_request_that_takes_too_long_is_stopped`, `bad_timeouts` |
| FR-CL-8 | State its version and the number of its protocol | Medium | 1.0 | `command_line`, `json_lines`, `mcp` |

### 4.9 Help, settings and recovery

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| FR-HS-1 | Open the offline guide with F1 and the syntax reference with Shift+F1 | Medium | 0.1.3 | `links_lead_somewhere`; opening: Demonstration |
| FR-HS-2 | Show what vNomen is, its licence, and every font and library with its licence; open the forms to report and suggest | Medium | 0.2.1 | `report_link_fills_in_the_bug_form`; the window: Demonstration |
| FR-HS-3 | Remember settings between sessions | Medium | 0.1 | `tools/start_check.py` |
| FR-HS-4 | After any crash, keep the unsaved changes and a report, and offer the changes at once or at the next start | High | 1.0 | `a_kept_worksheet_is_rescued`, `tools/crash_check.py` |
| FR-HS-5 | Open an introduction at the first start of a version | Medium | 0.6 | `the_introduction_names_every_shortcut_and_ends_with_a_new_file`, `tools/start_check.py` |
| FR-HS-6 | Move regions, windows and changed results softly, or not at all when the system or the user says so; motion never changes what is on the page | Low | 0.5.1 | `only_results_that_look_different_are_marked`, `tools/motion_check.py` |
| FR-HS-7 | Give every command one place on the ribbon, on tabs that fit a window 1200 points wide | Medium | 0.6 | `each_command_is_on_the_ribbon_once`, `each_tab_fits_a_1200_point_window` |
| FR-HS-8 | Describe every built-in function with a true example in the guide | Medium | 1.0 | `every_function_is_in_the_guide_with_a_true_example` |

## 5. Qualities

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| NFR-PE-1 | Recalculate worksheets like the examples while the user types | High | 0.1 | Demonstration |
| NFR-PE-2 | Show the time of the last calculation | Low | 0.1 | Inspection |
| NFR-PE-3 | Compile image and compression libraries optimized even in debug builds | Low | 0.1 | Inspection |
| NFR-PE-4 | Bound calculations that do not end: 100 nested calls, 1,000,000 rounds of a loop | High | 0.1 | `endless_recursion_is_an_error`, `programming` |
| NFR-PE-5 | Do not draw while nothing changes | Medium | 0.5.1 | `tools/motion_check.py` |
| NFR-RE-1 | Never leave a half-written file | High | 0.1 | `atomic_write` |
| NFR-RE-2 | Lose no work in a crash, also when the graphics card is lost | High | 1.0 | `tools/crash_check.py` |
| NFR-RE-6 | Hours of editing, undoing and saving do not crash, slow down or fill the memory, and every undo restores the worksheet | High | 1.0 | `tools/soak_check.py`, `tools/undo_check.py` |
| NFR-RE-3 | An error in one region does not stop the later ones | High | 0.1 | `errors_do_not_stop_later_regions` |
| NFR-RE-4 | Never trust results from a file; calculate them again | High | 0.1 | Inspection |
| NFR-RE-5 | Give a result or an error for any damaged input, never a crash | High | 1.0 | `damaged_input_never_crashes`, `deep_nesting_is_an_error_not_a_crash` |
| NFR-AC-1 | Give the same results in the app, on the command line and from the servers | High | 0.1 | `json_roundtrip`; one engine: Inspection |
| NFR-AC-2 | Find every sum and comparison of quantities that do not match | High | 0.1 | `unit_errors` |
| NFR-SE-1 | Open no network connection, send nothing | High | 0.1 | Inspection |
| NFR-SE-2 | Servers read stdin and write stdout; file paths start at the folder they were started in | Medium | 0.1 | `stdio_files_and_bad_input` |
| NFR-SE-3 | Answer damaged and foreign files with a message | High | 0.1 | `rejects_other_files`, `damaged_input_never_crashes` |
| NFR-US-1 | Every structure of a formula and every suggestion can be reached from the keyboard | High | 0.1 | `navigation_through_fraction`, `moving_and_deleting_in_a_sum` |
| NFR-US-2 | Colour carries meaning, the same in the light and the dark theme | Medium | 0.2 | `tools/shot_check.py`; Inspection |
| NFR-US-3 | Errors are plain sentences that name the problem | High | 0.5.1 | `helpful_errors`, `messages_read_as_sentences` |
| NFR-US-4 | The guide works offline and covers every feature and function | Medium | 1.0 | `every_function_is_in_the_guide_with_a_true_example`, `every_change_has_its_place` |
| NFR-PO-1 | Run on Windows 10 and 11 and on x86-64 Linux | High | 0.1.1 | `.github/workflows/ci.yml`, `.github/workflows/release.yml` |
| NFR-PO-2 | Look the same on every computer: fonts are built in | High | 0.1.3 | `text_font_is_built_in`, `libertinus_has_math_italics` |
| NFR-PO-3 | Write `.docx` files that Word, LibreOffice and Google Docs open | High | 0.1 | Demonstration |
| NFR-MA-1 | Keep the engine free of GUI code | Medium | 0.1 | Inspection |
| NFR-MA-2 | Save worksheets so that they compare well in version control | Low | 0.1 | `roundtrip` |
| NFR-MA-3 | Renew the lists of licences after a change of libraries | Medium | 0.2 | `tools/third_party.py` |
| NFR-IN-1 | Offer an installer that opens `.vnomen` files, puts `vnomen-cli` on the PATH and replaces the version before, and a portable zip | High | 0.1.3 | Demonstration |
| NFR-IN-2 | Install on Linux without root, with a menu entry | Medium | 0.1.1 | Demonstration |
| NFR-LE-1 | Come with every licence text | High | 0.2 | Inspection |

## 6. Compatibility

What 1.0 promises, in the words of the guide: [What 1.0 promises](manual/promises.md).

| ID | Requirement | Priority | Since | Shown by |
|---|---|---|---|---|
| CR-1 | Open every worksheet of every version, with the same results; each difference is explained in the changelog | High | 1.0 | `old_worksheets_keep_their_results`, `opens_files_from_before_the_rename` |
| CR-2 | A unit alone in a region (`A =`) is "not defined" since 0.2; the repair is offered | Medium | 0.2.1 | `lone_unit_says_why_and_offers_a_fix` |
| CR-3 | Bring files of an older format up to date step by step | High | 1.0 | `old_files_are_brought_up_to_date` |
| CR-4 | Remove, rename or give another meaning to no function, command, flag, parameter, field or tool before 2.0 | High | 1.0 | `command_line`, `json_lines`, `mcp`, `this_test_notices_what_breaks_a_script` |
| CR-5 | A user's own definition goes before a built-in function of the same name, so that a new function does not change an old worksheet | High | 1.0 | `variables_and_functions`, `redefinitions_warn_or_fail_when_strict` |

### Known limits

- Units belong to whole results: a matrix shows different units per element, not per column.
- Cells of a table cannot refer to each other, and vNomen's own pages do not repeat the heading of a table.
- Exact solutions end at degree 4, symbolic determinants at 6×6 and inverses at 5×5.
- A power cut, or a program ended from outside, leaves only the last save or auto-save.
- After the graphics card is lost the program has to start again. The known cause, NVIDIA's Vulkan driver, is avoided on
  Windows by drawing with DirectX 12; on Linux vNomen still draws with Vulkan.
- With **Strict names** on, a function added in a later version is an error in a worksheet that defines the same name.

## 7. Changes since 0.2 and their place

Every entry under *New* and *Changed* in the [changelog](../CHANGELOG.md) since 0.2.0, the requirement it belongs to, and
where it is described. The test `every_change_has_its_place` fails when an entry is missing here.

| Version | Entry | Requirement | Described in |
|---|---|---|---|
| 1.0.0 | Stop a calculation | FR-WS-14 | [Getting started](manual/getting-started.md#saving) |
| 1.0.0 | Worksheets of newer versions | FR-IO-14 | [Getting started](manual/getting-started.md#saving) |
| 1.0.0 | The user guide is complete | FR-HS-8, NFR-US-4 | [User guide](manual/index.md#contents) |
| 1.0.0 | vnomen-cli --timeout | FR-CL-7 | [Scripts and AI agents](manual/agents.md#command-line) |
| 1.0.0 | vnomen-cli --version | FR-CL-8 | [Scripts and AI agents](manual/agents.md#command-line) |
| 1.0.0 | After a crash | FR-HS-4 | [Getting started](manual/getting-started.md#saving) |
| 1.0.0 | vnomen-cli run shows | FR-CL-1 | [Scripts and AI agents](manual/agents.md#command-line) |
| 1.0.0 | A mistyped flag | FR-CL-1 | [Scripts and AI agents](manual/agents.md#command-line) |
| 1.0.0 | A mistyped parameter | FR-CL-4 | [Scripts and AI agents](manual/agents.md#programs-json-lines) |
| 1.0.0 | Renamed in the replies | FR-CL-4 | [CLI.md](CLI.md#json-lines-vnomen-cli-serve---stdio) |
| 1.0.0 | Renamed, with the old names | FR-CL-5 | [Scripts and AI agents](manual/agents.md#ai-assistants-mcp) |
| 1.0.0 | An unknown kind of region | FR-IO-2 | [Getting started](manual/getting-started.md#saving) |
| 0.6.0 | Introduction: | FR-HS-5 | [Getting started](manual/getting-started.md#the-window) |
| 0.6.0 | Surfaces and contour lines | FR-PL-7 | [Plots](manual/plots.md#surfaces-and-contours) |
| 0.6.0 | Σ and Π | FR-ME-13 | [Writing math](manual/writing-math.md#what-typing-does) |
| 0.6.0 | Shift+click | FR-WS-6 | [Getting started](manual/getting-started.md#moving-things-around) |
| 0.6.0 | Regions beside the page | FR-WS-12 | [Text, tables, sections and pages](manual/text-and-layout.md#page-view-and-paper) |
| 0.6.0 | Fonts in plots | FR-PL-8 | [Plots](manual/plots.md#working-with-a-plot) |
| 0.6.0 | Resize a text box | FR-TX-7 | [Text, tables, sections and pages](manual/text-and-layout.md#text-regions) |
| 0.6.0 | Two more examples | FR-IO-12 | [Getting started](manual/getting-started.md#templates) |
| 0.6.0 | Ctrl+T inserts | FR-WS-6 | [Keyboard shortcuts](manual/shortcuts.md#editing) |
| 0.6.0 | The ribbon is in order | FR-HS-7 | [Getting started](manual/getting-started.md#where-commands-moved-in-06) |
| 0.6.0 | Page view has a button | FR-TX-3 | [Text, tables, sections and pages](manual/text-and-layout.md#page-view-and-paper) |
| 0.5.1 | Animation: | FR-HS-6 | [Settings](manual/settings.md#motion) |
| 0.5.1 | Align regions | FR-WS-11 | [Text, tables, sections and pages](manual/text-and-layout.md#lining-regions-up) |
| 0.5.1 | File → Settings → Animation | FR-HS-6 | [Settings](manual/settings.md#motion) |
| 0.5.1 | macOS, as a preview | – | [What 1.0 promises](manual/promises.md#what-is-not-promised) |
| 0.5.1 | A worksheet dropped | FR-IO-1 | [Getting started](manual/getting-started.md#saving) |
| 0.5.1 | Right-click menus | FR-HS-7 | nothing to describe: seen in use |
| 0.5.1 | tan(90 deg) | FR-CA-15 | [Function reference](manual/functions.md#angles-and-trigonometry) |
| 0.5.1 | A failed check whose | FR-CA-9 | [Writing math](manual/writing-math.md#checks-ok-or-not-ok) |
| 0.5.1 | Clearer message when | NFR-US-3 | nothing to describe: the message itself |
| 0.5.1 | Dialogs keep | NFR-US-1 | [Keyboard shortcuts](manual/shortcuts.md#dialogs-and-long-calculations) |
| 0.5.1 | Narrow windows | FR-HS-7 | [Getting started](manual/getting-started.md#the-window) |
| 0.5.1 | Notes, captions | NFR-US-2 | nothing to describe: seen in use |
| 0.5.1 | Variables & units shows | FR-UN-9 | [Writing math](manual/writing-math.md#definitions-and-results) |
| 0.5.1 | Messages about files | FR-IO-2 | [Getting started](manual/getting-started.md#if-something-goes-wrong) |
| 0.5.1 | New icons for the plot | NFR-US-2 | nothing to describe: seen in use |
| 0.4.0 | Checks. | FR-CA-9 | [Writing math](manual/writing-math.md#checks-ok-or-not-ok) |
| 0.4.0 | Tables. | FR-TX-5 | [Text, tables, sections and pages](manual/text-and-layout.md#tables) |
| 0.4.0 | Header & Footer tab | FR-TX-6 | [Text, tables, sections and pages](manual/text-and-layout.md#header-and-footer) |
| 0.4.0 | Plots for reports | FR-PL-6, FR-PL-9 | [Plots](manual/plots.md#axes-and-labels-for-a-report) |
| 0.4.0 | Shared worksheets | FR-WS-13 | [Functions, matrices and solving](manual/functions-matrices.md#definitions-from-another-worksheet) |
| 0.4.0 | Templates. | FR-IO-12 | [Getting started](manual/getting-started.md#templates) |
| 0.4.0 | Linux: | FR-IO-10 | [Printing and export](manual/export.md#copy-and-paste-into-word) |
| 0.4.0 | vnomen-cli serve: set_report | FR-CL-4, FR-CL-5 | [Scripts and AI agents](manual/agents.md#ai-assistants-mcp) |
| 0.4.0 | A comparison alone | FR-CA-9 | [Writing math](manual/writing-math.md#checks-ok-or-not-ok) |
| 0.4.0 | a < b < c | FR-CA-9 | [Writing math](manual/writing-math.md#checks-ok-or-not-ok) |
| 0.4.0 | PDF pages | FR-IO-6 | [Printing and export](manual/export.md#pdf-ctrlp) |
| 0.4.0 | A worksheet with a table | FR-IO-2 | [What 1.0 promises](manual/promises.md#what-is-not-promised) |
| 0.4.0 | The concrete examples | FR-IO-12 | [Getting started](manual/getting-started.md#templates) |
| 0.3.0 | Your own units | FR-UN-10 | [Units](manual/units.md#your-own-units) |
| 0.3.0 | Units of results | FR-UN-11 | [Units](manual/units.md#units-of-results-for-the-whole-worksheet) |
| 0.3.0 | Code tables | FR-CA-10 | [Function reference](manual/functions.md#reading-tables) |
| 0.3.0 | Statistics | FR-CA-11 | [Function reference](manual/functions.md#statistics) |
| 0.3.0 | Systems of equations | FR-CA-12 | [Functions, matrices and solving](manual/functions-matrices.md#several-equations-at-once) |
| 0.3.0 | Differential equations | FR-CA-13 | [Functions, matrices and solving](manual/functions-matrices.md#differential-equations) |
| 0.3.0 | CSV files | FR-CA-14 | [Functions, matrices and solving](manual/functions-matrices.md#reading-a-csv-file) |
| 0.3.0 | Exact algebra | FR-CA-6 | [Functions, matrices and solving](manual/functions-matrices.md#symbolic-math-) |
| 0.3.0 | Start page | – | nothing to describe: seen in use |
| 0.3.0 | expand, factor, simplify | FR-CA-6 | [Functions, matrices and solving](manual/functions-matrices.md#symbolic-math-) |
| 0.3.0 | A matrix whose elements | FR-UN-11 | [Functions, matrices and solving](manual/functions-matrices.md#matrices-and-vectors) |
| 0.3.0 | Text in quotes | FR-CA-14 | [Functions, matrices and solving](manual/functions-matrices.md#reading-a-csv-file) |
| 0.3.0 | given alone | FR-CA-12 | [Functions, matrices and solving](manual/functions-matrices.md#several-equations-at-once) |
| 0.2.1 | Fix units shown alone | FR-UN-7 | [Units](manual/units.md#a-variable-and-a-unit-with-the-same-name) |
| 0.2.1 | Report a problem | FR-HS-2 | [Getting started](manual/getting-started.md#if-something-goes-wrong) |

## 8. History

| Version | Date | |
|---|---|---|
| 1.0 | 2026-12-13 | First specification, for vNomen 0.2.0 (a Word file outside this repository) |
| 2.0 | 2026-12-24 | For vNomen 1.0: moved here, requirements of 0.2.1 to 1.0 added, each traced to what shows it |
