# Control protocol

The application listens on `127.0.0.1:PORT` when started with `astrot --control PORT`. It prints
`ASTROT_CONTROL port=PORT token=...` and writes the token to `$ASTROT_CONTROL_TOKEN_FILE` (default
`<cache>/astrot/control-PORT.token`: `~/.cache` or `$XDG_CACHE_HOME` on Unix, mode 0600, and
`%LOCALAPPDATA%` on Windows). The token is 256 bits from the random generator of the operating
system and is compared in constant time. A client that does not read the console of the
application reads the token from that file. The same requests drive the headless renderer
(`astrot-cli snapshot --script tour.jsonl`), where `token` may be omitted.

One JSON object per line in each direction:

```text
-> {"id": 1, "token": "<64 hex>", "method": "doc.open", "params": {"path": "m42.fit"}}
<- {"id": 1, "ok": true, "result": {"doc": 1, "window": 1}}
<- {"id": 2, "ok": false, "error": "No Image: please select an image first"}
```

## Methods

| Method                                   | Params                                                                                                                                                                                                 | Result                                                                                                       |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------ |
| `engine.commands`                        | none                                                                                                                                                                                                   | every command: name, aliases, usage, summary, origins, needs_image, params schema, `params_doc`              |
| `engine.execute`                         | `{"line": "asinh -human 20"}` or `{"command": "asinh", "params": {...}, "doc": 1}`                                                                                                                     | active doc, last log lines                                                                                   |
| `doc.open`                               | `{"path"}`                                                                                                                                                                                             | doc id, window id                                                                                            |
| `doc.save`                               | `{"path", "doc"?}`                                                                                                                                                                                     | doc id                                                                                                       |
| `doc.list`                               | none                                                                                                                                                                                                   | documents with size, revision, undo/redo depth, history                                                      |
| `doc.synthetic`                          | `{"width"?, "height"?, "channels"?, "seed"?, "title"?}`                                                                                                                                                | deterministic synthetic sky as a new document                                                                |
| `ui.inspect`                             | none                                                                                                                                                                                                   | full `UiState`, documents, rectangles of named widgets, log tail, frame number, flashes of the taskbar asked |
| `ui.set`                                 | `{"path": "display.mode", "value": "AutoStretch"}`                                                                                                                                                     | edits `UiState` by dotted path; invalid values are rejected                                                  |
| `ui.menus`                               | none                                                                                                                                                                                                   | the menu catalog with actions, toolbar and coverage                                                          |
| `ui.menu.invoke`                         | `{"path": "Process/Stretch Tools/ArcSinh Stretch"}` (or the leaf label)                                                                                                                                | opens the tool window / runs the action                                                                      |
| `ui.action`                              | `{"name": "ZoomIn"}` (OpenFile, SaveFile, SetHome, Undo, Redo, ZoomIn, ZoomOut, FitToScreen, Zoom100, ExtractChannels, CombineChannels, ShowHeader, RunScript, TileGrid, TileVertical, TileHorizontal) | runs the named action                                                                                        |
| `ui.tool.set`                            | `{"window", "key", "value"}` (`key` = a parameter key or `preview`)                                                                                                                                    | sets one parameter of an open tool window                                                                    |
| `ui.tool.apply`                          | `{"window"}`                                                                                                                                                                                           | runs the command on the tool target: one undo step                                                           |
| `ui.window.activate` / `ui.window.close` | `{"window"}`                                                                                                                                                                                           | activates or closes the window                                                                               |
| `ui.drop`                                | `{"paths": ["C:\\data\\m31"]}`                                                                                                                                                                         | drops files or folders on the window, as the system does                                                     |
| `ui.pointer`                             | `{"x", "y", "action": "click", "button"?, "dy"?, "modifiers"?}` (`action` = click, move, down, up, scroll)                                                                                             | injected into the next frame                                                                                 |
| `ui.click`                               | `{"widget": "window.3.start"}`                                                                                                                                                                         | clicks the center of a named widget rectangle (names in `ui.inspect` `widgets`)                              |
| `ui.key`                                 | `{"key": "Z", "modifiers": ["ctrl", "shift"]}`                                                                                                                                                         | injected into the next frame                                                                                 |
| `ui.text`                                | `{"text"}`                                                                                                                                                                                             | text input event                                                                                             |
| `update.show`                            | `{"release": {...}}` (a release as the GitHub API describes it)                                                                                                                                        | opens the update window for that release                                                                     |
| `ui.frames`                              | `{"n"}`                                                                                                                                                                                                | replies after n rendered frames                                                                              |
| `ui.screenshot`                          | `{"path"?}`                                                                                                                                                                                            | PNG written to `path`, or returned as `png_base64`                                                           |

Widget names reported by `ui.inspect` include `toolbar.<icon>`, `menu.<Button>`,
`toolbar.display_mode`, `toolbar.channel_view`, `toolbar.median`, `tab.<Label>`, `mdi`,
`window.<id>`, `window.<id>.title|close|maximize|shade|image|apply|reset|cancel|preview|ok`,
`window.<id>.zoom_out|zoom_in|zoom_fit|zoom_1` (the zoom bar of a preview),
`panel.left`, `panel.right`, `search.input`, `script.input`.

## Client

`python3 dev/scripts/control.py --port PORT METHOD '{json params}'`, or `--tour file.jsonl` for one
request per line.
