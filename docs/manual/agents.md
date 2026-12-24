# Scripts and AI agents

`vnomen-cli` is the vNomen engine without a window. Scripts, spreadsheets and AI assistants can use it
to calculate with units, run worksheets and export them, and they get exactly the same results as the
app.

- **Windows installer (MSI):** puts `vnomen-cli` on the PATH, so it runs from any terminal.
- **Zip or Linux download:** it sits next to `vnomen`.

## Command line

```
vnomen-cli eval "F := 12 kN; L := 5 m; M := F*L/4; M = kN*m"
M = 15 kN*m
```

| Command | What it does |
|---|---|
| `vnomen-cli eval "<statements>"` | calculate statements separated by `;` or new lines |
| `vnomen-cli run sheet.vnomen` | recalculate a worksheet (or a text file, one statement per line) |
| `vnomen-cli run sheet.vnomen --checks` | the same, and count the checks; the exit code is 1 when one is NOT OK |
| `vnomen-cli export in.vnomen out.docx` | convert to `.docx`, `.html` or `.vnomen` |
| `vnomen-cli repl` | interactive session |
| `vnomen-cli plot "sin(x)" --from 0 --to 6.28 --svg wave.svg` | plot to an SVG |
| `vnomen-cli functions` | list the built-in functions |
| `vnomen-cli --version` | the version number |

Add `--json` for machine-readable output, with one object per statement holding its value, unit, text
and any error. The exit code is 1 when a statement
fails and 2 when `vnomen-cli` is called wrongly, for example with a mistyped flag.

Scripts written for 1.0 keep working through every 1.x.

- Results have the worksheet's own decimal places and units; `--decimals N` and `--units SYSTEM` change them for one run.
- `--timeout SECONDS` stops a calculation that takes too long; with `serve`, each request.

## AI assistants (MCP)

`vnomen-cli serve --mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server. An AI
assistant that supports MCP can then use vNomen as a tool:
- calculate with units;
- define values;
- build and read a worksheet;
- add plots and tables;
- save the worksheet and export it.

**Claude Code** (one command; with the zip, give the full path to `vnomen-cli.exe`):

```
claude mcp add vnomen -- vnomen-cli serve --mcp
```

**Claude Desktop**: in `claude_desktop_config.json` (Settings → Developer → Edit config):

```json
{ "mcpServers": { "vnomen": { "command": "vnomen-cli", "args": ["serve", "--mcp"] } } }
```

| Tool | What it does |
|---|---|
| `calculate` | evaluate statements, as `eval` does |
| `define` | add definitions to the session |
| `worksheet` | the regions of the session's worksheet, each with its result |
| `update_region`, `remove_region` | change the worksheet |
| `add_plot`, `add_table` | add a plot or a table |
| `load_worksheet`, `save_worksheet` | open or save a `.vnomen` file |
| `export_worksheet` | write the worksheet as a web page or a Word document |
| `reset` | start over |

A worksheet an assistant saves opens in the app like any other. This is a good way to have an
assistant draft a calculation that you then check and finish on the page.

## Programs (JSON lines)

`vnomen-cli serve --stdio` reads one JSON request per line and answers one JSON line each, for
programs in any language:

```
{"id": 1, "cmd": "eval", "expr": "F := 12 kN; F*2 = kN"}
{"id": 1, "ok": true, "results": [ … ], "result": "24 kN"}
```

A request with a mistyped parameter gets an error that names it. `{"cmd": "commands"}` lists all commands.

The full protocol, worksheet file format and examples are in
[docs/CLI.md](https://github.com/tsumive/vnomen/blob/main/docs/CLI.md).
