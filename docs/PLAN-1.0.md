# vNomen 1.0.0 build plan: stable

Drafted 2026-12-24 from the v1.0 section of [ROADMAP.md](ROADMAP.md) and the source at 06193d2 (0.6.0).

1.0 is a promise, not a feature list: worksheets keep opening and keep their results, scripts keep working, and work
is not lost. The only new thing to learn is a way to stop a long calculation.

Sizes are relative: **S** small, **M** medium, **L** large.

## What was found on 2026-12-24

| # | Finding | How it was seen | Phase |
|---|---|---|---|
| 1 | **A crash while the window is painted loses unsaved work.** The rescue only surrounds vNomen's own drawing code (`VnomenApp::ui`), not the graphics library that runs after it. | Two crash reports of 0.5.1, 2026-12-24 02:16, in `egui-wgpu` (`renderer.rs:1033`, no buffer from the graphics card); no recovered worksheet beside them. Cause of the failure itself not known yet. | 1 |
| 2 | **Two regions with the same id show a wrong result, without a word.** `a =` showed the result of the region `a := 2`. The app does not write such files; scripts and AI assistants can. | A file made for the test, `vnomen-cli run` | 1 |
| 3 | **What a newer version wrote is dropped on saving.** Unknown fields vanish at every level of the file. | Opened and exported a file with four invented fields; all were gone | 2 |
| 4 | An unknown kind of region is reported as "the file is damaged". | Same | 2 |
| 5 | **A long calculation cannot be stopped.** The page stays grey until it ends; a replaced calculation goes on in the background. A loop limit exists, but loops inside loops multiply it. | A nested loop was still running after 20 s; `app/src/busy.rs` has no way to stop | 1 |
| 6 | The protocols carry no version of their own, and `vnomen-cli --version` is an error. | Tried | 3 |
| 7 | 33 built-in functions, `acos`, `submatrix` and `norm` among them, are not named in the user guide. | Search of the guide for every name in `vnomen-cli functions` | 4 |
| 8 | The SRS describes 0.2.0 and is not in the repository. | It is a Word file in `E:\Project vNomen` | 4 |

In order already: worksheets from 0.1.3 to 0.5.1 in the repository's history open in 0.6 (whether every *number* is
the same is phase 2); 5000 regions calculate in 0.2 s; endless recursion and deep nesting are errors, not crashes; the
code has no open TODOs; GitHub has no open issues.

The other two crash reports (0.3.0, 2026-12-18) come from the test switch `VNOMEN_FPS` writing to a closed terminal.

## Decisions

"Proposed" is a choice made in this plan; change it before its phase starts.

| # | Question | Decision |
|---|---|---|
| 1 | New features in 1.0? | Proposed: none except stopping a calculation. Everything else waits for 1.1. |
| 2 | What happens to parts of a file this version does not know? | Proposed: unknown fields are kept and saved again, with a notice. An unknown kind of region is refused, with "needs a newer vNomen". |
| 3 | What may change in 1.x? | Proposed: only additions. No command, field, function or syntax is removed or changes meaning before 2.0. |
| 4 | May a result change in 1.x? | Proposed: only to fix an error, and the changelog names it. |
| 5 | Where does the SRS live? | Proposed: as `docs/SRS.md`, so that it changes together with the code. The Word file stays as it is. |
| 6 | macOS | Stays a preview, outside the promise (decided for 0.5; there is no Mac to test on). |
| 7 | Code signing | None (decided 2026-12-23). |

## Phase 1: no lost work, no silent errors (L)

- **Rescue for every crash.** Keep a copy of the worksheet that the crash hook can save, whichever code failed. The next
  start offers the recovered worksheet.
- **The graphics failure:** try to reproduce it (large worksheet, zoom, graphics driver restarted, hidden desktop) and
  look for a known fix in `egui-wgpu`. If it cannot be reproduced, the rescue is the answer and the plan says so.
- **Doubled ids** get a new id when a file is opened, with a notice.
- **Stop a calculation:** Esc or a *Stop* button beside "Calculating…". Regions already calculated keep their results,
  the others say "stopped". Editing during a long calculation stops the old one. `vnomen-cli` gets `--timeout`.
- **`VNOMEN_FPS`** no longer crashes when the terminal is closed.
- **Damaged input:** a test feeds cut-off and altered worksheets, CSV files and formulas to the engine. Every one must
  give a result or an error, never a crash.

Done when: a test crash in the painting step leaves a worksheet that opens; a nested endless loop stops within a second.

**Built on 2026-12-24.** What came out of it:

- The graphics failure is half explained: the graphics card is lost to vNomen (taking it away on purpose gives the same
  message), and `egui-wgpu` 0.37 cannot go on without it. So the program still closes; the worksheet is kept, and vNomen
  can start again with it. Why the card is lost is open. Both crashes of 24 December were in a sleeping laptop (Modern
  Standby), and so was one during the checks; but it also happened twice with the laptop awake, to several windows at
  once, while other programs used the card. It did not come back with Vulkan or with DirectX 12 in five more runs. The
  crash report now has the reason the graphics library gives, so the next one tells more.
- The damaged-input test (`engine/tests/damaged.rs`) found two more errors, both fixed: a position too large for a page
  was saved as `null`, which nothing could open again, and tens of thousands of decimals crashed the program.
- Not covered: a program ended from outside, or a fault inside the graphics driver itself, runs no rescue. The last
  auto-save remains then.
- New check: `tools/crash_check.py`.

## Phase 2: the file format is frozen (M)

- **`docs/FILE-FORMAT.md`:** every field, its default, and since which version. Moved out of `CLI.md`.
- **Unknown fields and regions** as in decision 2, in files, templates and included worksheets.
- **Migrations:** one place where an older `file_version` is brought up to date, step by step. Empty for 1.0, but tested.
- **Archive of old worksheets:** those of each release go to `tests/archive/`, with the results that release gave. A test
  opens, calculates, saves and reopens each, and compares. A difference is fixed, or explained in the changelog.
- `file_version` stays 2: 1.0 adds nothing to the file.

Done when: the archive test runs in CI on Windows and Linux.

**Built on 2026-12-24.** What came out of it:

- `tests/archive/` holds 75 worksheets of the nine releases from 0.1.1 to 0.6.0, with 3981 results, each made by the
  `vnomen-cli` of that release. All open. One thing differs, as announced in 0.4.0: a comparison shows OK or NOT OK
  instead of 1 or 0.
- `docs/FILE-FORMAT.md` is compared with the program by a test: every field, and every default.
- No migration was needed yet. The place for them is `STEPS` in `engine/src/document.rs`.
- An unknown field of a run, paragraph or column is dropped when that entry is changed; the document says so.
- **At each release from now on:** `python tools/archive.py <version> <its vnomen-cli>`, and commit what it makes.

## Phase 3: CLI, JSON lines and MCP are frozen (M)

- **`--version`**, and a protocol number (`"protocol": 1`) in the answer to `commands` and in the MCP server's details.
- **Review before freezing**, since it is the last chance to change names: command and field names, exit codes, and
  `run` ignoring the worksheet's decimal places (left alone in 0.4). Each change is listed for approval first.
- **Tests that hold the interface still:** the full command list, MCP tool schemas, JSON of one example of each result,
  exit codes. They fail when something disappears or is renamed, and accept additions.
- The help text and `CLI.md` are compared with the program by a test.

Done when: those tests pass, and `CLI.md` states the promise of decision 3.

**Built on 2026-12-24.** What came out of it:

- Approved and done: `export_html` → `export_worksheet` and `--ymin` → `--y-min` (with `--ymax`, `--zmin`, `--zmax`), old
  names still working; `regions` (the number) → `region_count` and `removed` → `region_id` in replies; `run` uses the
  worksheet's own decimals; mistyped flags and parameters are errors. The exit codes stay 0, 1 and 2.
- `tests/interface/` holds a call of every command, flag, parameter and tool with its answer. Tests fail when one of them
  has no example, when an answer loses or changes something, and when the help or `CLI.md` names something that does not
  exist or leaves something out. The words of messages are free.
- A new call goes in without an answer; `VNOMEN_ADD_ANSWERS=1 cargo test -p cli --test interface` fills it in.

## Phase 4: user guide and SRS (L)

- **Function reference:** every built-in function with one line and one example. A test fails when a function is missing.
- **Gaps since 0.2:** go through the changelog version by version; each entry has a place in the guide.
- **`docs/SRS.md`** from the 0.2.0 document, with the requirements added since then, each traced to its test or check.
- A page "What 1.0 promises", linked from the README.

Done when: the function test passes and no changelog entry is without a place.

**Built on 2026-12-24.** What came out of it:

- `docs/manual/functions.md`: every built-in function with an example. A test calculates each example and compares it with
  the result printed there.
- `docs/SRS.md` keeps the numbers of the 0.2.0 document. A test checks that each requirement names an existing test or
  tool, or says that a person looked. What only a person has looked at is marked *Demonstration*: phase 5 can start there.
- The table in section 7 of the SRS has every *New* and *Changed* entry since 0.2.0 with its place; a new entry without one
  fails a test.
- Two results in the older guide were not what vNomen shows (`find` with units, and a unit of your own); corrected.
- `tools/crash_check.py` failed twice on a busy PC. Once its test crash came before the keys were typed; it now waits for
  them. Once the app crashed after a calculation was stopped, and the check had not kept the report. That did not come back
  in 33 more runs; the check now shows the report, so look there first if it does.
- A rule for 1.x that came up: with *Strict names* on, a new built-in function is an error in a worksheet that defines the
  same name. The guide says so; new functions in 1.x should get names that are unlikely in worksheets.

## Phase 5: tried by hand (M)

Never tried so far. **You** means it needs your hands or programs; each gets a short checklist.

| Check | Who |
|---|---|
| Paste Σ, Π, a matrix and a table into Word, edit, save, reopen | You |
| Install the MSI over 0.6.0, open a worksheet by double-click, uninstall | You |
| One real project of yours, from an empty page to the PDF | You |
| LibreOffice paste on a Linux desktop (Wayland) | You, if you have one; otherwise the README says it is untested |
| Every example on screen, in PDF, Word and HTML, on the hidden desktop | Claude |
| Four hours of scripted editing, saving and undoing on the hidden desktop | Claude |

What turns up is fixed here. A problem that loses work or gives a wrong number stops the release; others may wait for 1.0.1.

**Claude's part, on 2026-12-24.** What came out of it:

- **Word documents cut off formulas and plots** when a region was close below them: 0.6.0 had this too. Regions are now put
  in lines and columns by where they really can be. The examples were laid out by Word itself (without a window) and looked
  at page by page; the check is not automatic, only the arrangement has a test.
- **An undo that did nothing:** a setting changed within 1.5 s of an undo or another edit joined the step before it. Found by
  `tools/soak_check.py`, which plays edits, undos and saves for hours; four cases in `tools/undo_check.py` cover it.
- Notes in three examples touched a formula on web pages, where the math font is wider; moved. PDF and screen were right.
- **The graphics card was lost again** on the first long run, after 28.7 minutes with level memory (474 and 564 MB): in two
  windows in the same second, with the laptop awake. The NVIDIA driver gave an error that the graphics library does not
  know, and Windows logged nothing. So it comes from outside vNomen and hits every window on that driver. Forced crashes
  kept every unsaved edit. A second run compared three windows at the
  same time: Vulkan on the NVIDIA card lost it three times in 57 minutes, while DirectX 12 on the same card and Vulkan on
  the Intel chip went on. **So the cause is NVIDIA's Vulkan driver (621.14 here), and Windows now draws with DirectX 12**;
  the reference pictures are the same.
- **The long run stopped early because of the check itself.** Its script was too short, and two quick clicks on the Home
  tab folded the ribbon now and then, so that later clicks hit something else and more undos were needed than it made.
  Both are repaired.
- **The last long run passed**, with the program as it will be released: two hours instead of four, as the user chose, in
  three windows at the same time. No lost card, no crash report. In the two windows that undo everything, none of 23,804
  saves was wrong; the third made 4,175 saves. Memory grew by 1 to 2 % between the second and the last quarter (520 to 527,
  495 to 504 and 565 to 569 MB). Before it, one window had edited for four hours on DirectX 12 without a lost card, with a
  build from before the `polyroots` change.
- **`polyroots` gave `NaN`** for large coefficients or many roots (0.6.0 did too); a stop test that ended too early
  led to it. The new root finder was checked with 92 polynomials of all sizes and 400 with repeated roots.
- Checklists for the other rows: [HAND-CHECKS-1.0.md](HAND-CHECKS-1.0.md).

## Phase 6: release (S)

- Version 1.0.0, changelog, roadmap, new pictures. The backlog loses *3-D plots*, which shipped in 0.6.
- Formatting, clippy and all tests in CI; the `tools/` checks on the hidden desktop; a trial run of `release.yml`.
- **Then stop and ask.** You get a trial build; `main` and the release on GitHub change only when you say so.

**Released on 2026-12-24** as `v1.0.0`. The downloads were checked: the installer and the zip hold the same programs, all
examples run without a failed check, and the downloaded program starts. Its worksheets and results are in
`tests/archive/1.0.0`.

## Order

Work happens on a branch `v1.0`, with at least one commit per phase. Phase 1 first, because it protects work today: its
fixes could also go out early as 0.6.1. Phases 2 and 3 may change what the guide says, so phase 4 follows them.

## Not in 1.0

Units per matrix column, Excel export, more MCP tools, AppImage, an update notice and a translated interface stay in the
backlog, as candidates for 1.1.

## Risks

| Risk | What is done about it |
|---|---|
| The graphics crash cannot be reproduced | The rescue does not depend on its cause |
| Saving from the crash hook fails in turn | It writes a copy kept ready beforehand, not the live worksheet; the last auto-save remains |
| Checking for "stop" slows calculations | Checked only in loops, solvers and between regions; timed before and after |
| Old results differ in the archive test | Each difference is looked at by hand before anything is frozen |
| Freezing something that is not good yet | The review in phase 3 comes before the tests that fix it |
