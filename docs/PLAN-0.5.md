# vNomen 0.5.1 build plan: polish, motion and macOS preview

Drafted 2026-12-23 from the v0.5.0 section of [ROADMAP.md](ROADMAP.md) and the source at 15aff67
(0.4.0). Goal: the features of 0.4 work without surprises, and vNomen starts on a Mac.

Sizes are relative: **S** small, **M** medium, **L** large.

No new features on Windows and Linux, and no change to the worksheet format. **Changed on
2026-12-23:** animation, planned for 0.6, joins it. The release is v0.5.1; v0.5.0 is skipped.

## Decisions

| # | Question | Decision |
|---|---|---|
| 1 | Is vNomen code-signed? | No, on no system. Confirmed 2026-12-23. |
| 2 | What is v0.5? | Polish, edge cases and the macOS build. AppImage and the update notice went to the backlog. Confirmed 2026-12-23. |
| 3 | How is macOS released without a Mac to test on? | As a **preview**, named so in the file name, release notes and README: "tested only on GitHub's macOS machines". Confirmed 2026-12-23. |
| 4 | Which Macs? | Proposed: Apple silicon and Intel in one file. The oldest macOS version is set in phase 3, from what Rust and the graphics library need. |

Unsigned has one technical exception: Apple silicon refuses to run a program with no signature at all. The
build therefore gets an "ad-hoc" signature, which is free and needs no account or certificate. macOS still
warns the first time, and the user allows vNomen in System Settings → Privacy & Security → Open Anyway.

## Testing without a Mac

**Changed on 2026-12-23: macOS is no longer checked on every push**, because GitHub often had no free Mac and the
run then failed. The checks below moved to `.github/workflows/macos.yml`, which runs only when started by hand.
The last commit that passed on macOS is ddcf42e. "CI" in the macOS phases below means that workflow.

GitHub's macOS machines are real macOS, and free for a public repository. They cover a good part, but not
all of it.

| CI can check | Only a person with a Mac can check |
|---|---|
| It compiles, clippy, every test | How typing, scrolling and zooming feel |
| `vnomen-cli` calculates the RC examples | The first-start warning, as a user sees it |
| The clipboard holds HTML, text and regions | Whether Word and Pages paste them as equations |
| Screenshots, with the app's own `VNOMEN_SCREENSHOT` mode, looked at by eye | Sharpness on a Retina screen, several screens |
| Opening a file through macOS (`open -a`), and Quit with unsaved changes | Option-key characters on different keyboards |

Two of these may not work in CI: the app window needs graphics support on the machine, and sending Quit
from a script may need a permission. Phase 3 finds out. What cannot be automated moves to the right column
and is listed in the release notes as untested.

## Phase 0: groundwork (S)

- [x] **One place for the settings folder.** `files.rs` and `crash.rs` each work it out. Merge them, with
      `~/Library/Application Support/vNomen` on macOS (today it would be `~/.config`).
- [x] **Crash reports label local time as UTC** (`install_hook` in `crash.rs`). Drop the "UTC".

## Phase 1: edge cases (M)

Found on 2026-12-23 by reading the source and trying odd inputs in `vnomen-cli`.

Can lose work, so first:

- [x] **A second untitled worksheet overwrites the auto-saved copy of the first.** `autosave_path` in
      `files.rs` is chosen once per session and never cleared. After New, Open or Save, choose a new one.
- [x] **Changes made elsewhere are overwritten without a word.** Save and auto-save do not look whether the
      file changed on disk since it was opened: a second vNomen window, a synced folder, or an AI assistant
      through `vnomen-cli`. Ask before Save, and let auto-save stop and say why.

Misleading:

- [x] **A check can read `1 ≤ 1` and NOT OK.** The value is 1.0000001, rounded for display. The verdict is
      right, but it looks like an error: a note below shows both sides with the digits that differ.
- [x] `tan(90 deg)` gives 1.63·10¹⁶ where it has no value. Make it an error, as `1/0` is.
- [x] A worksheet dropped on the window is ignored, because only pictures are accepted. Open it.
- [x] "matrices are not supported by '→' yet" still exists in the source although 0.3 added them. Find what
      triggers it, and say what does work.

Then look for more, in a fixed list so it ends: an empty worksheet and one with 1,000 regions in every
export; read-only files and folders, a full disk, a missing network drive; names with spaces, Thai and
accents in paths; undo and redo after every kind of edit; a table or plot with no data; very long formulas;
display scales from 100 % to 200 %; light and dark. Add what turns up to this list, with a test for each fix.

What the sweep found, all fixed (`tools/undo_check.py`, `tools/shot_check.py` and unit tests cover them, except
where noted):

- [x] Undo: a new text region took two steps and left an empty one behind; room made for a new region, the first
      typing in a new worksheet, and changes of decimals and units could not be undone; a click on the empty page
      cleared Redo.
- [x] A recent file on a server that does not answer stopped the window for 21 s at a time.
- [x] Linux and macOS: Save replaced a read-only file. A failed write could leave a `.tmp~` file.
- [x] Save as PDF cut wide regions without a word, and printed the hint of an empty plot (checked by eye).
- [x] At 640 × 420, the smallest window: tabs, File commands, settings and the Save PDF button out of reach.

Known limits: a region wider than the sheet is cut (there is a warning now); opening or saving a file on a
server that does not answer still waits for it. A really full disk was not tried.

Done when: every item above is fixed with a test, or listed as a known limit.

## Phase 2: polish (M)

- [x] Take screenshots of every ribbon tab, window and dialog, light and dark, and list what is uneven: spacing,
      wording, icons, colours, cut-off text.
- [x] Error messages: each says what is wrong and what to do about it.
- [x] Keyboard: every dialog closes with Esc, accepts with Enter, and blocks the page behind it.
- [x] Every command has a tooltip, and its shortcut where it has one.
- [x] Show you the list before fixing, so that you choose what matters.

Done when: the items you chose are fixed and the screenshot check covers them.

## Phase 3: macOS compiles and starts (M)

The first real answer, so it comes before any Mac-specific feature.

- [x] macOS in the `check` job of `ci.yml`: clippy and all tests.
- [x] Fix what does not compile or fails.
- [x] Start the app on the CI machine, take screenshots of the start page and both RC examples, and keep them
      as downloads of the run. Look at them: fonts, math, plots, ribbon.
- [x] Find out whether `open` and a scripted Quit work there.

Done when: CI is green on macOS and the screenshots look like those from Windows.

If the window cannot start in CI, there is no preview: a program whose window nobody has ever seen should not
be released.

## Phase 4: behaving like a Mac program (L)

- [x] **Cmd+Q must not lose work.** The Quit menu that winit adds ends the program directly, while the
      "save changes?" question listens only for the window closing (`handle_close` in `files.rs`).
- [x] **Opening a `.vnomen` file from Finder.** macOS sends it as an event, not as an argument, and winit does
      not pass it on. An open worksheet with changes must ask first.
- [x] **Delete key.** The Mac's Delete key is Backspace to egui, so it does not delete selected regions
      (`main.rs` listens for `Key::Delete` only).
- [x] **Labels:** Cmd (the interface fonts have no ⌘) instead of Ctrl in menus, tooltips, the shortcut list and the status bar. The shortcuts
      themselves already use ⌘.
- [ ] F1, F3 and F9 need the fn key on most Macs. All three commands must also be on the ribbon.
- [ ] Texts that name Windows, such as the display scale and the auto-save folder.

The first two are the riskiest part of 0.5. winit 0.30.13's documentation says to install our own app
delegate, but its source already installs one and panics when it finds another. The way around it: add the
two missing methods to winit's own delegate class at run time, through `objc2`. Try this first, in a
small test.

Done when: in CI, a file opened through macOS appears in the app, and Quit with unsaved changes leaves the
program running with the question on screen.

## Phase 5: macOS clipboard (S)

- [ ] The code for "not Windows" already puts HTML with equations, plain text and the regions on the clipboard
      through `arboard`, which supports macOS. Extend the Linux clipboard test to macOS.
- [ ] Check picture copy and paste, and files copied in Finder.

Done when: the test passes in CI. Pasting into Word for Mac stays marked as untested.

## Phase 6: the macOS download (M)

- [ ] `packaging/macos/`: `Info.plist` with the `.vnomen` file type, the icon as `.icns` from
      `assets/icon.png`, and `build-dmg.sh`.
- [ ] Build for Apple silicon and Intel, join them with `lipo`, sign ad hoc, and pack `vNomen.app` with the
      examples and `vnomen-cli` as `vnomen-0.5.1-macos-universal-preview.dmg`.
- [ ] A `macos` job in `release.yml`, and a check like the Fedora one: open the finished `.dmg` on a clean
      machine, run the CLI on the RC examples (`η_max`), start the app. On both processor types.

Done when: a hand-started run of `release.yml` gives a `.dmg` that passes the check.

## Phase 2b: motion (L)

- [x] The items under "Motion" in [ROADMAP.md](ROADMAP.md), except growing table rows.
- [x] `tools/motion_check.py`: every kind of motion half-way, at its end and without motion; a window left alone
      stops drawing. The checks that open windows run on a hidden desktop now (`tools/hidden.py`).

Done when: the checks pass and you have tried it by hand.

## Phase 7: docs and release (S)

- [ ] README: installing on a Mac, the first-start warning step by step, and what is untested.
- [x] macOS in the bug form (`bug.yml`), in "Report a problem" (`about.rs`) and its test.
- [x] Run `tools/third_party.py` again if dependencies changed.
- [x] User guide, release notes, CHANGELOG and roadmap boxes.
- [x] The local screenshot check, because phases 1, 2 and 4 touch shared code.
- [x] Release as usual: CI green on the pushed branch, fast-forward `main`, tag `v0.5.1`.

Released without phases 5 and 6: macOS has no download yet and is built from source.

"Preview" comes off when someone has worked through the right-hand column of the testing table on a real Mac.

## Working order

Branch `v0.5` from 15aff67, at least one commit per phase, in the order above.

- Phase 3 starts early, next to phase 1: whether the window opens on GitHub's Macs decides if there is a macOS
  preview at all.
- If it does not, 0.5.1 is released with phases 0, 1 and 2, and macOS moves on.
- Phase 5 can go before 4.

Code for macOS cannot be compiled fully on this Windows PC, so every macOS fix is a push and a CI run. Small
commits keep that quick.

After each phase: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`.

## Not in 0.5

Code signing, notarization, the Mac App Store, Homebrew, AppImage, Flatpak and the update notice.
