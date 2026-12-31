# Scripting

AstroT embeds a JavaScript engine (Boa, written in Rust) in the desktop application. Scripts are
plain `.js` files that drive the same engine commands as the UI, the CLI and the control
protocol: anything the application can do, a script can do. The Script panel runs them on a
worker thread, so the interface stays responsive and a long run can be stopped at any time.

## The Script panel

Open it with View > Script Console. The panel has two tabs, Console and API Reference, and a
toolbar:

- **Scripts**: the example scripts built into the application and the `.js` files of the scripts
  directory, ready to load; a file on disk replaces the built-in script of the same name. The
  directory is the extra scripts directory set in Settings, or a `JS-Scripts` folder next to the
  application or in the working directory. Refresh rescans it.
- **Templates**: ready-made example scripts (basic processing, curves, GHS stretch, PixelMath,
  star work and more) copied into the editor.
- **Open / Save**: load a `.js` file into the editor, or save the editor to one.
- **Run** (Ctrl+Enter) and **Stop**: execute the script on the worker thread, or cancel it.
- **Clear**: clear the output.

The API Reference tab lists every global object, widget and process class with its properties,
methods and an example, so a script can be written without leaving the application.

## Runtime

Scripts run in a standard JavaScript environment: no DOM and no Node.js. The application is
reached only through the objects below. `Console.log`, `Console.warn`, `Console.error` and
`Console.info` write to the output area, `App.log` writes to the application log, and `sleep(ms)`
pauses the script. A stopped script ends at its next call into the application.

## App

| Method                                 | Description                                                                                                           |
| -------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| `App.open(path)`                       | opens an image and returns its view                                                                                   |
| `App.run(line, view?)`                 | runs an engine command line on a view (default: the active one) or on a detached image, and returns the engine output |
| `App.commands()`                       | the names of every engine command                                                                                     |
| `App.menus()` / `App.menu(path)`       | the full menu paths, and a click on one of them                                                                       |
| `App.windows()` / `App.activeWindow()` | the open views, and the active one                                                                                    |
| `App.undo()` / `App.redo()`            | one undo/redo step on the active document                                                                             |
| `App.sleep(ms)`                        | pauses the script                                                                                                     |
| `App.version()` / `App.appName()`      | the application version and name                                                                                      |

```javascript
var view = App.open("m42.fit");
App.run("asinh -human 20", view);
view.image.save("m42.tif");
```

The command lines are the ones of [docs/commands.md](commands.md), the same the console and the
CLI accept.

`App.run` reaches the commands that have no window or class of their own, with the same options:

```javascript
// removes the lateral color of the optics, then moves blue 0.4 px outwards at the corners
App.run("rgbalign -radial -blue=0.4", view);
// a picture for the web, with brighter stars on HDR screens
App.run("export_web m42.jpg -side=2048 -hdr=2", view);
```

## Views

A view is one open image window. Its `id`, `title`, `width`, `height` and `filePath` are
read-only properties, and `image` is its [Image](#image) facade.

| Method                     | Description                                                                                                                                                                                                               |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `view.refresh()`           | repaints the window after a change                                                                                                                                                                                        |
| `view.pushUndo(label)`     | records one undo step                                                                                                                                                                                                     |
| `view.setPreviewLUT(luts)` | sets a display-only transfer curve: `luts` is `[r, g, b]`, each a table of values from 0 to 1 over the data levels (65536 entries for full precision); three tables of 256 values, `setPreviewLUT(r, g, b)`, work as well |
| `view.clearPreviewLUT()`   | removes the preview lookup table                                                                                                                                                                                          |

## Image

`view.image` is bound to an open window; `new Image()` creates a detached image that no window
shows, useful for batch work. Both expose the same members.

| Member                                                             | Description                                                                                            |
| ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------ |
| `width`, `height`, `channels`, `isValid`, `filePath`, `objectName` | read-only properties                                                                                   |
| `getPixel(x, y, channel)` / `setPixel(x, y, channel, value)`       | single-pixel access                                                                                    |
| `getStatistics()` / `medians()`                                    | per-channel statistics and medians                                                                     |
| `computeHistogram(bins)`                                           | the histogram of each channel                                                                          |
| `getHeaderValue(key)`                                              | one FITS header value                                                                                  |
| `load(path)` / `save(path, format?, bits?)`                        | reads a file into the image, or writes it; bits: 0 = 8, 1 = 16, 2 = 32 integer, 3 = 32 float (default) |
| `setBuffer(w, h, c, array)`                                        | replaces the pixels with `w * h * c` samples                                                           |
| `clone()`                                                          | an independent copy                                                                                    |
| `pushUndo(label)`                                                  | records one undo step (window-bound images)                                                            |
| `refresh()`                                                        | repaints the window (window-bound images)                                                              |

```javascript
var img = new Image();
img.load("light_001.fit");
Console.log(img.width + "x" + img.height + ", " + img.channels + " channels");
App.run("scnr -amount=0.5", img);
img.save("light_001_clean.fit");
```

## Process classes

The Process menu is also a set of 46 classes, one per process: `Curves`, `Saturation`, `SCNR`,
`GHS`, `Stretch`, `PixelMath`, `ArcsinhStretch`, `HistogramStretch`, `StarStretch`, `GraXpert`,
`StarNet`, `CosmicClarity`, `RAR`, `ABE`, `CBE`, `PCC`, `SPCC`, `BackgroundNeutralization`,
`SelectiveColor`, `ChannelCombination`, `Debayer`, `Morphology`, `PlateSolving`, `StarAnalysis`,
`BlinkComparator`, `WCSMosaic` and the rest. Each class has the properties of its dialog with
their defaults, and three methods: `name()`, `parameters()` and `executeOn(target)`, where the
target is a view or an image. `PixelMath` has `setReference(name, image)` too, which gives the
expression other images as `I1` to `I10`. The API Reference tab lists every class with its properties and a
worked example.

```javascript
var view = App.activeWindow();
var c = new Curves();
c.points = [
  [0, 0],
  [0.5, 0.6],
  [1, 1],
];
c.executeOn(view.image);
view.refresh();
```

## Tools

`Tools` is the machine-readable catalogue of the whole command registry: every command with its
summary, usage, whether it needs an image, typed parameters and defaults. It is the same
metadata the control protocol serves, so a script (or an agent writing one) can discover what
exists before running it.

| Call                                          | Description                                         |
| --------------------------------------------- | --------------------------------------------------- |
| `Tools.list()`                                | every tool name                                     |
| `Tools.info(name)`                            | summary, usage, parameters and defaults of one tool |
| `Tools.params(name)` / `Tools.defaults(name)` | just the parameters, or just the defaults           |
| `Tools.create(name)`                          | a tool object with the default values               |
| `Tools.run(name, values, view)`               | creates, sets and runs one tool in a single call    |

A tool object carries its values as plain properties and runs with `executeOn(view)`:

```javascript
var t = Tools.create("asinh");
Console.log(JSON.stringify(t.info()));
t.executeOn(App.activeWindow());
```

## Dialogs

Scripts can build their own modal windows with the widget toolkit: `Dialog`, `VerticalSizer`,
`HorizontalSizer`, `Label`, `PushButton`, `Slider`, `SpinBox`, `CheckBox`, `ComboBox` and
`ScriptHistogram`. Widgets take values as properties (or `setX(value)` calls) and report events
through handlers: `onClick`, `onValueChanged`, `onToggled`, `onIndexChanged`. `Dialog.execute()`
shows the window and returns when it closes; `Dialog.ok()` and `Dialog.cancel()` close it from a
handler.

```javascript
var dlg = new Dialog();
dlg.windowTitle = "Stretch target";
var sizer = new VerticalSizer();
var spin = new SpinBox();
spin.min = 0;
spin.max = 1;
spin.precision = 2;
spin.value = 0.25;
var ok = new PushButton("Apply");
ok.onClick = function () {
  dlg.ok();
};
sizer.add(new Label("Target median"));
sizer.add(spin);
sizer.add(ok);
dlg.setSizer(sizer);
dlg.execute();

var view = App.activeWindow();
var s = new Stretch();
s.targetMedian = spin.value;
s.executeOn(view.image);
view.refresh();
```

## Command scripts and presets

AstroT has two kinds of scripts, with distinct roles:

| Kind                         | What it holds                                   | Where it runs                                                                                                           |
| ---------------------------- | ----------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| AstroT script file (`.atsf`) | AstroT commands, one per line, `#` comments     | Script Runner, the command line of the Console panel, the console window, `astrot-cli script`, `astrot-cli < file.atsf` |
| JavaScript (`.js`)           | logic, dialogs, previews, loops over the images | the Script Console, calling the same commands through `App.run` and the process objects                                 |

An `.atsf` file is the plain, repeatable list: what a line does in the console, it does in the
file. `.ssf` files open and run as well, since they hold the same command lines. Use JavaScript
only when a workflow needs decisions, a dialog or a preview. JSON presets store the parameters of
one command and run with `astrot-cli preset`. All of them use the same command registry.

Every word of a line has to be one the command knows. An option written wrong, a value it does not
take, a switch given a value or a word too many stops the script with an error that names the word;
nothing is ignored. `astrot-cli parse "<line>"` checks a line without running it.

## Headless use

`astrot-cli` exposes the whole command registry without a window:

| Subcommand           | Purpose                                                                                                           |
| -------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `commands [--json]`  | every command, human-readable or as JSON                                                                          |
| `help <command>`     | usage and options of one command                                                                                  |
| `exec "line" ...`    | runs engine command lines in order                                                                                |
| `shell`              | the interactive command line, also opened without arguments; it reads the lines of a pipe or of a redirected file |
| `script <file>`      | runs an `.atsf` command script                                                                                    |
| `preset <file>`      | applies a JSON preset                                                                                             |
| `parse <line>`       | parses a command line without running it                                                                          |
| `info <image>`       | prints the metadata of an image                                                                                   |
| `convert <in> <out>` | converts between formats and bit depths                                                                           |
| `live`               | live stacking from the command line                                                                               |
| `render`             | renders an image to a display file                                                                                |
| `snapshot`           | drives the headless UI renderer with a JSON Lines tour                                                            |
| `data`               | checks the runtime data                                                                                           |

For driving the running desktop application (documents, tools, UI state, pointer and key events,
screenshots), see [docs/control-protocol.md](control-protocol.md).
