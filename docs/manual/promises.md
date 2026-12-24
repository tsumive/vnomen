# What 1.0 promises

A calculation is kept for years. From version 1.0 on you can count on the following, in every 1.x.

## Your worksheets

- **They keep opening.** Every worksheet saved by any version, from the first one on, opens in every later 1.x.
- **They keep their results.** A result changes only when it was wrong, and the
  [changelog](https://github.com/tsumive/vnomen/blob/main/CHANGELOG.md) names each such change. Worksheets of every
  release, with the results that release gave, are calculated again at every change of the program.
- **Nothing in them is lost.** What a newer version wrote and this one does not know is kept when you save, and vNomen
  says so. What it cannot keep, it does not open: "needs a newer vNomen".
- **They are yours.** A `.vnomen` file is plain text, and
  [every field is described](https://github.com/tsumive/vnomen/blob/main/docs/FILE-FORMAT.md).

## What you type

No function, unit or way of writing a formula is taken away or gets another meaning before 2.0. New ones may be added.
Should a new one have a name you use yourself, your own definition goes first, as it does today. Only with
[Strict names](settings.md#names) on is that an error, as for any name in use.

## Your scripts

The commands, flags, exit codes and JSON of `vnomen-cli`, and the tools of its MCP server, stay as they are; new ones may
be added. [The details](https://github.com/tsumive/vnomen/blob/main/docs/CLI.md#what-stays-the-same).

## Your work

- **A crash does not take it.** The changes you had not saved are kept, and offered at once or at the next start.
- **A file is never half written.** Saving writes a new file first and then puts it in the place of the old one.
- **Nothing is sent anywhere.** vNomen works without the internet, and has no account and no tracking.

## What is not promised

- **How it looks:** the ribbon, the colours, the wording of messages, and the exact place of a page break may change.
- **A worksheet in an older version:** one that uses something new may need the version that brought it.
- **macOS** is a preview: it can be built from source, but nobody has tried it on a real Mac.
- **A power cut, or a program ended from outside,** leaves no time to keep anything. Switch
  [auto-save](settings.md#saving) on for that.
- **That your calculation is right.** vNomen checks units and does the arithmetic. The formulas are yours, and so is the
  check by a second pair of eyes.
