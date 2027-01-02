// -----------------------------------------------------------------------------
// This file is part of AstroT, a Professional Astrophotography Processing Suite.
// Copyright (C) 2026 Fabio Tempera (Ft2801)
//
// AstroT is free software: you can redistribute it and/or modify it under the
// terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version.
//
// AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
// WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
// A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with
// AstroT.  If not, see <https://www.gnu.org/licenses/>.
//
// -----------------------------------------------------------------------------
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::collections::{BTreeMap, HashMap, HashSet};

use astrot_stretch::display::{ChannelView, DisplayMode, DisplayOptions};
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};
use serde_json::Value;

use crate::assets::Icons;
use crate::menus::{self, Action, MenuItem, UiAction};
use crate::session::{LogLevel, Session};
use crate::splash::Splash;
use crate::state::{BrowserMode, LeftTab, RightTab, UiState, WindowKind};
use crate::theme::PALETTE;
use crate::widgets;

/// A histogram per channel, shared with the dialogs that draw it.
pub(crate) type Histogram = std::sync::Arc<Vec<Vec<f32>>>;

/// The value of a header card as the header table shows it.
/// The steps above the current state, oldest first: one for every state that can be undone. The
/// command log of the document also keeps the line that created the view and the steps that fell
/// out of the undo budget, which no click can reach.
pub(crate) fn applied_steps(doc: &crate::session::Document) -> Vec<String> {
    let steps = doc.undo.len();
    match doc.history.len().checked_sub(steps) {
        Some(skip) => doc.history[skip..].to_vec(),
        None => doc.undo.iter().map(|s| s.label.clone()).collect(),
    }
}

fn t_step(text: &'static str, step: usize) -> String {
    crate::l10n::t(text).replace("%1", &step.to_string())
}

/// The name of the first state Undo reaches: the image as it was opened, or a later one when the
/// oldest steps have left the history.
fn first_state(doc: &crate::session::Document) -> String {
    match doc.dropped {
        0 => crate::l10n::t("[Initial State]").to_string(),
        n => crate::l10n::t("[State after step %1]").replace("%1", &n.to_string()),
    }
}

/// The states of an image that Undo and Redo reach, with the names the history gives them.
pub(crate) fn state_names(doc: &crate::session::Document) -> Vec<(usize, String)> {
    let mut out = vec![(doc.dropped, first_state(doc))];
    let undone = doc.redo.iter().rev().map(|s| s.entry.clone().unwrap_or_else(|| s.label.clone()));
    for entry in applied_steps(doc).into_iter().chain(undone) {
        out.push((doc.dropped + out.len(), format!("{}. {}", out.len(), history_label(&entry).0)));
    }
    out
}

/// The seconds a task lasts before its end flashes the taskbar entry of a window in the background.
const ATTENTION_AFTER: f64 = 10.0;

/// The space between the icons at the foot of the two sidebars.
const BOTTOM_ICON_GAP: f32 = 10.0;

/// The history `entries` of the image `title` as a script of the Script Console: each step runs
/// its tool with the same settings on the active image; a step that is not a tool with its
/// settings stays as a comment.
pub(crate) fn history_script(title: &str, entries: &[String]) -> String {
    let mut out =
        format!("// The history of {title}, saved by AstroT.\n// Open it in the Script Console and run it on the image to process.\n");
    out.push_str("var view = App.activeWindow();\nif (!view) {\n  Console.error('Open an image first.');\n} else {\n");
    for entry in entries {
        match crate::bundles::step_of_history(entry) {
            Some(step) => {
                let params = if step.params.is_null() { "{}".to_string() } else { step.params.to_string() };
                let name = serde_json::to_string(&step.command).unwrap_or_default();
                out.push_str(&format!("  Tools.run({name}, {params}, view);\n"));
            }
            None => out.push_str(&format!("  // {}\n", entry.replace('\n', " "))),
        }
    }
    out.push_str("  view.refresh();\n}\n");
    out
}

/// The row of a history entry: the name of the tool in the language of the interface, and its
/// settings one per line for the tooltip. The entry itself keeps the command and its parameters,
/// which the function bundles run again.
pub(crate) fn history_label(entry: &str) -> (String, Option<String>) {
    let (command, rest) = entry.split_once(' ').unwrap_or((entry, ""));
    let is_command = !command.is_empty() && command.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if is_command
        && rest.trim_start().starts_with('{')
        && let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(rest)
    {
        let lines: Vec<String> = map
            .iter()
            .filter(|(_, v)| !v.is_null() && v.as_str() != Some(""))
            .map(|(k, v)| format!("{}: {}", k.replace('_', " "), history_value(v)))
            .collect();
        return match command_name(command) {
            Some(name) => (name, Some(std::iter::once(command.to_string()).chain(lines).collect::<Vec<_>>().join("\n"))),
            None => (command.to_string(), (!lines.is_empty()).then(|| lines.join("\n"))),
        };
    }
    if is_command
        && rest.is_empty()
        && let Some(name) = command_name(command)
    {
        return (name, Some(command.to_string()));
    }
    (crate::l10n::t(entry).to_string(), None)
}

/// The name of a command in the language of the interface: the title of its window, else the
/// menu entry that runs it, else the start of its description (a command typed in the console
/// or run by a script has no window of its own).
fn command_name(command: &str) -> Option<String> {
    let title = crate::dialogs::tool_title(command);
    if title != command {
        return Some(crate::l10n::t(&title).to_string());
    }
    let menu = crate::menus::MENU
        .iter()
        .find(|m| matches!(m.action, crate::menus::Action::Tool(c) | crate::menus::Action::Run(c) if c == command));
    if let Some(m) = menu {
        let leaf = crate::menus::leaf(m.path);
        return Some(crate::l10n::t(leaf).trim_end_matches("...").trim_end_matches('\u{2026}').to_string());
    }
    // descriptions that are not a name: the command line, or another command
    let fixed = match command {
        "fmedian" => Some("Median Filter"),
        "convo" => Some("Convolution"),
        "larsen" => Some("Larson-Sekanina"),
        "classical_denoise" => Some("Classical Denoise"),
        "find_cosme_cfa" => Some("Cosmetic Correction"),
        "extract" => Some("Wavelet Layers"),
        "find_hot" => Some("Hot and Cold Pixel List"),
        _ => None,
    };
    if let Some(name) = fixed {
        return Some(crate::l10n::t(name).to_string());
    }
    let summary = command_summaries().get(command)?;
    let text = crate::l10n::t(summary);
    // the first clause: before a bracket, a colon or a semicolon
    let cut = [" (", ": ", "; ", " : "].iter().filter_map(|sep| text.find(sep)).min().unwrap_or(text.len());
    let name = text[..cut].trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The description of every command of the engine, by name and alias.
fn command_summaries() -> &'static std::collections::HashMap<String, &'static str> {
    static MAP: std::sync::OnceLock<std::collections::HashMap<String, &'static str>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let mut out = std::collections::HashMap::new();
        for c in astrot_engine::Engine::new().commands() {
            out.insert(c.name.to_string(), c.summary);
            for a in c.aliases {
                out.entry((*a).to_string()).or_insert(c.summary);
            }
        }
        out
    })
}

/// `template` with the path in the place of `%1`; a line that does not fit keeps the end of the
/// path, the part that tells one folder from another.
fn folder_line(template: &str, path: &str, fits: impl Fn(&str) -> bool) -> String {
    let full = template.replace("%1", path);
    if fits(&full) {
        return full;
    }
    let cuts: Vec<usize> = path.char_indices().map(|(i, _)| i).collect();
    let line = |i: usize| template.replace("%1", &format!("\u{2026}{}", &path[i..]));
    let at = cuts.partition_point(|&i| !fits(&line(i)));
    line(cuts.get(at).copied().unwrap_or(path.len()))
}

/// One setting of a history entry as a person reads it.
fn history_value(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Bool(b) => crate::l10n::t(if *b { "On" } else { "Off" }).to_string(),
        serde_json::Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), |x| format!("{}", (x * 1e4).round() / 1e4)),
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(items) => items.iter().map(history_value).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

fn card_value(value: &astrot_core::CardValue) -> String {
    match value {
        astrot_core::CardValue::None => String::new(),
        astrot_core::CardValue::Logical(b) => {
            if *b {
                "T".into()
            } else {
                "F".into()
            }
        }
        astrot_core::CardValue::Int(i) => i.to_string(),
        astrot_core::CardValue::Real(r) => format!("{r}"),
        astrot_core::CardValue::Str(s) => format!("'{s}'"),
    }
}

/// The working copy of a Correction Brush window and its own undo and redo stacks.
pub(crate) struct BrushWork {
    pub(crate) image: astrot_core::Image,
    pub(crate) undo: Vec<astrot_core::Image>,
    pub(crate) redo: Vec<astrot_core::Image>,
    /// Bumped at every change, for the texture of the canvas.
    pub(crate) version: u64,
}

/// A text button at the right end of the toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolbarItem {
    /// A menu of the catalogue (Stacking, Process, Mask, View).
    Menu(&'static str),
    /// The Settings window.
    Settings,
}

impl ToolbarItem {
    /// The untranslated label.
    fn key(self) -> &'static str {
        match self {
            Self::Menu(l) => l,
            Self::Settings => "Settings",
        }
    }
}

/// A shape of the Annotation Tool, in image pixels: a circle (centre, rim), a rectangle, an
/// arrow or a text label (1 to 4), with its colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AnnotShape {
    pub(crate) kind: u8,
    pub(crate) a: [f32; 2],
    pub(crate) b: [f32; 2],
    pub(crate) color: [u8; 3],
    pub(crate) text: String,
}

/// The data of a result window (Astrometric Distortion), computed on a worker thread: the key of
/// the shown outcome, the outcome (its data or the error), and the computation in flight.
#[derive(Default)]
pub(crate) struct Analysis {
    pub(crate) key: String,
    pub(crate) value: Option<Result<std::sync::Arc<serde_json::Value>, String>>,
    pub(crate) pending: Option<(String, std::sync::mpsc::Receiver<Result<serde_json::Value, String>>)>,
    /// The pictures of the outcome, each with the key it was made for.
    pub(crate) textures: HashMap<String, (String, egui::TextureHandle)>,
}

impl std::fmt::Debug for Analysis {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Analysis").field("key", &self.key).finish_non_exhaustive()
    }
}

/// The clipping line of one stretch window: the key of the shown value, the value, and the
/// computation in flight.
#[derive(Default)]
pub(crate) struct ClipStats {
    pub(crate) key: String,
    pub(crate) value: Option<(f64, f64)>,
    pub(crate) pending: Option<(String, SesameReply)>,
    /// The shares measured on the proxy of the frame for these values: what the line shows while
    /// a slider moves and the whole frame is still being counted.
    pub(crate) estimate: Option<(String, Option<(f64, f64)>)>,
}

/// The answer of a name lookup on its worker: the coordinates, or nothing.
pub(crate) type SesameReply = std::sync::mpsc::Receiver<Option<(f64, f64)>>;

/// A crop being drawn: the image window, the handle (0 a new box, 1..8 the corners and the
/// edges, 9 the move), the pointer where it started and where it is, in the pixels shown.
pub(crate) type CropDrag = (u64, u8, (f64, f64), (f64, f64));

impl std::fmt::Debug for ClipStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipStats").field("key", &self.key).field("value", &self.value).finish_non_exhaustive()
    }
}

/// The shapes the user drew on one image, with the ones Undo took away.
#[derive(Clone, Debug, Default)]
pub(crate) struct AnnotLayer {
    pub(crate) shapes: Vec<AnnotShape>,
    pub(crate) redo: Vec<AnnotShape>,
}

/// The shapes the user drew as items to burn: a circle (centre and rim), a rectangle as four
/// lines, an arrow and a text, anchored by their fraction of the frame from the top.
pub(crate) fn annot_items(layer: &AnnotLayer, w: usize, h: usize) -> Vec<astrot_ops::annot::Item> {
    use astrot_ops::annot::{Anchor, Item, Shape};
    let (wf, hf) = (w.max(1) as f64, h.max(1) as f64);
    let short = wf.min(hf);
    let at = |p: [f32; 2]| Anchor::relative(f64::from(p[0]) / wf, f64::from(p[1]) / hf);
    let mut items = Vec::new();
    for s in &layer.shapes {
        let color = [s.color[0], s.color[1], s.color[2], 255];
        let mut push = |anchor: Anchor, shape: Shape, size: f64| {
            let mut item = Item::new(anchor, shape).with_color(color);
            item.size = size;
            // the outlines are dashed, as on the screen; the arrows are not
            item.dashed = matches!(item.shape, Shape::Circle { .. } | Shape::Line(_));
            items.push(item);
        };
        match s.kind {
            1 => {
                let r = f64::from((s.b[0] - s.a[0]).hypot(s.b[1] - s.a[1])) / short;
                push(at(s.a), Shape::Circle { radius_arcsec: None, radius_fraction: r }, 0.02);
            }
            2 => {
                let (x0, x1) = (s.a[0].min(s.b[0]), s.a[0].max(s.b[0]));
                let (y0, y1) = (s.a[1].min(s.b[1]), s.a[1].max(s.b[1]));
                for (from, to) in [([x0, y0], [x1, y0]), ([x1, y0], [x1, y1]), ([x1, y1], [x0, y1]), ([x0, y1], [x0, y0])] {
                    push(at(from), Shape::Line(at(to)), 0.02);
                }
            }
            3 => push(at(s.a), Shape::Arrow(at(s.b)), 0.02),
            4 if !s.text.is_empty() => push(at(s.a), Shape::Text(s.text.clone()), 16.0 / short),
            _ => {}
        }
    }
    items
}

/// The "Text Label" prompt of the Text tool.
#[derive(Clone, Debug)]
pub(crate) struct TextPrompt {
    pub(crate) doc: u64,
    pub(crate) at: [f32; 2],
    pub(crate) text: String,
    pub(crate) color: [u8; 3],
}

/// An object name resolving on a worker thread: its coordinates or the error, and the guard that
/// ends the search when nobody waits for it any more.
pub(crate) type Lookup = (std::sync::mpsc::Receiver<Result<(f64, f64), String>>, astrot_net::Awaited);

/// The menu of the tools, whose entries can be favourites, and the room of their star.
const TOOLS: &str = "Process";
const STAR: f32 = 20.0;

/// What follows the answer of a file dialog: the paths picked, none when it was cancelled.
pub(crate) type FileAnswer = Box<dyn FnOnce(&mut AstroTApp, Vec<String>)>;

/// A tool command running on a worker thread with the engine of the session.
pub(crate) struct ToolJob {
    pub(crate) rx: std::sync::mpsc::Receiver<(astrot_engine::Engine, astrot_core::Result<astrot_engine::Outcome>)>,
    pub(crate) job: crate::session::ApplyJob,
    pub(crate) window: u64,
    pub(crate) command: String,
    pub(crate) title: String,
    pub(crate) values: Value,
    pub(crate) preview: bool,
    pub(crate) next_ghs: Option<Value>,
    pub(crate) started: f64,
    /// The window was closed before the end.
    pub(crate) closed: bool,
}

impl Pending {
    /// The view actions that do not need the engine, which run while a tool is on the worker
    /// thread.
    pub(crate) fn runs_during_job(&self) -> bool {
        matches!(
            self,
            Pending::Ui(
                UiAction::ZoomIn
                    | UiAction::ZoomOut
                    | UiAction::FitToScreen
                    | UiAction::Zoom100
                    | UiAction::TileGrid
                    | UiAction::TileVertical
                    | UiAction::TileHorizontal
                    | UiAction::Help
                    | UiAction::About
            ) | Pending::CloseWindow(_)
        )
    }

    /// What is refused while a tool is on the worker thread, instead of waiting for its end: a
    /// step back in the history would then take away what the tool has just made, and Apply
    /// pressed again would run it twice.
    fn refused_during_job(&self) -> bool {
        matches!(
            self,
            Pending::Ui(UiAction::Undo | UiAction::Redo)
                | Pending::JumpHistory { .. }
                | Pending::RedoHistory { .. }
                | Pending::EditStep { .. }
                | Pending::RemoveStep { .. }
                | Pending::RestoreSteps { .. }
                | Pending::ApplyTool(_)
                | Pending::ResetTool(_)
        )
    }
}

impl std::fmt::Debug for ToolJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolJob").field("command", &self.command).field("window", &self.window).finish()
    }
}

/// An image to show from a sequence window ([`AstroTApp::show_result`]).
#[derive(Clone, Debug, PartialEq)]
pub struct ShownResult {
    /// The window that asks.
    pub window: u64,
    pub path: String,
    /// A planet keeps the linear display.
    pub planet: bool,
    /// The file was just written again: the image open from it is an old one.
    pub rewritten: bool,
}

/// Work queued while drawing and executed after the frame's widgets (no borrow conflicts, and a
/// single place where interface events turn into commands).
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    Ui(UiAction),
    Menu(&'static MenuItem),
    OpenTool(String),
    Run(String),
    ApplyTool(u64),
    ResetTool(u64),
    CloseWindow(u64),
    ExecLine(String),
    OpenPath(String),
    /// The stack of a planet, shown as it is: the automatic stretch would burn the disc.
    OpenPlanet(String),
    /// An image a sequence window was asked to show: in front, the window reduced to its title bar.
    ShowResult(ShownResult),
    /// Save the document at the path; the optional sample format comes from the
    /// the reference Save Options dialog (`None` = engine default from the settings).
    SavePath(u64, String, Option<astrot_core::SampleFormat>, bool),
    SetHome(String),
    RunScriptFile(String),
    CombineRun(u64),
    /// A step of the Narrowband Extraction window: `nb_spectra`, `nb_calibrate` or `nb_extract`.
    NbExtract {
        window: u64,
        step: &'static str,
    },
    /// The browser of the scripts hands a script to the Script Runner.
    OpenScriptInRunner {
        browser: u64,
        path: String,
    },
    /// The reference MaskGenerationDialog: its "Generate Preview" builds the mask at the small
    /// canvas resolution and shows the LivePreview window for it.
    GenMaskPreview(u64),
    /// The reference createMaskAction: once the mask dialog has closed, the "Save Mask" input asks for a
    /// name; a non-empty name joins the registry (MaskManager::addMask).
    SaveMaskName {
        doc: u64,
        name: String,
    },
    /// Restore the image of `doc` to the state `steps` undo operations earlier (the reference History
    /// panel: clicking an entry returns the image to that point of its pipeline).
    /// The history of an image: open a step (from 1) with its settings, take one out, put back the
    /// steps the last change replaced.
    EditStep {
        doc: u64,
        step: usize,
    },
    RemoveStep {
        doc: u64,
        step: usize,
    },
    RestoreSteps {
        doc: u64,
    },
    /// A state of the history (0 is the initial one) as a new image.
    CopyStep {
        doc: u64,
        row: usize,
    },
    JumpHistory {
        doc: u64,
        steps: usize,
    },
    /// Restore the image of `doc` to the state `steps` redo operations later (the reference History
    /// panel: clicking a redoable entry below the current state).
    RedoHistory {
        doc: u64,
        steps: usize,
    },
    /// The file row of a tool window asks for a file on disk: open the browser in pick mode.
    PickToolFile {
        window: u64,
        key: String,
    },
    /// The browser of a pick row returned a file: write it into the row and close the browser.
    ToolFilePicked {
        browser: u64,
        window: u64,
        key: String,
        path: String,
    },
    /// Remove every line of the console log (the reference console "Clear" in the command console).
    ClearConsole,
    /// The Settings window OK: apply the edited draft to the app, the engine and the settings
    /// file, then close the window.
    ApplySettings {
        id: u64,
        draft: Box<crate::settings::AppSettings>,
    },
}

/// Cached display texture of one image window.
pub(crate) struct ViewTex {
    pub key: String,
    pub tex: egui::TextureHandle,
    /// Source image size (full resolution).
    pub image_size: [usize; 2],
    /// The parts of the frame an image window draws, `tex` being the whole of it.
    pub layers: Option<crate::docview::Layers>,
}

/// Star measurements returned by `findstar`, used by the image-window and Snapshot overlays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StarOverlay {
    pub x: f64,
    pub y: f64,
    pub fwhmx: f64,
    pub fwhmy: f64,
    pub angle_deg: f64,
    pub saturated: bool,
}

/// Four corner FWHM values returned by `tilt`, plus the centre measurement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TiltOverlay {
    pub quadrants: [f32; 4],
    pub centre_fwhm: f32,
}

/// The reference: session (documents + engine) and interface state.
pub struct AstroTApp {
    /// The folder of the last calibration or registration and its working folder, where the next
    /// step finds the frames.
    pub(crate) step_dir: Option<(String, String)>,
    /// The masters being looked for beside the lights of a Calibration window.
    pub(crate) masters_search: Option<crate::masters::Search>,
    pub session: Session,
    pub state: UiState,
    pub(crate) icons: Option<Icons>,
    /// The file dialogs of the system (the application window) instead of the in-app browser
    /// (the headless renderer and the tests, which have no desktop to show a dialog on).
    pub native_dialogs: bool,
    /// The file dialog of macOS still open, and what follows its answer.
    pub(crate) file_sheet: Option<(crate::filedlg::Waiting, FileAnswer)>,
    /// The browser of AstroT shown in place of a dialog the system does not have: its window, what
    /// was asked and who waits for the answer.
    pub(crate) file_browser: Option<(u64, crate::filedlg::Spec, FileAnswer)>,
    /// Images read in the background and shown one at a time (the reference's image load queue).
    pub loader: crate::loader::Loader,
    /// The vector logo of the empty workspace, rendered for one size in physical pixels.
    pub(crate) logo_ui: Option<(u32, egui::TextureHandle)>,
    pub(crate) textures: HashMap<u64, ViewTex>,
    pub(crate) pending: Vec<Pending>,
    /// Seconds since start (from egui input time).
    pub time: f64,
    /// Last seen `session.log_bump`; a new log line with the "Auto-open console on log"
    /// preference on opens the console temporarily (`SidebarWidget` auto-open).
    log_seen_bump: u64,
    /// Width animations of the sidebar content areas (`m_widthAnim`, 250 ms OutQuad).
    left_anim: crate::anim::Tween,
    right_anim: crate::anim::Tween,
    /// Panel drawn while a sidebar slides (the last one opened, kept during the collapse).
    left_shown: LeftTab,
    right_shown: RightTab,
    /// Width at the press of a sidebar resize handle, while it is dragged.
    left_drag: Option<f32>,
    right_drag: Option<f32>,
    /// Screen areas of the left sidebar in the last frame (`SidebarWidget::isInteracting`).
    left_strip_rect: Rect,
    left_panel_rect: Rect,
    /// Number of collapsed image views in the last frame (the Previews list).
    collapsed_views: usize,
    /// The Search page takes the keyboard focus when its tab opens it (`m_searchBox->setFocus`).
    search_focus: bool,
    /// The selected header cards (indices into the cards of `header_doc`).
    header_selected: std::collections::BTreeSet<usize>,
    header_doc: Option<u64>,
    /// Windows the user resized by hand: they keep their size instead of following the content.
    pub(crate) user_sized: std::collections::HashSet<u64>,
    /// The size the content of a window asked for beyond the window (see `fit_to_content`).
    pub(crate) content_need: std::collections::HashMap<u64, [f32; 2]>,
    /// The width the sliders of each window lacked in its last frame (`qt::slider_deficit`).
    pub(crate) slider_lack: std::collections::HashMap<u64, f32>,
    /// Content fitting passes done per window (see `fit_to_content`).
    pub(crate) fit_passes: HashMap<u64, u8>,
    /// During a resize by hand: the last size at which the content of the window fitted, and the
    /// smallest size the drag may reach (see `learn_min_size`).
    pub(crate) fit_dims: HashMap<u64, [f32; 2]>,
    /// The size of each image as its window last drew it.
    pub(crate) shown_dims: HashMap<u64, [usize; 2]>,
    pub(crate) min_dims: HashMap<u64, [f32; 2]>,
    /// The strip drag in progress: what it does and the window it started from.
    pub(crate) strip_drag: Option<(crate::mdi::StripKind, u64)>,
    /// The Shift + drag selection in progress: its window and its start in image pixels.
    pub(crate) roi_drag: Option<(u64, Pos2)>,
    /// The region drawn for a tool in selection mode: its image window and its start in pixels.
    pub(crate) sel_drag: Option<(u64, Pos2)>,
    /// The drag of the crop box of the Rotate & Crop tool (`ImageViewer` crop mode): its
    /// image window, the handle (0 drawing a new box, 1..8 the corners and the edges, 9 the move)
    /// and the last pointer position in the pixels of the frame as shown.
    pub(crate) crop_drag: Option<CropDrag>,
    /// The exclusion polygon being drawn on an image window (image pixels).
    pub(crate) lasso: Option<(u64, Vec<Pos2>)>,
    /// The "Rename View" dialog: the window and the name being typed.
    pub(crate) rename: Option<(u64, String)>,
    /// How far the fade in of each window has run (seconds, up to 0.25) and when the close of a
    /// window began (its fade out).
    pub(crate) opened_at: HashMap<u64, f64>,
    pub(crate) closing: HashMap<u64, f64>,
    /// The `QMessageBox` waiting for an answer (unsaved changes, exit).
    pub(crate) message_box: Option<crate::msgbox::MessageBox>,
    /// The "Save Mask" input after Create Mask: the document of the mask and the name typed.
    pub(crate) mask_name: Option<(u64, String)>,
    /// The step that waits to know, then to say, what Cosmic Clarity has to download.
    pub(crate) cosmic_ask: Option<crate::cosmicask::CosmicAsk>,
    /// The step that waits for the AI components.
    pub(crate) ai_ask: Option<crate::aiask::AiAsk>,
    /// The user keeps the AI components of another version until the next start.
    pub(crate) ai_later: bool,
    /// Every question of the exit has been answered: the host closes the window.
    pub(crate) exit_confirmed: bool,
    /// The verified update package handed to the system once the exit is confirmed.
    pub(crate) installer_on_exit: Option<String>,
    /// The workspace project signature (documents and their revisions, windows and their
    /// geometry) the project file holds, and whether a change since has been marked.
    pub(crate) project_baseline: Option<(u64, bool)>,
    /// A step of the Project menu waiting for the project to be saved through Save As.
    pub(crate) project_after_save: Option<crate::workspace::ProjectStep>,
    /// The project being saved or opened on the worker threads.
    pub(crate) project_job: Option<crate::projectjob::ProjectJob>,
    /// The question about the changes of the open project has been answered: the file chosen
    /// next opens without asking again.
    pub(crate) project_asked: bool,
    /// The row picked in the list of Delete Workspace Project.
    pub(crate) project_pick: usize,
    /// The project waiting for the folder of "Missing source images".
    pub(crate) project_relink: Option<String>,
    /// Tool Apply runs on a worker thread (the desktop window); the headless renderer and the
    /// tests apply in the same frame.
    pub background_jobs: bool,
    /// The tool command running on the worker thread.
    pub(crate) job: Option<ToolJob>,
    /// The script or the command lines running on the worker thread.
    pub(crate) line_job: Option<crate::linejobs::LineJob>,
    /// The Continuum Subtraction running on the worker thread.
    pub(crate) continuum_job: Option<crate::continuumjob::ContinuumJob>,
    /// The frames and the background work of the Export Animation window.
    pub(crate) anim: crate::animexport::AnimRun,
    /// The picture of the Export for the Web window.
    pub(crate) web: crate::webexport::WebRun,
    pub(crate) surface: crate::surfacemosaic::SurfaceRun,
    pub(crate) corners: crate::aligncorners::CornerRun,
    /// When the engine or an export became busy, for the attention at the end of long work.
    busy_since: Option<f64>,
    /// The times the taskbar was asked to flash (read by the tests and the control channel).
    pub(crate) attention_requests: u32,
    /// The last progress report of the running command: its text and fraction.
    pub(crate) live_progress: Option<(String, f32)>,
    /// Handle that lets a worker thread wake the interface when it is done.
    pub(crate) repaint: Option<egui::Context>,
    /// The histogram of the last document a dialog drew one for (document, revision, bins).
    pub(crate) hist_cache: Option<(u64, u64, Histogram)>,
    /// The histogram of a new revision counted on a thread of its own: the frame and where it arrives.
    pub(crate) hist_pending: Option<(u64, u64, std::sync::mpsc::Receiver<Histogram>)>,
    /// The histogram before the curve of Solar Post-Processing (document, revision and rows).
    pub(crate) solar_hist_cache: Option<(String, Histogram)>,
    /// The last run of the dialogs that stay open after it, per window.
    pub(crate) tool_results: HashMap<u64, crate::tstar_dialogs::ToolResult>,
    /// Object names resolving on a worker thread, per window ("Search Simbad").
    pub(crate) lookups: Vec<(u64, Lookup)>,
    /// The lists of the SPCC database, read once (`None` inside: not installed).
    pub(crate) spcc_lists: Option<Option<std::sync::Arc<astrot_engine::SpccLists>>>,
    /// The external programs found on this computer when the Settings window last opened.
    pub(crate) found_tools: astrot_engine::ToolPaths,
    pub mask_canvases: crate::maskcanvas::MaskCanvases,
    /// Sample canvases of the background extraction windows, one per window.
    pub sample_canvases: crate::bgcanvas::SampleCanvases,
    /// Point canvases of the repair windows (spot heal, clone stamp, linear defect).
    pub defect_canvases: crate::defectcanvas::DefectCanvases,
    /// Mosaics of the DistPlot / SpectralViewer windows.
    pub(crate) spectral_views: HashMap<u64, crate::spectralview::CachedSpectralCurves>,
    /// Darkness mask previews of the dark enhancement windows.
    pub dark_masks: crate::darkmask::DarkMaskPreviews,
    /// Rendered pages of the document windows: window id, page and zoom rendered, texture.
    pub(crate) pdf_textures: HashMap<u64, (usize, (usize, u32), TextureHandle)>,
    /// Pictures a dialog draws besides its preview (the mask of Wavescale HDR), per window.
    pub(crate) aux_textures: HashMap<u64, ViewTex>,
    /// The Correction Brush windows and their working copies.
    pub(crate) brush: HashMap<u64, BrushWork>,
    /// The shapes of the Annotation Tool, per document.
    pub(crate) annot: HashMap<u64, AnnotLayer>,
    /// A shape being drawn: the image window and its first point.
    pub(crate) annot_drag: Option<(u64, [f32; 2])>,
    /// The open "Text Label" prompt.
    pub(crate) text_prompt: Option<TextPrompt>,
    /// Pages of the document last opened, shown by every document window.
    pub(crate) pdf_count: usize,
    /// One histogram panel per open GHS window (`HistogramWidget` cache).
    pub ghs_panels: HashMap<u64, crate::ghsdialog::PanelCache>,
    /// The curve panel of the engine's multi-function stretch dialog.
    /// One plot per open PCC distribution window, read from the file the command writes.
    pub dist_plots: HashMap<u64, crate::distplot::PlotCache>,
    pub frame: u64,
    /// Rectangles of named widgets in the last frame (for the control channel: `ui.inspect`).
    pub widget_rects: BTreeMap<String, [f32; 4]>,
    /// The tool window whose main button the Enter key presses in this frame.
    pub(crate) enter_for: Option<u64>,
    /// Cache of the reference stats panel per document id (`m_statsCache` upstream).
    pub(crate) stats_cache: Option<(u64, Box<astrot_engine::PanelStats>, astrot_engine::PanelStatus)>,
    /// Set by the "Calculate Statistics" button; the panel computes next frame.
    pub(crate) pending_stats_calc: Option<()>,
    pub(crate) preview_cache: HashMap<u64, (String, std::sync::Arc<astrot_core::Image>)>,
    /// The preview each tool window, and each channel dialog, is working out on a thread: the key
    /// it was asked for and where it arrives.
    pub(crate) preview_jobs: HashMap<u64, crate::mdi::PreviewJob>,
    /// The key of the last preview of a tool window that could not be worked out: it is not tried
    /// again until a value or the image changes.
    pub(crate) failed_previews: HashMap<u64, String>,
    /// Since when the preview of a tool window is being worked out.
    pub(crate) preview_since: HashMap<u64, f64>,
    /// The full size preview of each channel dialog.
    pub(crate) sharp_channels: HashMap<u64, SharpChannels>,
    /// The preview of a tool window at the full size of the frame, worked out on a thread of its
    /// own once the values hold still: the key it was asked for and where it arrives.
    pub(crate) full_previews: HashMap<u64, (String, std::sync::mpsc::Receiver<Option<astrot_core::Image>>)>,
    /// The curve a stretch tool draws the whole frame through while its values move, per
    /// document: the tool, the key of its values and the curve of every channel on the 65536
    /// levels, with a small copy of the frame through it for the stretch of the view.
    pub(crate) live_curves: HashMap<u64, crate::mdi::LiveCurve>,
    /// The 2048 px proxy each document gives the previews, with the revision it was taken at:
    /// taken once per revision instead of from a copy of the frame at every change.
    pub(crate) proxy_cache: HashMap<u64, (u64, std::sync::Arc<astrot_core::Image>)>,
    /// The stars AstroSpike found in each image (revision, the list once the detection thread
    /// is done): `StarDetectionThread` runs once per image, the sliders only draw.
    pub(crate) spike_stars: HashMap<u64, (u64, crate::mdi::SpikeDetection)>,
    /// The 2048 px copy of each image the AstroSpike preview draws on, per revision.
    pub(crate) spike_base: HashMap<u64, (u64, std::sync::Arc<astrot_core::Image>)>,
    /// Pending debounced full-resolution preview key and the time it was first seen.
    pub(crate) preview_debounce: HashMap<u64, (String, f64)>,
    /// Soft-proof tool windows holding "Original": their preview shows the frame, not the print.
    /// The clipping line of the stretch windows (`computeClippingStats` on the whole frame),
    /// computed on a worker thread per window: the key of the shown value, the value, and the key
    /// and channel of the computation in flight.
    pub(crate) clip_stats: HashMap<u64, ClipStats>,
    /// The outcome shown by a result window, per window.
    pub(crate) analyses: HashMap<u64, Analysis>,
    /// The primary button is held (a slider being dragged): the stretch previews wait for the
    /// release, as the reference's `sliderReleased` does.
    pub(crate) slider_drag: bool,
    /// A shared copy of the full frame of a document at one revision, for the workers.
    pub(crate) full_frame: Option<(u64, u64, std::sync::Arc<astrot_core::Image>)>,
    /// The view of a large frame drawn on a thread of its own, per window: the key it was asked
    /// for and where it arrives. The previous view stays on show meanwhile.
    pub(crate) pending_textures: HashMap<u64, (String, std::sync::mpsc::Receiver<Option<ViewTex>>)>,
    /// The images and projects opened last, for the Open and Project menus.
    pub(crate) recent: crate::recent::Recent,
    /// The warnings before a stacking or a calibration, and the window that starts despite them.
    pub(crate) advice: Option<crate::stack_advice::AdviceBox>,
    pub(crate) advice_go: Option<u64>,
    /// The First Steps card.
    pub(crate) first_steps: Option<crate::first_steps::FirstSteps>,
    /// The copies of the images not saved yet.
    pub(crate) recovery: crate::recovery::Recovery,
    /// The splash screen of the reference (`src/widgets/SplashScreen` + `src/main.cpp` staged progress).
    /// Shown on startup, fades in (800 ms OutQuad), cycles through the staged messages, fades
    /// out (400 ms) and then fades the main window in (800 ms). While active it covers the
    /// viewport and consumes input.
    pub splash: Option<Splash>,
    /// Whether the splash should be shown at startup (disabled for headless tests and snapshots).
    pub splash_enabled: bool,
    /// What the suite knows about updates at this instant (the state of the update window).
    pub update_state: crate::updates_ui::UpdateState,
    /// The worker that reads the release feed or downloads a package, while it runs.
    pub(crate) update_rx: Option<std::sync::mpsc::Receiver<crate::updates_ui::UpdateMsg>>,
    /// The check at startup of the catalogue server: started, and its answer while it runs.
    pub(crate) catalogue_ping_started: bool,
    pub(crate) catalogue_ping: Option<std::sync::mpsc::Receiver<bool>>,
    /// Whether the welcome window has been shown in this run (it is shown once).
    pub(crate) welcome_shown: bool,
    /// Whether the startup update check has been started in this run.
    pub(crate) update_started: bool,
    /// Whether the two startup windows of the reference (welcome, update check) may open: off in
    /// headless renderers, snapshots and tests, where nothing may open a window or a socket.
    pub startup_dialogs_enabled: bool,
    /// Whether AstroT may hand a file or a folder to the system (the file manager, the browser,
    /// an installer): off in headless renderers and tests, which must not open anything on the
    /// desktop of the machine running them.
    pub system_open_enabled: bool,
    /// The section each Help & Tutorial window is showing; empty means the whole manual.
    /// Image awaiting delivery through egui's platform clipboard output at the end of this frame.
    pub(crate) pending_clipboard_image: Option<egui::ColorImage>,
    /// Image document whose `show` command produced the current annotation list.
    pub(crate) annotation_doc: Option<u64>,
    /// The Annotation Tool windows, with their image and the solution and catalogues their
    /// objects were placed from.
    pub(crate) annot_shown: std::collections::HashMap<u64, (u64, String)>,
    /// Whether the WCS coordinate grid and north/east compass are visible in MDI and Snapshot.
    pub(crate) wcs_grid_visible: bool,
    /// `ImageViewer::m_showMaskOverlay` (on by default): the image windows whose mask
    /// overlay is switched off.
    pub(crate) mask_overlay_off: HashSet<u64>,
    /// The worker side of the Live Stacking windows, by window.
    pub(crate) live_runs: HashMap<u64, crate::livestack::LiveRun>,
    /// Image document whose `findstar` command produced the current star overlay.
    pub(crate) star_overlay_doc: Option<u64>,
    pub(crate) star_overlays: Vec<StarOverlay>,
    /// Image document whose `tilt` command produced the current sensor-tilt overlay.
    pub(crate) tilt_overlay_doc: Option<u64>,
    pub(crate) tilt_overlay: Option<TiltOverlay>,
    /// Filter of the FITS Header panel (the reference HeaderViewerDialog "Filter keys...").
    pub(crate) header_filter: String,
    /// The command line of the Console panel: the line being typed, the lines run before it
    /// (oldest first) and the one recalled with the arrow keys.
    pub(crate) console_input: String,
    pub(crate) console_history: Vec<String>,
    pub(crate) history_edit: Option<crate::historyedit::HistoryEdit>,
    pub(crate) replay: Option<crate::historyedit::Replay>,
    /// The change that waits for the answer about the steps after it.
    pub(crate) history_ask: Option<(crate::historyedit::HistoryEdit, crate::historyedit::Again, bool)>,
    pub(crate) console_recall: Option<usize>,
    /// Script console runtime: the reference JavaScript script console
    /// (`ScriptConsoleWidget` port, running scripts on a worker thread).
    pub(crate) js_rt: crate::jsconsole::ScriptRuntime,
    /// Open scripted `Dialog` (the reference JSDialog): egui-rendered while a JS run waits.
    pub(crate) js_dialog: Option<crate::jsconsole::JsDialogState>,
    /// The images whose color profile is still to ask about.
    pub(crate) profile_questions: std::collections::VecDeque<u64>,
    /// The calls of the running script that wait for the engine.
    js_calls: std::collections::VecDeque<(crate::jsconsole::HostCall, std::sync::mpsc::Sender<crate::jsconsole::HostReply>)>,
    /// Cached `.js` file list of the scripts directory (`dir`, `names`).
    pub(crate) js_scripts_dir_cache: Option<(std::path::PathBuf, Vec<String>)>,
    /// The search field of the API Reference page.
    pub(crate) js_api_filter: String,
    /// Mirror of `js_rt.state` used to emit the finish banner exactly once.
    js_last_state: crate::jsconsole::ScriptState,
    /// Transient status-bar text (e.g. "Loaded: name.js"); cleared by Clear.
    js_status_notice: Option<String>,
    /// Status-bar resource monitor (port of `ResourceMonitorWidget`, 500 ms tick).
    pub(crate) resmon: crate::resmon::ResourceMonitor,
    /// Combo selections pending reset (the reference resets the combo after firing).
    js_scripts_pick: Option<String>,
    js_template_pick: Option<usize>,
    /// The report of the settings file read at startup: whether it was damaged and where
    /// the preserved copy is (the window shows the message once).
    pub(crate) settings_load: crate::settings::SettingsLoad,
    /// Persisted application settings (the data shown and edited by the Settings window).
    pub settings: crate::settings::AppSettings,
    /// When false the Settings OK applies the draft for the session only (tests and demos do
    /// not write the user configuration file).
    pub(crate) settings_persist: bool,
    /// Active edge-resize session of an MDI subwindow: window id, edge mask
    /// (1 = top, 2 = bottom, 4 = left, 8 = right of `getResizeEdge`) and the geometry
    /// at drag start (MDI coordinates). `CustomMdiSubWindow::mouseMoveEvent` resizes
    /// against the start geometry.
    pub(crate) resize_drag: Option<(u64, u8, [f32; 4])>,
}

impl std::fmt::Debug for AstroTApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AstroTApp").field("docs", &self.session.docs.len()).field("windows", &self.state.windows.len()).finish()
    }
}

impl Default for AstroTApp {
    fn default() -> Self {
        Self::new()
    }
}

/// Max texture side used for image display (the reference downsamples by an integer step too).
pub const MAX_VIEW_SIDE: usize = 4096;

/// What the full size preview of a channel dialog keeps: the files of its views, each with the
/// document and the revision it was written from, and the run in progress with its key.
#[derive(Default)]
pub(crate) struct SharpChannels {
    pub(crate) files: HashMap<&'static str, ((u64, u64), std::path::PathBuf)>,
    pub(crate) job: Option<(String, std::sync::mpsc::Receiver<Option<astrot_core::Image>>)>,
}

impl AstroTApp {
    pub fn new() -> Self {
        let mut session = Session::new();
        let recent = crate::recent::Recent::load();
        session.engine.cwd = astrot_core::paths::native(&starting_folder(&recent.folder, &session.engine.cwd));
        session.log(LogLevel::Info, format!("AstroT {} ready.", env!("CARGO_PKG_VERSION")));
        let mut me = Self {
            step_dir: None,
            masters_search: None,
            session,
            state: UiState::default(),
            icons: None,
            native_dialogs: false,
            file_sheet: None,
            file_browser: None,
            loader: crate::loader::Loader::default(),
            logo_ui: None,
            textures: HashMap::new(),
            pending: Vec::new(),
            time: 0.0,
            log_seen_bump: 0,
            left_anim: crate::anim::Tween::new(0.0, 0.25, crate::anim::out_quad),
            right_anim: crate::anim::Tween::new(0.0, 0.25, crate::anim::out_quad),
            left_shown: LeftTab::Console,
            right_shown: RightTab::Previews,
            left_drag: None,
            right_drag: None,
            left_strip_rect: Rect::NOTHING,
            left_panel_rect: Rect::NOTHING,
            collapsed_views: 0,
            search_focus: false,
            header_selected: std::collections::BTreeSet::new(),
            header_doc: None,
            user_sized: std::collections::HashSet::new(),
            content_need: std::collections::HashMap::new(),
            slider_lack: std::collections::HashMap::new(),
            fit_passes: HashMap::new(),
            fit_dims: HashMap::new(),
            shown_dims: HashMap::new(),
            min_dims: HashMap::new(),
            strip_drag: None,
            roi_drag: None,
            sel_drag: None,
            crop_drag: None,
            lasso: None,
            rename: None,
            opened_at: HashMap::new(),
            closing: HashMap::new(),
            message_box: None,
            mask_name: None,
            cosmic_ask: None,
            ai_ask: None,
            ai_later: false,
            exit_confirmed: false,
            installer_on_exit: None,
            project_baseline: None,
            project_after_save: None,
            project_job: None,
            project_asked: false,
            project_pick: 0,
            project_relink: None,
            background_jobs: false,
            job: None,
            line_job: None,
            continuum_job: None,
            anim: Default::default(),
            web: Default::default(),
            surface: Default::default(),
            corners: Default::default(),
            busy_since: None,
            attention_requests: 0,
            live_progress: None,
            repaint: None,
            hist_cache: None,
            hist_pending: None,
            solar_hist_cache: None,
            tool_results: HashMap::new(),
            lookups: Vec::new(),
            spcc_lists: None,
            found_tools: astrot_engine::ToolPaths::default(),
            mask_canvases: crate::maskcanvas::MaskCanvases::default(),
            sample_canvases: crate::bgcanvas::SampleCanvases::default(),
            defect_canvases: crate::defectcanvas::DefectCanvases::default(),
            spectral_views: HashMap::new(),
            dark_masks: crate::darkmask::DarkMaskPreviews::default(),
            ghs_panels: HashMap::new(),
            dist_plots: HashMap::new(),
            pdf_textures: HashMap::new(),
            aux_textures: HashMap::new(),
            brush: HashMap::new(),
            annot: HashMap::new(),
            annot_drag: None,
            text_prompt: None,
            pdf_count: 0,
            frame: 0,
            widget_rects: BTreeMap::new(),
            enter_for: None,
            stats_cache: None,
            pending_stats_calc: None,
            preview_cache: HashMap::new(),
            sharp_channels: HashMap::new(),
            full_previews: HashMap::new(),
            preview_jobs: HashMap::new(),
            failed_previews: HashMap::new(),
            preview_since: HashMap::new(),
            live_curves: HashMap::new(),
            proxy_cache: HashMap::new(),
            spike_stars: HashMap::new(),
            spike_base: HashMap::new(),
            preview_debounce: HashMap::new(),
            clip_stats: HashMap::new(),
            analyses: HashMap::new(),
            slider_drag: false,
            full_frame: None,
            pending_textures: HashMap::new(),
            recent,
            advice: None,
            advice_go: None,
            first_steps: None,
            recovery: Default::default(),
            splash: None,
            splash_enabled: true,
            update_state: crate::updates_ui::UpdateState::default(),
            update_rx: None,
            catalogue_ping_started: false,
            catalogue_ping: None,
            welcome_shown: false,
            update_started: false,
            startup_dialogs_enabled: true,
            system_open_enabled: true,
            pending_clipboard_image: None,
            annotation_doc: None,
            annot_shown: std::collections::HashMap::new(),
            wcs_grid_visible: false,
            mask_overlay_off: HashSet::new(),
            live_runs: HashMap::new(),
            star_overlay_doc: None,
            star_overlays: Vec::new(),
            tilt_overlay_doc: None,
            tilt_overlay: None,
            header_filter: String::new(),
            console_input: String::new(),
            console_history: Vec::new(),
            history_edit: None,
            replay: None,
            history_ask: None,
            console_recall: None,
            resize_drag: None,
            js_rt: crate::jsconsole::ScriptRuntime::new(),
            js_dialog: None,
            js_calls: std::collections::VecDeque::new(),
            profile_questions: std::collections::VecDeque::new(),
            js_scripts_dir_cache: None,
            js_api_filter: String::new(),
            js_last_state: crate::jsconsole::ScriptState::Ready,
            js_status_notice: None,
            resmon: crate::resmon::ResourceMonitor::default(),
            js_scripts_pick: None,
            js_template_pick: None,
            settings_load: crate::settings::AppSettings::load_report(),
            settings: crate::settings::AppSettings::default(),
            settings_persist: true,
        };
        // Startup log lines predate the UI: they must not fire the console auto-open,
        // which hooks only lines logged after the reference is up (the reference timer starts
        // once the MainWindow exists).
        me.log_seen_bump = me.session.log_bump;
        me.settings = me.settings_load.settings.clone();
        me.session.default_profile = me.workspace_profile_name();
        // A settings file that could not be read is reported once, with the copy that
        // preserved it: the defaults of this session are not a silent reset.
        if let Some(problem) = me.settings_load.problem.clone() {
            me.session.log(crate::session::LogLevel::Warning, problem);
            if let Some(kept) = &me.settings_load.preserved {
                me.session.log(crate::session::LogLevel::Warning, format!("The settings file was kept as {}", kept.display()));
            }
        }
        me.settings.apply_to_engine(&mut me.session.engine);
        me
    }

    /// True while the window plays the splash window (its background is transparent then).
    pub fn splash_showing(&self) -> bool {
        self.splash.as_ref().is_some_and(|s| {
            matches!(s.phase(), crate::splash::Phase::Splash | crate::splash::Phase::FadeOut | crate::splash::Phase::Maximize)
        })
    }

    /// Create the app without the startup splash (used by headless renderers and tests).
    pub fn without_splash(mut self) -> Self {
        self.splash_enabled = false;
        self.splash = None;
        self.startup_dialogs_enabled = false;
        self.system_open_enabled = false;
        // A headless session (the tests) never reaches the network: a random click on a
        // download entry would otherwise fetch and launch an installer on the machine.
        self.session.engine.online = false;
        self.resmon.gpu_off = true;
        // Commands that write beside the working directory (the spectra of `fftd`, the plots of
        // `histogram`) land in a scratch folder, never in the source tree the
        // tests run from.
        let scratch = std::env::temp_dir().join(format!("astrot_headless_{}", std::process::id()));
        if std::fs::create_dir_all(&scratch).is_ok() {
            self.session.engine.cwd = scratch;
        }
        // The tests read the English labels whatever the language of the machine running them.
        self.settings.language = crate::l10n::Lang::En;
        crate::l10n::set_current(crate::l10n::Lang::En);
        self
    }

    /// Something long is running: the computer must not go to sleep until it ends.
    pub fn working(&self) -> bool {
        self.engine_busy() || self.anim.busy() || !self.live_runs.is_empty() || self.js_rt.is_running() || self.update_state.busy()
    }

    /// The application closes as it should: the recovery copies go.
    pub fn end_session(&mut self) {
        self.recovery.close();
    }

    /// Size, channels and sample format of the active image, for the status bar.
    fn image_info(&self) -> Option<String> {
        let d = self.state.active_doc().and_then(|d| self.session.doc(d))?;
        let img = &d.image;
        let channels = match img.channels() {
            1 => crate::l10n::t("Mono").to_string(),
            3 => "RGB".to_string(),
            n => crate::l10n::t("%1 channels").replace("%1", &n.to_string()),
        };
        let format = img.meta.source_format.unwrap_or_default();
        let depth = if format.is_float() { "%1-bit float" } else { "%1-bit" };
        let depth = crate::l10n::t(depth).replace("%1", &format.bits().to_string());
        Some(format!("{} x {}  {channels}  {depth}", img.width(), img.height()))
    }

    pub(crate) fn note_rect(&mut self, name: &str, r: Rect) {
        self.widget_rects.insert(name.to_string(), [r.min.x, r.min.y, r.width(), r.height()]);
    }

    /// UI label translation (Qt `tr()`): the language is the Settings choice; missing labels
    /// fall back to their English source, like Qt does for untranslated strings.
    /// The Bit Depth entries of the reference Save Options dialog for the given
    /// extension (MainWindow.cpp:2325-2340). `xisf` appends the AstroT 16-bit
    /// float entry after the four of the reference.
    pub fn save_depth_options(ext: &str) -> Vec<(&'static str, astrot_core::SampleFormat)> {
        use astrot_core::SampleFormat as S;
        match ext {
            "png" => vec![("16-bit Integer", S::U16), ("8-bit Integer", S::U8)],
            "jpg" | "jpeg" | "webp" => vec![("8-bit Integer", S::U8)],
            "xisf" => vec![
                ("32-bit Float", S::F32),
                ("32-bit Integer", S::U32),
                ("16-bit Integer", S::U16),
                ("8-bit Integer", S::U8),
                ("16-bit Float", S::F16),
            ],
            "tif" | "tiff" | "fit" | "fits" | "fts" => {
                vec![("32-bit Float", S::F32), ("32-bit Integer", S::U32), ("16-bit Integer", S::U16), ("8-bit Integer", S::U8)]
            }
            _ => vec![("32-bit Float", S::F32)],
        }
    }

    pub(crate) fn tr<'a>(&self, origin: &'a str) -> &'a str {
        crate::l10n::tr(self.settings.language, origin)
    }

    /// Open an image file in a new image window.
    /// A file that could not be opened, in the console: the reason alone when it already names
    /// the file (RAW, JPEG), else the file then the reason.
    fn log_open_error(&mut self, path: &str, error: &str) -> String {
        let reason = crate::dialogs::plain_error(error);
        let text = if reason.contains(path) { reason } else { format!("{path}: {reason}") };
        self.session.log(LogLevel::Error, text.clone());
        self.show_console_temporarily(2.0);
        text
    }

    /// A file handed to the application by the system (the arguments of the command line, a
    /// double click in the file manager, Open With): a workspace project opens as a project, a
    /// script in the Script Runner, anything else as images. A failure is written to the log.
    pub fn open_file(&mut self, path: &str) {
        let ext = std::path::Path::new(path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "astrotproj" => self.project_file_chosen(crate::state::BrowserMode::ProjectOpen, path.to_string()),
            "atsf" | "ssf" => self.open_script_file(path),
            _ => {
                if let Err(e) = self.open_path(path) {
                    self.session.log(LogLevel::Error, format!("{path}: {e}"));
                }
            }
        }
    }

    pub fn open_path(&mut self, path: &str) -> Result<u64, String> {
        let path = &astrot_core::paths::native_text(path);
        // every image of the file in a window of its own; the window of the first is returned
        let docs = self.session.open_all(std::path::Path::new(path)).map_err(|e| e.to_string())?;
        self.recent.add_image(std::path::Path::new(path));
        let mut first = None;
        for doc in docs {
            let win = self.show_doc(doc);
            first.get_or_insert(win);
        }
        first.ok_or_else(|| "no image in the file".to_string())
    }

    /// The image of a planet, in the linear display unless another was picked by hand.
    fn open_planet(&mut self, path: &str) -> Result<u64, String> {
        let window = self.open_path(path).map_err(|e| self.log_open_error(path, &e))?;
        if !self.state.display_mode_touched {
            self.state.display.mode = DisplayMode::Linear;
            let shown = self.state.display;
            if let Some(w) = self.state.window_mut(window) {
                w.display = Some(shown);
            }
        }
        Ok(window)
    }

    /// Shows an image a sequence window was asked for. The tools stay above the images, and these
    /// windows cover most of the workspace: theirs is reduced to its title bar, or the image
    /// would open behind it. A result already open comes to the front, not a second copy of it.
    pub(crate) fn show_result(&mut self, r: ShownResult) -> Result<(), String> {
        let at = std::path::Path::new(&r.path);
        let open = self.session.docs.iter().rev().find(|d| d.path.as_deref() == Some(at)).map(|d| (d.id, d.revision == d.clean_revision));
        let mut shown = open.and_then(|(doc, _)| self.state.image_window_of(doc));
        if r.rewritten
            && let (Some(old), Some((_, true))) = (shown, open)
        {
            self.close_window(old);
            shown = None;
        }
        match shown.filter(|_| !r.rewritten) {
            Some(w) => {
                if self.state.window(w).is_some_and(|w| w.shaded) {
                    self.state.toggle_shade(w);
                }
                self.state.activate(w);
            }
            None if r.planet => {
                self.open_planet(&r.path)?;
            }
            None => {
                self.open_path(&r.path).map_err(|e| self.log_open_error(&r.path, &e))?;
            }
        }
        if self.state.window(r.window).is_some_and(|w| !w.shaded) {
            self.state.toggle_shade(r.window);
        }
        Ok(())
    }

    /// The result of the tool running on the worker thread, once it is there: the engine comes
    /// back to the session, the document takes the new image and the tool window finishes as
    /// after a direct Apply.
    fn pump_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        match job.rx.try_recv() {
            Ok((engine, result)) => {
                let Some(job) = self.job.take() else { return };
                self.live_progress = None;
                self.session.restore_engine(engine);
                let elapsed = self.time - job.started;
                let doc = job.job.doc;
                // The window was closed while its tool ended: nothing of it is applied.
                let result = if job.closed { Err(astrot_core::Error::Cancelled) } else { result };
                if self.replay.is_some() {
                    self.replay_done(job.job, result);
                    return;
                }
                let result = self.session.finish_apply(job.job, result);
                if result.is_ok() {
                    self.session.log(LogLevel::Info, format!("{} finished in {elapsed:.1} s", job.title));
                }
                let bump = self.session.log_bump;
                if let Err(e) = self.tool_applied(job.window, doc, job.command, job.title, job.values, job.preview, job.next_ghs, result) {
                    self.report_unless_told(bump, &e);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.job = None;
                self.session.log(LogLevel::Error, "The tool stopped without a result.");
                self.replay_lost();
            }
        }
    }

    /// Shows the next image the background loader has read, at the pace of the reference's display
    /// timer, and logs the progress of the batch ("Loading image i/n...").
    fn pump_loader(&mut self, ctx: &egui::Context) {
        if let Some((loaded, i, n)) = self.loader.next(self.time) {
            if n > 1 {
                self.session.log(LogLevel::Info, format!("Loading image {i}/{n}..."));
            }
            match loaded.result {
                Ok(images) => {
                    self.recent.add_image(&loaded.path);
                    // Every image of the file becomes a view of its own.
                    for doc in self.session.add_opened(&loaded.path, images) {
                        self.show_doc(doc);
                        self.check_color_profile(doc);
                    }
                }
                Err(e) => {
                    self.log_open_error(&loaded.path.display().to_string(), &e);
                }
            }
        }
        if self.loader.busy() {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(crate::loader::DISPLAY_INTERVAL));
        }
    }

    /// Create the image window of a document.
    pub fn show_doc(&mut self, doc: u64) -> u64 {
        let (title, w, h) = match self.session.doc(doc) {
            Some(d) => (d.title.clone(), d.image.width() as f32, d.image.height() as f32),
            None => ("?".into(), 400.0, 300.0),
        };
        let area = self.state.mdi_size;
        // The reference MainWindow::addImageWindow: keep the image aspect ratio, cap the window at
        // 75% of the MDI viewport (max covers at least 400x300) and never shrink the frame
        // below the 300x200 safety size enforced again in add_window.
        let max_w = (area[0] * 0.75).max(400.0);
        let max_h = (area[1] * 0.75).max(300.0);
        let scale = (max_w / w).min(max_h / h).min(1.0);
        let size = [
            (w * scale + crate::theme::PALETTE.sub_strip_width + 8.0).max(300.0),
            (h * scale + crate::theme::PALETTE.title_bar_height + 8.0).max(200.0),
        ];
        // `display/default_stretch`: images open with the stretch mode chosen in Settings,
        // until the user picks a display mode by hand (which then wins over the default).
        // The new view starts from the display of the toolbar; the view left behind keeps its own.
        let id = self.state.add_window(title, WindowKind::Image { doc }, size);
        if !self.state.display_mode_touched {
            self.state.display.mode = self.settings.default_stretch;
            let shown = self.state.display;
            if let Some(w) = self.state.window_mut(id) {
                w.display = Some(shown);
            }
        }
        id
    }

    /// Draw one frame of the whole interface.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        crate::l10n::set_current(self.settings.language);
        let ctx = ui.ctx().clone();
        self.repaint = Some(ctx.clone());
        if self.icons.is_none() {
            crate::theme::apply(&ctx);
            self.icons = Some(Icons::load(&ctx));
        }
        self.time = ctx.input(|i| i.time);
        self.slider_drag = ctx.input(|i| i.pointer.primary_down());
        self.forget_closed_docs();
        self.frame += 1;
        // `MainWindow::dropEvent`: the image files dropped on the window open in the
        // background, the other files are ignored (`dragEnterEvent` refuses them).
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.drop_paths(dropped);
        }
        self.pump_loader(&ctx);
        self.widget_rects.clear();
        self.forget_retargeted();
        self.annotations_follow();

        // --- the startup of the reference (`main.cpp`, `SplashScreen`, `MainWindow::startFadeIn`) ---
        // The window starts as the splash window; once the splash has faded out it becomes the
        // main window, maximized, which then fades in.
        if self.splash_enabled && self.splash.is_none() && self.frame == 1 {
            self.splash = Some(Splash::new(self.time));
        }
        let now = self.time;
        if let Some(splash) = &mut self.splash {
            if splash.update(now) {
                let (monitor, splash_rect) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().outer_rect));
                for command in crate::splash::main_window(monitor, splash_rect, cfg!(all(unix, not(target_os = "macos")))) {
                    ctx.send_viewport_cmd(command);
                }
            }
            ctx.request_repaint();
            match splash.phase() {
                crate::splash::Phase::Splash | crate::splash::Phase::FadeOut => {
                    let rect = ctx.viewport_rect();
                    let card_rect = Rect::from_center_size(rect.center(), Vec2::from(crate::splash::SPLASH_SIZE));
                    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
                        splash.paint(ui, card_rect, now);
                    });
                    // The main window is not shown yet.
                    return;
                }
                crate::splash::Phase::Maximize => {
                    // While the window maximizes silently in the background, keep main window hidden
                    return;
                }
                crate::splash::Phase::MainFadeIn => {
                    // Window is now full-screen: enable decorations and resizability in place
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
                }
                crate::splash::Phase::Done => self.splash = None,
            }
        }

        self.pump_live_log();
        self.pump_job(&ctx);
        self.pump_line_job(&ctx);
        self.pump_continuum(&ctx);
        self.pump_anim(&ctx);
        self.pump_project(&ctx);
        self.pump_history();
        self.pump_web(&ctx);
        self.pump_surface(&ctx);
        self.drop_corners(&ctx);
        self.tick_recovery(&ctx);
        self.attention_after_work(&ctx);
        self.pump_file_sheet(&ctx);
        // The views a command opened beside its image (the star mask of StarNet), whatever ran it:
        // a dialog, the console, a script or a bundle.
        for view in std::mem::take(&mut self.session.created_docs) {
            self.show_doc(view);
        }
        self.shortcuts(&ctx);
        self.rename_dialog(&ctx);
        self.message_box_ui(&ctx);
        self.mask_name_ui(&ctx);
        self.advice_ui(&ctx);
        self.track_project_changes();
        self.startup_dialogs(&ctx);
        self.pump_updates();
        self.js_runtime_pump(&ctx);
        // Scripted JSDialog (the reference JSUI): modal egui window serviced by the JS worker.
        if let Some(dlg) = self.js_dialog.as_mut() {
            crate::jsconsole::draw_js_dialog(&ctx, dlg);
        }
        // The reference SidebarWidget "Auto-open console on log": a new log line opens the console for
        // two seconds, except while a batch of images loads (`m_isLoadingBatch`).
        let bump = self.session.log_bump;
        if bump != self.log_seen_bump {
            self.log_seen_bump = bump;
            if !self.loader.busy() {
                self.show_console_temporarily(2.0);
            }
        }
        self.console_timer(&ctx);
        self.track_collapsed_views();
        // The chrome is drawn at full opacity underneath the splash; the splash's dim rect and
        // card provide the startup fade. The main window uses an 800 ms OutQuad veil, matching
        // the startup splash and the application close fade.
        self.toolbar(ui);
        self.status_bar(ui);
        self.left_strip(ui);
        self.right_strip(ui);
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(PALETTE.mdi_bg)).show(ui, |ui| {
            let mdi = ui.max_rect();
            self.state.mdi_size = [mdi.width(), mdi.height()];
            self.note_rect("mdi", mdi);
            self.mdi_background(ui, mdi);
            self.mdi_windows(ui, mdi);
            self.left_panel_overlay(ui, mdi);
            self.right_panel_overlay(ui, mdi);
            // Beside the panel of the left strip, not over it.
            let left = if self.left_panel_rect.is_positive() { self.left_panel_rect.max.x.max(mdi.min.x) } else { mdi.min.x };
            self.first_steps_ui(ui.ctx(), Rect::from_min_max(Pos2::new(left, mdi.min.y), mdi.max));
        });
        // `MainWindow::startFadeIn` (800 ms OutQuad from transparent) is run by the host on the
        // window: see `Splash::main_opacity`.
        self.run_pending();
        if let Some(image) = self.pending_clipboard_image.take() {
            ctx.copy_image(image);
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let fire = |m: Modifiers, k: Key, a: UiAction, pending: &mut Vec<Pending>| {
            if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k))) {
                pending.push(Pending::Ui(a));
            }
        };
        // While a text field has the focus, undo, redo, zoom and Ctrl+W belong to the text: the
        // field reads them in this frame, the image is not touched.
        let typing = ctx.egui_wants_keyboard_input();
        let p = &mut self.pending;
        if !typing {
            fire(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z, UiAction::Redo, p);
            fire(Modifiers::COMMAND, Key::Y, UiAction::Redo, p);
            fire(Modifiers::COMMAND, Key::Z, UiAction::Undo, p);
            fire(Modifiers::COMMAND, Key::Num0, UiAction::FitToScreen, p);
            fire(Modifiers::COMMAND, Key::Num1, UiAction::Zoom100, p);
            fire(Modifiers::COMMAND, Key::Plus, UiAction::ZoomIn, p);
            fire(Modifiers::COMMAND, Key::Equals, UiAction::ZoomIn, p);
            fire(Modifiers::COMMAND, Key::Minus, UiAction::ZoomOut, p);
            fire(Modifiers::COMMAND, Key::D, UiAction::DuplicateImage, p);
            fire(Modifiers::COMMAND, Key::E, UiAction::ExportWeb, p);
            fire(Modifiers::COMMAND, Key::H, UiAction::ToggleHistory, p);
        }
        fire(Modifiers::COMMAND, Key::O, UiAction::OpenFile, p);
        fire(Modifiers::COMMAND, Key::S, UiAction::SaveFile, p);
        fire(Modifiers::NONE, Key::F1, UiAction::Help, p);
        if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::F))) {
            self.state.right_tab = Some(RightTab::Search);
            self.search_focus = true;
        }
        self.tool_keys(ctx);
        // Ctrl+W closes the active window the way its close button does: an image with unsaved
        // changes asks first, an image in use by a tool stays.
        if !typing
            && ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::W)))
            && let Some(active) = self.state.active
        {
            self.request_close_window(active);
        }
    }

    /// Enter presses the button that does the work of the active tool window; Esc closes the window,
    /// or stops the tool while it runs. Neither is taken from a field, a button reached with Tab, a
    /// list, a message or the help. The tools that keep what was drawn by hand stay open on Esc.
    fn tool_keys(&mut self, ctx: &egui::Context) {
        use egui::Key;
        self.enter_for = None;
        let Some(id) = self.state.active else { return };
        let Some(WindowKind::Tool { command, .. }) = self.state.window(id).map(|w| &w.kind) else { return };
        let help = egui::Id::unique(("subwin", id)).with("window-help-open");
        let busy = ctx.egui_wants_keyboard_input()
            || self.message_box.is_some()
            || self.closing.contains_key(&id)
            || egui::Popup::is_any_open(ctx)
            || ctx.memory(|m| m.top_modal_layer().is_some())
            || ctx.data(|d| d.get_temp::<bool>(help).unwrap_or(false))
            || ctx.input(|i| i.pointer.any_down());
        if busy {
            return;
        }
        let pressed = |key: Key| {
            ctx.input(|i| {
                i.events.iter().any(
                    |e| matches!(e, egui::Event::Key { key: k, pressed: true, repeat: false, modifiers, .. } if *k == key && modifiers.is_none()),
                )
            })
        };
        let running = self.job.as_ref().is_some_and(|j| j.window == id) || self.continuum_job.as_ref().is_some_and(|j| j.window == id);
        if pressed(Key::Escape) {
            if running {
                self.stop_work();
            } else if !matches!(command.as_str(), "correction_brush" | "annotate" | "create_mask") {
                self.closing.entry(id).or_insert(self.time);
            }
        } else if pressed(Key::Enter) && !running {
            self.enter_for = Some(id);
        }
    }

    /// Keyboard shortcut hint appended to toolbar tooltips on hover.
    fn toolbar_shortcut_hint(icon: &str) -> Option<&'static str> {
        match icon {
            "open" => Some("Ctrl+O"),
            "save" => Some("Ctrl+S"),
            "zoom_in" => Some("Ctrl++"),
            "zoom_out" => Some("Ctrl+-"),
            "fit_screen" => Some("Ctrl+0"),
            "zoom_100" => Some("Ctrl+1"),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ toolbar

    fn icon_button(&mut self, ui: &mut egui::Ui, icon: &str, tip: &str, enabled: bool, checked: bool) -> bool {
        let t = PALETTE;
        let size = Vec2::splat(28.0);
        let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
        self.note_rect(&format!("toolbar.{icon}"), rect);
        crate::qt::named(&resp, tip);
        let p = ui.painter();
        if checked {
            p.rect_filled(rect, CornerRadius::same(3), t.tab_checked);
        } else if resp.hovered() && enabled {
            p.rect_filled(rect, CornerRadius::same(3), t.menu_btn_hover);
        }
        let tint = if enabled { Color32::WHITE } else { Color32::from_gray(90) };
        // the flame of Burn is a thin drawing: it takes the whole button to read as the others
        let side = if icon == "burn" { 28.0 } else { 22.0 };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(side));
        match self.icons.as_ref().and_then(|i| i.get(icon)) {
            Some(tex) => {
                p.image(tex.id(), icon_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
            }
            None => widgets::fallback_icon(p, icon, icon_rect, tint),
        }
        let lang = self.settings.language;
        let hint = Self::toolbar_shortcut_hint(icon);
        let resp = resp.on_hover_ui(|ui: &mut egui::Ui| {
            let base = crate::l10n::tr(lang, tip);
            if let Some(sc) = hint {
                ui.label(format!("{base} ({})", crate::l10n::keys(sc)));
            } else {
                ui.label(base);
            }
        });
        enabled && resp.clicked()
    }

    /// The look of the framed text buttons of the toolbar (the menus, the overflow menu).
    fn menu_button_style(ui: &mut egui::Ui) {
        let t = PALETTE;
        let style = ui.style_mut();
        style.visuals.widgets.inactive.weak_bg_fill = t.menu_btn_bg;
        style.visuals.widgets.inactive.bg_fill = t.menu_btn_bg;
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, t.tool_btn_border);
        style.visuals.widgets.hovered.weak_bg_fill = t.menu_btn_hover;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, t.tool_btn_hover_border);
        style.spacing.button_padding = Vec2::new(12.0, 3.0);
    }

    /// An entry that opens a submenu starts its text where the other rows of the menu do.
    pub(crate) fn submenu_style(ui: &mut egui::Ui) {
        ui.spacing_mut().button_padding = Vec2::new(crate::qt::LIST_PAD, 4.0);
        let w = &mut ui.visuals_mut().widgets;
        for w in [&mut w.hovered, &mut w.active, &mut w.open] {
            w.corner_radius = CornerRadius::same(crate::qt::RADIUS);
            w.weak_bg_fill = PALETTE.menu_selected;
        }
    }

    /// A framed text button of the toolbar (Open, Save), the look of the menu buttons.
    fn text_tool_button(&mut self, ui: &mut egui::Ui, icon: &str, label: &str, enabled: bool) -> bool {
        Self::menu_button_style(ui);
        let lang = self.settings.language;
        let shown = crate::l10n::tr(lang, label);
        let r = ui.add_enabled(enabled, egui::Button::new(shown));
        self.note_rect(&format!("toolbar.{icon}"), r.rect);
        let hint = Self::toolbar_shortcut_hint(icon);
        let r = r.on_hover_ui(|ui: &mut egui::Ui| {
            let base = crate::l10n::tr(lang, label);
            if let Some(sc) = hint {
                ui.label(format!("{base} ({})", crate::l10n::keys(sc)));
            } else {
                ui.label(base);
            }
        });
        enabled && r.clicked()
    }

    /// The menus of the toolbar open as soon as the pointer is on their button, as the menus of a
    /// menu bar do (opening one closes the others).
    /// It closes on its own half a second after the pointer leaves both the button and the menu (its submenus
    /// included), so moving to another button never leaves a menu open behind.
    fn open_on_hover(ui: &egui::Ui, response: &egui::Response, popup_id: egui::Id) {
        /// Seconds a menu stays open once the pointer has left it and its button.
        const MENU_CLOSE_DELAY: f64 = 0.5;
        let ctx = ui.ctx();
        if response.hovered() && !egui::Popup::is_id_open(ctx, popup_id) && !ctx.is_being_dragged(response.id) {
            egui::Popup::open_id(ctx, popup_id);
            ctx.request_repaint();
        } else if egui::Popup::is_id_open(ctx, popup_id)
            && let Some(pos) = ctx.pointer_hover_pos()
        {
            // A few pixels around the button bridge the gap down to the menu.
            let over_button = response.rect.expand(4.0).contains(pos);
            let over_menu = ctx.layer_id_at(pos).is_some_and(|l| l.order == egui::Order::Foreground);
            // The menu stays open half a second after the pointer leaves it, so a small slip of
            // the mouse does not close it.
            let left_at = popup_id.with("left_at");
            if over_button || over_menu {
                ctx.data_mut(|d| d.remove::<f64>(left_at));
            } else {
                let now = ctx.input(|i| i.time);
                let since = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(left_at, || now));
                if now - since >= MENU_CLOSE_DELAY {
                    ctx.data_mut(|d| d.remove::<f64>(left_at));
                    egui::Popup::close_id(ctx, popup_id);
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(MENU_CLOSE_DELAY - (now - since)));
                }
            }
        }
    }

    /// One row of a toolbar menu, in the look of the catalogue entries; true when clicked.
    /// Fixes the width of a toolbar menu to its longest entry (`texts`), at least 180 points.
    pub(crate) fn menu_width(ui: &mut egui::Ui, texts: &[&str], extra: f32) {
        let font = egui::FontId::proportional(13.0);
        let w =
            texts.iter().map(|t| ui.painter().layout_no_wrap(t.to_string(), font.clone(), PALETTE.text).size().x).fold(0.0f32, f32::max);
        let w = (w + 24.0 + extra).clamp(180.0, 420.0);
        ui.set_min_width(w);
        ui.set_max_width(w);
    }

    pub(crate) fn menu_row(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::click());
        crate::qt::named(&resp, text);
        if enabled && resp.hovered() {
            ui.painter().rect_filled(rect, egui::CornerRadius::same(crate::qt::RADIUS), PALETTE.menu_selected);
        }
        let color = if enabled { PALETTE.text } else { PALETTE.panel_header_text };
        let font = egui::FontId::proportional(13.0);
        let shown = crate::qt::elide_in(ui.painter(), text, font.clone(), rect.width() - 16.0);
        ui.painter().text(rect.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, shown, font, color);
        resp
    }

    /// Open: the file dialog, or one of the images opened last.
    fn open_menu_button(&mut self, ui: &mut egui::Ui) {
        Self::menu_button_style(ui);
        let shown = self.tr("Open").to_string();
        let r = ui.menu_button(shown, |ui| {
            let open = format!("{} ({})", self.tr("Open..."), crate::l10n::keys("Ctrl+O"));
            let recent = self.tr("Recent Images").to_string();
            Self::menu_width(ui, &[&open, &recent], 30.0);
            if Self::menu_row(ui, &open, true).clicked() {
                self.pending.push(Pending::Ui(UiAction::OpenFile));
                ui.close();
            }
            ui.separator();
            self.recent_menu(ui, true);
        });
        Self::open_on_hover(ui, &r.response, egui::Popup::default_response_id(&r.response));
        self.note_rect("toolbar.open", r.response.rect);
    }

    /// The submenu of the images (`images`) or of the projects opened last: the file names,
    /// the full path on hover, newest first, then the entry that clears the list.
    fn recent_menu(&mut self, ui: &mut egui::Ui, images: bool) {
        let title = self.tr(if images { "Recent Images" } else { "Recent Projects" }).to_string();
        let list = if images { self.recent.images.clone() } else { self.recent.projects.clone() };
        let empty = self.tr(if images { "No recent images" } else { "No recent projects" }).to_string();
        let clear = self.tr("Clear List").to_string();
        let names: Vec<String> = list
            .iter()
            .map(|p| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone()))
            .collect();
        Self::submenu_style(ui);
        let r = ui.menu_button(title, |ui| {
            let mut texts: Vec<&str> = names.iter().map(String::as_str).collect();
            texts.extend([empty.as_str(), clear.as_str()]);
            Self::menu_width(ui, &texts, 0.0);
            if list.is_empty() {
                Self::menu_row(ui, &empty, false);
                return;
            }
            for (path, name) in list.iter().zip(&names) {
                if Self::menu_row(ui, name, true).on_hover_text(path).clicked() {
                    if images {
                        self.loader.start(vec![std::path::PathBuf::from(path)], self.repaint.as_ref());
                    } else {
                        self.project_file_chosen(crate::state::BrowserMode::ProjectOpen, path.clone());
                    }
                    ui.close();
                }
            }
            ui.separator();
            if Self::menu_row(ui, &clear, true).clicked() {
                if images {
                    self.recent.clear_images();
                } else {
                    self.recent.clear_projects();
                }
                ui.close();
            }
        });
        self.note_rect(if images { "menu.recent_images" } else { "menu.recent_projects" }, r.response.rect);
    }

    fn text_menu_button(&mut self, ui: &mut egui::Ui, label: &str) {
        Self::menu_button_style(ui);
        let shown = self.tr(label);
        // The tools' menu stays open under a click on a star; its rows close it themselves.
        let close = if label == TOOLS { egui::PopupCloseBehavior::CloseOnClickOutside } else { egui::PopupCloseBehavior::CloseOnClick };
        let config = egui::containers::menu::MenuConfig::new().close_behavior(close);
        let (r, _) = egui::containers::menu::MenuButton::new(shown).config(config).ui(ui, |ui| {
            self.menu_contents(ui, label);
            if label == "Project" {
                ui.separator();
                self.recent_menu(ui, false);
            }
        });
        Self::open_on_hover(ui, &r, egui::Popup::default_response_id(&r));
        self.note_rect(&format!("menu.{label}"), r.rect);
    }

    fn render_menu_leaf(&mut self, ui: &mut egui::Ui, label: &str, item: &'static menus::MenuItem) {
        if item.separator_before {
            ui.separator();
        }
        if item.action == Action::Ui(UiAction::ToggleMaskOverlay) {
            // `m_toggleOverlayAct->setCheckable(true)`: checked while the active view
            // shows its mask overlay.
            let win = self.state.active_doc().and_then(|d| self.state.image_window_of(d));
            let mut on = win.is_some_and(|w| !self.mask_overlay_off.contains(&w));
            let text = self.tr(label).to_string();
            if crate::qt::check(ui, &mut on, &text).clicked() {
                self.pending.push(Pending::Menu(item));
                ui.close();
            }
            return;
        }
        let text = self.tr(label).to_string();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::click());
        crate::qt::named(&resp, &text);
        if resp.hovered() {
            ui.painter().rect_filled(rect, egui::CornerRadius::same(crate::qt::RADIUS), PALETTE.menu_selected);
        }
        ui.painter().text(
            rect.left_center() + egui::vec2(8.0, 0.0),
            egui::Align2::LEFT_CENTER,
            text,
            egui::FontId::proportional(13.0),
            PALETTE.text,
        );
        if item.path.starts_with(TOOLS) && self.favorite_star(ui, rect, &resp, item) {
            return;
        }
        if resp.clicked() {
            self.pending.push(Pending::Menu(item));
            ui.close();
        }
    }

    /// The star at the end of a tool row: full for a favourite, an outline under the pointer; true
    /// when the click was for it. The menu stays open.
    fn favorite_star(&mut self, ui: &mut egui::Ui, row: Rect, resp: &egui::Response, item: &'static menus::MenuItem) -> bool {
        let on = self.recent.favorites.iter().any(|p| p == item.path);
        let area = Rect::from_min_max(Pos2::new(row.right() - STAR - 4.0, row.top()), row.max);
        let over = resp.hovered() && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| area.contains(p));
        if on || resp.hovered() {
            let color = if on || over { Color32::from_rgb(0xff, 0xc8, 0x3d) } else { PALETTE.panel_header_text };
            widgets::star(ui.painter(), area.center(), 6.5, color, on);
            self.note_rect(&format!("menu.star.{}", item.path), area);
        }
        if !over {
            return false;
        }
        let tip = if on { "Remove from Favorites" } else { "Add to Favorites" };
        resp.clone().on_hover_text(crate::l10n::t(tip));
        let clicked = resp.clicked();
        if clicked {
            self.recent.toggle_favorite(item.path);
        }
        clicked
    }

    /// The submenu of the favourite tools (`favorites`) or of the ones used last.
    fn tool_list_menu(&mut self, ui: &mut egui::Ui, favorites: bool) {
        let paths = if favorites { &self.recent.favorites } else { &self.recent.tools };
        let items: Vec<&'static menus::MenuItem> = paths.iter().filter_map(|p| menus::MENU.iter().find(|m| m.path == p)).collect();
        let title = self.tr(if favorites { "Favorites" } else { "Recent Tools" });
        let empty = self.tr(if favorites { "Click the star of a tool to keep it here" } else { "No recent tools" });
        ui.scope(|ui| {
            Self::submenu_style(ui);
            let r = ui.menu_button(title, |ui| {
                let labels: Vec<&'static str> = items.iter().map(|m| m.path.rsplit('/').next().unwrap_or(m.path)).collect();
                let mut texts: Vec<&str> = labels.iter().map(|l| self.tr(l)).collect();
                if items.is_empty() {
                    texts.push(empty);
                }
                Self::menu_width(ui, &texts, STAR);
                if items.is_empty() {
                    Self::menu_row(ui, empty, false);
                }
                for (item, label) in items.iter().zip(labels) {
                    self.render_menu_leaf(ui, label, item);
                }
            });
            self.note_rect(if favorites { "menu.favorites" } else { "menu.recent_tools" }, r.response.rect);
        });
    }

    /// Crisp vector arrow strip shown at the top or bottom of a scrolling menu.
    fn menu_scroll_arrow(ui: &mut egui::Ui, width: f32, up: bool) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::click());
        let active = resp.hovered() || resp.is_pointer_button_down_on();
        let bg = if active { PALETTE.menu_selected } else { PALETTE.menu_btn_bg };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(3), bg);
        let sep_y = if up { rect.bottom() } else { rect.top() };
        ui.painter().line_segment([Pos2::new(rect.left(), sep_y), Pos2::new(rect.right(), sep_y)], Stroke::new(1.0, PALETTE.menu_border));
        let cx = rect.center().x.round();
        let cy = rect.center().y.round();
        let arrow = if up {
            vec![Pos2::new(cx, cy - 3.0), Pos2::new(cx + 5.0, cy + 2.0), Pos2::new(cx - 5.0, cy + 2.0)]
        } else {
            vec![Pos2::new(cx - 5.0, cy - 2.0), Pos2::new(cx + 5.0, cy - 2.0), Pos2::new(cx, cy + 3.0)]
        };
        let fg = if active { PALETTE.text } else { PALETTE.panel_header_text };
        ui.painter().add(egui::Shape::convex_polygon(arrow, fg, Stroke::NONE));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn menu_contents(&mut self, ui: &mut egui::Ui, prefix: &str) {
        #[derive(Clone, Copy, Default)]
        struct MenuScrollMeta {
            offset: f32,
            content_h: f32,
            inner_h: f32,
            pending_offset: Option<f32>,
            hold_dir: i8,
            hold_secs: f32,
        }

        const ARROW_H: f32 = 20.0;
        const HOLD_DELAY: f32 = 0.28;
        const SPEED_HOLD: f32 = 220.0;

        let entries = menus::children(prefix);
        let meta_id = egui::Id::unique(("menu.scroll.meta", prefix));
        let prev = ui.data(|d| d.get_temp::<MenuScrollMeta>(meta_id)).unwrap_or_default();

        // Cap every menu popup at 90% of the viewport height so long submenus stay reachable on
        // compact screens, using top/bottom vector arrows with no right-side scrollbar overlay.
        let screen_h = ui.ctx().viewport_rect().height();
        let popup_budget = if screen_h.is_finite() { (screen_h * 0.90 - 16.0).max(120.0) } else { 600.0 };
        let prev_max_offset = (prev.content_h - prev.inner_h).max(0.0);
        let can_up = prev.offset > 1.0;
        let can_down = prev_max_offset > 1.0 && prev.offset < prev_max_offset - 1.0;

        let font = egui::FontId::proportional(13.0);
        let text_max = entries
            .iter()
            .map(|(label, is_sub, _)| {
                let shown = self.tr(label).to_string();
                let pad = if *is_sub { 38.0 } else { 22.0 } + if prefix.starts_with(TOOLS) { STAR } else { 0.0 };
                ui.painter().layout_no_wrap(shown, font.clone(), PALETTE.text).size().x + pad
            })
            .fold(140.0_f32, f32::max);
        let menu_w = text_max.clamp(140.0, 360.0);
        // The popup takes its width from the longest entry at once: no first frame at the width of
        // the screen that shrinks afterwards.
        ui.set_min_width(menu_w);
        ui.set_max_width(menu_w);

        let arrows_h = (if can_up { ARROW_H + 4.0 } else { 0.0 }) + (if can_down { ARROW_H + 4.0 } else { 0.0 });
        let scroll_max_h = (popup_budget - arrows_h).max(72.0);
        let row_step = 24.0 + ui.spacing().item_spacing.y;

        let dt = ui.ctx().input(|i| i.unstable_dt).clamp(0.0, 1.0 / 30.0);
        let (mut active_dir, mut click_dir) = (0_i8, 0_i8);
        if can_up {
            let r = Self::menu_scroll_arrow(ui, menu_w, true);
            if r.is_pointer_button_down_on() {
                active_dir = -1;
            }
            if r.clicked() {
                click_dir = -1;
            }
        }

        let mut area = egui::ScrollArea::vertical()
            .id_salt(("menu.scroll", prefix))
            .max_height(scroll_max_h)
            .auto_shrink([true, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if let Some(target_y) = prev.pending_offset {
            area = area.vertical_scroll_offset(target_y);
        }
        let out = area.show(ui, |ui| {
            ui.set_min_width(menu_w);
            ui.set_max_width(menu_w);
            if prefix == TOOLS {
                self.tool_list_menu(ui, true);
                self.tool_list_menu(ui, false);
                ui.separator();
            }
            for (label, is_sub, item) in entries {
                let path = format!("{prefix}/{label}");
                if is_sub {
                    let shown = self.tr(label);
                    // The text of a submenu starts where the text of the entries does (8 px).
                    ui.scope(|ui| {
                        Self::submenu_style(ui);
                        ui.menu_button(shown, |ui| {
                            self.menu_contents(ui, &path);
                        });
                    });
                } else if let Some(item) = item {
                    self.render_menu_leaf(ui, label, item);
                }
            }
        });

        if can_down {
            let r = Self::menu_scroll_arrow(ui, menu_w, false);
            if r.is_pointer_button_down_on() {
                active_dir = 1;
            }
            if r.clicked() {
                click_dir = 1;
            }
        }

        // Single press steps by one menu item; holding the button down transitions to smooth
        // continuous scrolling after a short native-style delay.
        let mut delta = 0.0_f32;
        let mut hold_secs = 0.0_f32;
        if active_dir != 0 {
            if prev.hold_dir != active_dir {
                delta = f32::from(active_dir) * row_step;
            } else {
                hold_secs = prev.hold_secs + dt;
                if hold_secs >= HOLD_DELAY {
                    delta = f32::from(active_dir) * SPEED_HOLD * dt;
                }
            }
            ui.ctx().request_repaint();
        } else if click_dir != 0 && prev.hold_dir == 0 {
            delta = f32::from(click_dir) * row_step;
        }

        let offset = out.state.clamped_offset().y;
        let content_h = out.content_size.y;
        let inner_h = out.inner_rect.height();
        let new_max_offset = (content_h - inner_h).max(0.0);
        let pending_offset = if delta != 0.0 {
            ui.ctx().request_repaint();
            Some((offset + delta).clamp(0.0, new_max_offset))
        } else {
            None
        };
        let new_can_up = offset > 1.0;
        let new_can_down = new_max_offset > 1.0 && offset < new_max_offset - 1.0;
        if new_can_up != can_up || new_can_down != can_down {
            ui.ctx().request_repaint();
        }
        let next_meta = MenuScrollMeta { offset, content_h, inner_h, pending_offset, hold_dir: active_dir, hold_secs };
        ui.data_mut(|d| d.insert_temp(meta_id, next_meta));
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        egui::Panel::top("astrot_toolbar")
            .exact_size(t.toolbar_height)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(t.toolbar_bg).inner_margin(egui::Margin::symmetric(6, 3)))
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment(
                    [Pos2::new(r.min.x - 6.0, r.max.y + 3.0), Pos2::new(r.max.x + 6.0, r.max.y + 3.0)],
                    Stroke::new(1.0, t.toolbar_border),
                );
                // A narrow screen or a large scaling scrolls the toolbar instead of cutting the menus off.
                egui::ScrollArea::horizontal().id_salt("toolbar.scroll").auto_shrink([false, true]).show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let has_doc = self.state.active_doc().is_some();
                        let tb: Vec<(&str, &str, Action)> = menus::TOOLBAR.to_vec();
                        for (i, (icon, tip, action)) in tb.iter().enumerate() {
                            // The reference groups: home/open/save | project | undo redo | zoom | geometry
                            if *icon == "undo" {
                                self.text_menu_button(ui, "Project");
                                ui.add_space(2.0);
                            }
                            if matches!(*icon, "zoom_in" | "rotate_left") {
                                ui.add_space(2.0);
                            }
                            let needs_doc = !matches!(action, Action::Ui(UiAction::SetHome | UiAction::OpenFile));
                            let enabled = !needs_doc || has_doc;
                            // Open and Save are framed text buttons, in the style of Project.
                            let pressed = match *icon {
                                "open" => {
                                    self.open_menu_button(ui);
                                    false
                                }
                                "save" => self.text_tool_button(ui, icon, tip, enabled),
                                _ => self.icon_button(ui, icon, tip, enabled, false),
                            };
                            if pressed {
                                self.pending.push(match action {
                                    Action::Ui(a) => Pending::Ui(*a),
                                    Action::Run(c) => Pending::Run((*c).to_string()),
                                    Action::Tool(c) => Pending::OpenTool((*c).to_string()),
                                });
                            }
                            let _ = i;
                        }
                        ui.add_space(2.0);
                        self.channel_view_button(ui);
                        ui.add_space(4.0);
                        self.median_button(ui);
                        ui.add_space(3.0);
                        self.display_combo(ui);
                        ui.add_space(5.0);
                        let linked = self.state.display.linked;
                        if self.icon_button(ui, if linked { "linked" } else { "unlinked" }, "Link channels for Auto Stretch", true, false) {
                            self.state.display.linked = !linked;
                            self.renew_stretch_lock();
                        }
                        ui.add_space(5.0);
                        // Burn, invert and false colour sit at the foot of the right sidebar (see
                        // `right_strip_bottom_actions`), facing the actions of the left one.
                        self.toolbar_menu_buttons(ui);
                    });
                });
            });
    }

    /// The text buttons at the right end of the toolbar, in the order Stacking, Process, Mask,
    /// View, Settings, 6 px apart. The ones that do not fit the width of the window go
    /// behind an overflow arrow (the reference's toolbar extension button, drawn here in the text colour
    /// so it stands out), which opens them as a vertical list.
    fn toolbar_menu_buttons(&mut self, ui: &mut egui::Ui) {
        const SPACING: f32 = 6.0;
        const ARROW: &str = "\u{bb}";
        let t = PALETTE;
        Self::menu_button_style(ui);
        ui.spacing_mut().item_spacing.x = SPACING;
        // "Project" is drawn earlier, where the reference puts it (next to the undo buttons).
        let mut items: Vec<ToolbarItem> = ["Stacking", "Process", "Mask", "View"]
            .into_iter()
            .filter(|l| menus::MENU_BUTTONS.contains(l))
            .map(ToolbarItem::Menu)
            .collect();
        items.push(ToolbarItem::Settings);
        let texts: Vec<String> = items.iter().map(|it| self.tr(it.key()).to_string()).collect();
        let font = egui::TextStyle::Button.resolve(ui.style());
        let pad = 2.0 * ui.spacing().button_padding.x;
        let width_of =
            |ui: &egui::Ui, s: &str| ui.fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x) + pad;
        let widths: Vec<f32> = texts.iter().map(|s| width_of(ui, s) + SPACING).collect();
        let arrow_w = width_of(ui, ARROW) + SPACING;
        let avail = ui.available_width();
        let shown = if widths.iter().sum::<f32>() <= avail {
            items.len()
        } else {
            let mut used = arrow_w;
            widths
                .iter()
                .take_while(|w| {
                    used += **w;
                    used <= avail
                })
                .count()
        };
        for (it, text) in items.iter().zip(&texts).take(shown) {
            self.toolbar_item(ui, *it, text.clone());
        }
        if shown < items.len() {
            let r = ui.menu_button(egui::RichText::new(ARROW).strong().color(t.text), |ui| {
                ui.set_max_width(360.0);
                for (it, text) in items.iter().zip(&texts).skip(shown) {
                    match *it {
                        ToolbarItem::Menu(l) => {
                            ui.menu_button(text.clone(), |ui| {
                                self.menu_contents(ui, l);
                            });
                        }
                        ToolbarItem::Settings => {
                            if ui.add(egui::Button::new(text.clone()).frame(false)).clicked() {
                                self.pending.push(Pending::Ui(UiAction::Settings));
                                ui.close();
                            }
                        }
                    }
                }
            });
            self.note_rect("menu.overflow", r.response.rect);
            r.response.on_hover_text(crate::l10n::t("Show the hidden toolbar buttons"));
        }
    }

    /// One text button of the toolbar: a catalogue menu or Settings.
    fn toolbar_item(&mut self, ui: &mut egui::Ui, it: ToolbarItem, text: String) {
        match it {
            ToolbarItem::Menu(label) => self.text_menu_button(ui, label),
            ToolbarItem::Settings => {
                // The style of the menu buttons, hover included.
                Self::menu_button_style(ui);
                let b = ui.add(egui::Button::new(text));
                self.note_rect("menu.Settings", b.rect);
                if b.clicked() {
                    self.pending.push(Pending::Ui(UiAction::Settings));
                }
            }
        }
    }

    /// The display toggles at the foot of the right sidebar, facing the actions at the foot of
    /// the left one: burn the display stretch, invert the display, false colour.
    fn right_strip_bottom_actions(&mut self, ui: &mut egui::Ui) {
        let has_doc = self.state.active_doc().is_some();
        if self.icon_button(ui, "burn", "Burn display stretch into the image", has_doc, false) {
            self.pending.push(Pending::Ui(UiAction::BurnDisplay));
        }
        let inv = self.state.display.inverted;
        if self.icon_button(ui, "invert", "Invert display", true, inv) {
            self.state.display.inverted = !inv;
        }
        let fc = self.state.display.false_color;
        if self.icon_button(ui, "false_color", "False color", true, fc) {
            self.state.display.false_color = !fc;
        }
    }

    fn channel_view_button(&mut self, ui: &mut egui::Ui) {
        let label = match self.state.display.channel_view {
            ChannelView::Rgb => "RGB",
            ChannelView::R => "R",
            ChannelView::G => "G",
            ChannelView::B => "B",
        };
        // `subWindowActivated`: a mono view shows "Mono" on the disabled button.
        let mono = self.state.display_owner.and_then(|w| match self.state.window(w).map(|w| &w.kind) {
            Some(WindowKind::Image { doc }) => self.session.doc(*doc).map(|d| d.image.channels() != 3),
            _ => None,
        });
        // One width whatever the button shows (RGB, R, G, B or Mono).
        let width = ["RGB", "Mono"]
            .iter()
            .map(|s| {
                ui.painter()
                    .layout_no_wrap(crate::l10n::t(s).to_string(), egui::TextStyle::Button.resolve(ui.style()), Color32::WHITE)
                    .size()
                    .x
            })
            .fold(0.0f32, f32::max)
            + 2.0 * 8.0;
        let size = egui::vec2(width, 0.0);
        if mono == Some(true) {
            ui.scope(|ui| {
                ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
                let r = ui.add_enabled(false, egui::Button::new(crate::l10n::t("Mono")).min_size(size));
                self.note_rect("toolbar.channel_view", r.rect);
            });
            return;
        }
        ui.scope(|ui| {
            ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
            let button = egui::Button::new(label).min_size(size);
            let (response, _) = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
                crate::qt::menu_fit(ui, &["RGB", "0.00"]);
                for (v, l) in [(ChannelView::Rgb, "RGB"), (ChannelView::R, "R"), (ChannelView::G, "G"), (ChannelView::B, "B")] {
                    if crate::qt::menu_item(ui, self.state.display.channel_view == v, crate::l10n::t(l)).clicked() {
                        self.state.display.channel_view = v;
                        ui.close();
                    }
                }
            });
            Self::open_on_hover(ui, &response, egui::Popup::default_response_id(&response));
            let resp = response.on_hover_text(crate::l10n::t("Channel View"));
            self.note_rect("toolbar.channel_view", resp.rect);
        });
    }

    fn median_button(&mut self, ui: &mut egui::Ui) {
        // The reference target-median combo (MainWindow.cpp:895): 0.10/0.15/0.20/0.25/0.30/0.35,
        // caption and items rendered as "0.25" (QString::number(v,'f',2)); picking one sets
        // the median AND re-applies the display stretch (`viewer->setAutoStretchMedian(v)`).
        let label = format!("{:.2}", self.state.display.target_median);
        ui.scope(|ui| {
            ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
            let r = ui.menu_button(label, |ui| {
                crate::qt::menu_fit(ui, &["0.00"]);
                for v in [0.10f32, 0.15, 0.20, 0.25, 0.30, 0.35] {
                    if crate::qt::menu_item(ui, (self.state.display.target_median - v).abs() < 1e-7, format!("{v:.2}")).clicked() {
                        self.state.display.target_median = v;
                        self.state.display.mode = astrot_stretch::display::DisplayMode::AutoStretch;
                        self.state.display_mode_touched = true;
                        self.session.log(LogLevel::Info, format!("Auto Stretch with median {v:.2}"));
                        self.renew_stretch_lock();
                        ui.close();
                    }
                }
            });
            Self::open_on_hover(ui, &r.response, egui::Popup::default_response_id(&r.response));
            let resp = r.response.on_hover_text(crate::l10n::t("How bright the image becomes with the automatic stretch"));
            self.note_rect("toolbar.median", resp.rect);
        });
    }

    /// Keeps the folder of the masters for the next sessions.
    pub(crate) fn save_masters_dir(&mut self) {
        if let Err(err) = self.settings.save() {
            self.session.log(LogLevel::Warning, format!("the settings could not be saved: {err}"));
        }
    }

    /// Every image is shown with the automatic stretch of the active one, until it is turned off.
    fn toggle_stretch_lock(&mut self) {
        if self.state.stretch_lock.take().is_some() {
            self.session.log(LogLevel::Info, "Auto Stretch unlocked".to_string());
            return;
        }
        let Some(doc) = self.state.active_doc() else { return };
        let Some((params, name)) = self
            .session
            .doc(doc)
            .map(|d| (astrot_stretch::display::lock_of(&crate::viewcolor::on_screen(&d.image), &self.state.display), d.title.clone()))
        else {
            return;
        };
        self.state.display.mode = DisplayMode::AutoStretch;
        self.state.display_mode_touched = true;
        self.session.log(LogLevel::Info, format!("Auto Stretch locked on {name}"));
        self.state.stretch_lock = Some((params, name));
    }

    /// The median and the link of the channels change the locked stretch too: it is taken again
    /// from the active image.
    fn renew_stretch_lock(&mut self) {
        if self.state.stretch_lock.take().is_some() {
            self.toggle_stretch_lock();
        }
    }

    /// The display stretch, a button like RGB and the median: one width whatever mode it
    /// shows (the widest name), the name in the middle, the modes in its menu.
    fn display_combo(&mut self, ui: &mut egui::Ui) {
        let current = self.state.display.mode;
        let font = egui::TextStyle::Button.resolve(ui.style());
        let width = DisplayMode::ALL
            .iter()
            .map(|(_, l)| ui.painter().layout_no_wrap(crate::l10n::t(l).to_string(), font.clone(), Color32::WHITE).size().x)
            .fold(0.0f32, f32::max)
            + 2.0 * 8.0;
        ui.scope(|ui| {
            ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
            let lock = self.state.stretch_lock.as_ref().map(|l| l.1.clone());
            let shows_lock = lock.is_some() && current == DisplayMode::AutoStretch;
            let button = egui::Button::new(crate::l10n::t(current.label())).min_size(egui::vec2(width, 0.0)).selected(shows_lock);
            let (response, _) = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
                let mut texts: Vec<&str> = DisplayMode::ALL.iter().map(|(_, l)| crate::l10n::t(l)).collect();
                texts.push(crate::l10n::t("Lock Auto Stretch"));
                crate::qt::menu_fit(ui, &texts);
                for (m, l) in DisplayMode::ALL {
                    if crate::qt::menu_item(ui, current == m, crate::l10n::t(l)).clicked() {
                        if self.state.display.mode != m {
                            self.session.log(LogLevel::Info, format!("Display Mode changed to: {l}"));
                        }
                        self.state.display.mode = m;
                        self.state.display_mode_touched = true;
                        ui.close();
                    }
                }
                ui.separator();
                let on = self.state.stretch_lock.is_some();
                let r = ui
                    .add_enabled_ui(on || self.state.active_doc().is_some(), |ui| {
                        crate::qt::menu_item(ui, on, crate::l10n::t("Lock Auto Stretch"))
                    })
                    .inner
                    .on_hover_text(crate::l10n::t(
                        "Shows every image with the automatic stretch of the active one, so that their brightness can be compared",
                    ));
                self.note_rect("toolbar.stretch_lock", r.rect);
                if r.clicked() {
                    self.toggle_stretch_lock();
                    ui.close();
                }
            });
            Self::open_on_hover(ui, &response, egui::Popup::default_response_id(&response));
            let tip = match lock {
                Some(name) => crate::l10n::t("Auto Stretch locked on %1").replace("%1", &name),
                None => crate::l10n::t("Display Mode").to_string(),
            };
            let resp = response.on_hover_text(tip);
            self.note_rect("toolbar.display_mode", resp.rect);
        });
    }

    // ------------------------------------------------------------------ status bar

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        egui::Panel::bottom("astrot_status")
            .exact_size(t.status_height)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(t.status_bg).inner_margin(egui::Margin::symmetric(10, 2)))
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment(
                    [Pos2::new(r.min.x - 10.0, r.min.y - 2.0), Pos2::new(r.max.x + 10.0, r.min.y - 2.0)],
                    Stroke::new(1.0, t.status_border),
                );
                // The progress and the Stop button keep to the height of the bar.
                ui.spacing_mut().interact_size.y = ui.available_height();
                ui.spacing_mut().button_padding.y = 0.0;
                // Keep the 500 ms upstream tick alive between frames.
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                let now = self.time;
                let stats = self.resmon.sample(now).to_string();
                // The monitor of the resources on the right has its room first (color #999, 500 ms);
                // the progress and the pixel readout share what is left and never run under it.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.label(
                        egui::RichText::new(stats)
                            .font(egui::FontId::monospace(crate::theme::TEXT))
                            .color(egui::Color32::from_rgb(0x99, 0x99, 0x99)),
                    );
                    self.note_rect("status.monitor", r.rect);
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                        self.status_left(ui);
                    });
                });
            });
    }

    fn status_left(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        if let Some((text, fraction)) = &self.live_progress {
            ui.add(egui::ProgressBar::new(*fraction).desired_width(320.0).text(format!(
                "{} {:.2}%",
                crate::l10n::t_dyn(text),
                fraction * 100.0
            )));
            ui.separator();
        }
        if self.engine_busy() {
            self.stop_button(ui, "status.stop");
            ui.separator();
        }
        if let Some(text) = self.image_info() {
            let font = FontId::monospace(crate::theme::TEXT);
            let r = ui
                .label(egui::RichText::new(text).font(font).color(t.pixel_info_text))
                .on_hover_text(self.tr("Size, channels and depth of the active image"));
            self.note_rect("status.image", r.rect);
            ui.separator();
        }
        // The update notice: the version of a release that is waiting, or the package that is
        // ready to install.
        if let Some(banner) = crate::updates_ui::update_banner(&self.update_state) {
            let text = egui::RichText::new(banner).font(FontId::monospace(crate::theme::TEXT)).color(t.text_blue);
            let r = ui.add(egui::Label::new(text).sense(Sense::click())).on_hover_text(self.tr("Check for updates"));
            if r.clicked() {
                self.pending.push(Pending::Ui(crate::menus::UiAction::CheckForUpdates));
            }
            ui.separator();
        }
        let info = egui::RichText::new(&self.state.pixel_info).font(FontId::monospace(crate::theme::TEXT)).color(t.pixel_info_text);
        ui.add(egui::Label::new(info).truncate());
    }

    // ------------------------------------------------------------------ sidebars

    /// `VerticalButton`: the left sidebar rotates its text by -90 degrees (reads bottom to
    /// top), the right sidebar by +90 degrees (reads top to bottom).
    fn vertical_tab(&mut self, ui: &mut egui::Ui, label: &str, tip: &str, size: Vec2, checked: bool, clockwise: bool) -> bool {
        let t = PALETTE;
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        self.note_rect(&format!("tab.{label}"), rect);
        crate::qt::named(&resp, label);
        let p = ui.painter();
        if checked {
            p.rect_filled(rect, CornerRadius::ZERO, t.tab_checked);
        } else if resp.hovered() {
            p.rect_filled(rect, CornerRadius::ZERO, t.tab_hover);
        }
        let color = if checked { Color32::WHITE } else { t.tab_text };
        widgets::vertical_text(p, rect, label, FontId::proportional(13.0), color, clockwise);
        resp.on_hover_text(crate::l10n::t(tip)).clicked()
    }

    fn left_strip(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        egui::Panel::left("astrot_left_strip")
            .exact_size(t.left_strip_width)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(t.strip_bg).inner_margin(egui::Margin::symmetric(2, 5)))
            .show(ui, |ui| {
                let r = ui.max_rect();
                self.left_strip_rect = r.expand2(Vec2::new(2.0, 5.0));
                ui.painter().line_segment(
                    [Pos2::new(r.max.x + 1.5, r.min.y - 5.0), Pos2::new(r.max.x + 1.5, r.max.y + 5.0)],
                    Stroke::new(1.0, t.strip_border),
                );
                ui.vertical_centered(|ui| {
                    // The reference SidebarWidget: margins (2, 5, 2, 5), spacing 5, tabs then a stretch
                    // then the bottom actions.
                    ui.spacing_mut().item_spacing.y = 5.0;
                    for (tab, label) in [(LeftTab::Console, "Console"), (LeftTab::Header, "Header"), (LeftTab::History, "History")] {
                        let checked = self.state.left_tab == Some(tab);
                        let shown = self.tr(label);
                        if self.vertical_tab(ui, shown, shown, Vec2::new(32.0, 120.0), checked, false) {
                            // `onTabClicked`: the active tab collapses the sidebar, another tab
                            // switches the panel (and expands a collapsed sidebar).
                            self.state.left_tab = if checked { None } else { Some(tab) };
                            self.state.console_temp = false;
                        }
                    }
                    let bottom_h = 4.0 * 32.0 + 3.0 * BOTTOM_ICON_GAP;
                    let gap = (ui.available_height() - bottom_h - 5.0).max(0.0);
                    ui.add_space(gap);
                    ui.spacing_mut().item_spacing.y = BOTTOM_ICON_GAP;
                    self.sidebar_bottom_actions(ui);
                });
            });
    }

    fn right_strip(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        egui::Panel::right("astrot_right_strip")
            .exact_size(t.right_strip_width)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(t.strip_bg).inner_margin(egui::Margin::symmetric(1, 5)))
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment(
                    [Pos2::new(r.min.x - 1.5, r.min.y - 5.0), Pos2::new(r.min.x - 1.5, r.max.y + 5.0)],
                    Stroke::new(1.0, t.strip_border),
                );
                ui.vertical_centered(|ui| {
                    // The reference RightSidebarWidget: margins (2, 5, 2, 5), spacing 5, 30x100 tabs. The
                    // Script tab, hidden in the reference, is the JavaScript console of AstroT.
                    ui.spacing_mut().item_spacing.y = 5.0;
                    for (tab, label, tip) in [
                        (RightTab::Previews, "Previews", "Collapsed Views"),
                        (RightTab::Search, "Search", "Search Functions"),
                        (RightTab::Stats, "Stats", "Image Statistics"),
                        (RightTab::Script, "Script", "JavaScript Console"),
                    ] {
                        let (shown, tip) = (self.tr(label), self.tr(tip));
                        let checked = self.state.right_tab == Some(tab);
                        if self.vertical_tab(ui, shown, tip, Vec2::new(30.0, 100.0), checked, true) {
                            self.state.right_tab = if checked { None } else { Some(tab) };
                            self.search_focus = !checked && tab == RightTab::Search;
                        }
                    }
                    // A stretch, then the display toggles at the foot of the strip, as the left
                    // sidebar ends with its own actions.
                    let bottom_h = 3.0 * 28.0 + 2.0 * BOTTOM_ICON_GAP;
                    let gap = (ui.available_height() - bottom_h - 5.0).max(0.0);
                    ui.add_space(gap);
                    ui.spacing_mut().item_spacing.y = BOTTOM_ICON_GAP;
                    self.right_strip_bottom_actions(ui);
                });
            });
    }

    /// `MainWindow::showConsoleTemporarily`: opens the console and collapses it again after
    /// `seconds`, unless "Auto-open console on log" is off. A panel the user opened stays.
    pub(crate) fn show_console_temporarily(&mut self, seconds: f64) {
        if !self.settings.console_auto_open {
            return;
        }
        if self.state.left_tab.is_some() && !self.state.console_temp {
            return;
        }
        self.state.left_tab = Some(LeftTab::Console);
        self.state.console_temp = true;
        self.state.console_until = self.time + seconds;
    }

    /// `m_tempConsoleTimer`: on timeout the temporary console collapses, or waits another
    /// period while the pointer is over the sidebar (`SidebarWidget::isInteracting`).
    fn console_timer(&mut self, ctx: &egui::Context) {
        if !self.state.console_temp {
            return;
        }
        if self.state.left_tab != Some(LeftTab::Console) {
            self.state.console_temp = false;
            return;
        }
        // A long operation keeps the console open until it ends: its log is what shows it working.
        if self.engine_busy() {
            self.state.console_until = self.state.console_until.max(self.time + 2.0);
        }
        let left = self.time - self.state.console_until;
        if left < 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(-left));
            return;
        }
        let over =
            ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| self.left_strip_rect.contains(p) || self.left_panel_rect.contains(p));
        if over {
            self.state.console_until = self.time + 2.0;
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        } else {
            self.state.left_tab = None;
            self.state.console_temp = false;
        }
    }

    /// The content area of a sidebar: the reference's black background over the MDI area, the panel
    /// laid out at its full width in `content` and clipped to the animated `visible` part.
    fn sidebar_content(&mut self, ui: &mut egui::Ui, visible: Rect, content: Rect, id: &str, add: impl FnOnce(&mut Self, &mut egui::Ui)) {
        // Swallow pointer input over the panel so windows underneath do not react.
        ui.interact(visible, egui::Id::unique(("sidebar", id)), Sense::click_and_drag());
        ui.painter().rect_filled(visible, CornerRadius::ZERO, PALETTE.panel_bg);
        ui.scope_builder(egui::UiBuilder::new().max_rect(content).id_salt(("sidebar_content", id)), |ui| {
            ui.set_clip_rect(visible.intersect(ui.clip_rect()));
            add(self, ui);
        });
    }

    /// The 26 px bar at the top of a sidebar panel (`#202020`, bottom border `#1a1a1a`, margins
    /// 8 px) holding its checkbox or search box; the rest of the panel goes below it.
    fn panel_top_bar(&mut self, ui: &mut egui::Ui, rows: f32, add: impl FnOnce(&mut Self, &mut egui::Ui)) {
        let t = PALETTE;
        let full = ui.max_rect();
        let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), 26.0 * rows));
        ui.painter().rect_filled(bar, CornerRadius::ZERO, t.panel_header_bg);
        ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, t.strip_border));
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(bar.shrink2(Vec2::new(8.0, if rows > 1.0 { 2.0 } else { 0.0 }))).layout(if rows > 1.0 {
                egui::Layout::top_down(egui::Align::Min)
            } else {
                egui::Layout::left_to_right(egui::Align::Center)
            }),
            |ui| {
                if rows > 1.0 {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal_wrapped(|ui| add(self, ui));
                } else {
                    add(self, ui);
                }
            },
        );
        ui.advance_cursor_after_rect(bar);
    }

    /// A drag handle of a sidebar (`ResizeHandle`: 5 px, size-hor cursor, `#444` on hover).
    /// Returns the horizontal movement since the press while it is dragged.
    fn sidebar_handle(&mut self, ui: &mut egui::Ui, rect: Rect, id: &str) -> Option<f32> {
        let resp = ui.interact(rect, egui::Id::unique(("sidebar_handle", id)), Sense::drag());
        self.note_rect(&format!("{id}.handle"), rect);
        if resp.hovered() || resp.dragged() {
            ui.painter().rect_filled(rect, CornerRadius::ZERO, PALETTE.tab_hover);
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if !resp.dragged() {
            return None;
        }
        ui.input(|i| match (i.pointer.interact_pos(), i.pointer.press_origin()) {
            (Some(p), Some(o)) => Some(p.x - o.x),
            _ => None,
        })
    }

    fn left_panel_overlay(&mut self, ui: &mut egui::Ui, mdi: Rect) {
        if let Some(tab) = self.state.left_tab {
            self.left_shown = tab;
        }
        let full = self.state.left_width.clamp(100.0, 800.0).min((mdi.width() - 40.0).max(0.0));
        let target = if self.state.left_tab.is_some() { full } else { 0.0 };
        if self.left_drag.is_some() {
            self.left_anim.set(target);
        } else {
            self.left_anim.animate_to(target, self.time);
        }
        if self.left_anim.running(self.time) {
            ui.ctx().request_repaint();
        }
        let w = self.left_anim.value(self.time).clamp(0.0, full.max(0.0));
        if w < 0.5 {
            self.left_panel_rect = Rect::NOTHING;
            return;
        }
        let visible = Rect::from_min_size(mdi.min, Vec2::new(w, mdi.height()));
        let content = Rect::from_min_size(mdi.min, Vec2::new(full, mdi.height()));
        self.left_panel_rect = visible.expand2(Vec2::new(5.0, 0.0));
        self.note_rect("panel.left", visible);
        let tab = self.left_shown;
        self.sidebar_content(ui, visible, content, "left", |app, ui| match tab {
            LeftTab::Console => app.console_panel(ui),
            LeftTab::Header => app.header_panel(ui),
            LeftTab::History => app.history_panel(ui),
        });
        // `SidebarWidget::setExpandedWidth` from the drag: 100..800 px, applied at once.
        let handle = Rect::from_min_size(Pos2::new(visible.max.x, mdi.min.y), Vec2::new(5.0, mdi.height()));
        match self.sidebar_handle(ui, handle, "panel.left") {
            Some(dx) => {
                let start = *self.left_drag.get_or_insert(self.state.left_width);
                self.state.left_width = (start + dx).clamp(100.0, 800.0);
            }
            None => self.left_drag = None,
        }
    }

    /// Width factor of a right sidebar page (`switchToTab`: Search and Stats 1.5, Script 3).
    fn right_factor(tab: RightTab) -> f32 {
        match tab {
            // 240 px at the default width: thumbnails that can be read at a glance.
            RightTab::Previews => 240.0 / 175.0,
            RightTab::Search | RightTab::Stats => 1.5,
            RightTab::Script => 3.0,
        }
    }

    fn right_panel_overlay(&mut self, ui: &mut egui::Ui, mdi: Rect) {
        if let Some(tab) = self.state.right_tab {
            self.right_shown = tab;
        }
        let tab = self.right_shown;
        let full = (self.state.right_width * Self::right_factor(tab)).min((mdi.width() - 40.0).max(0.0));
        let target = if self.state.right_tab.is_some() { full } else { 0.0 };
        if self.right_drag.is_some() {
            self.right_anim.set(target);
        } else {
            self.right_anim.animate_to(target, self.time);
        }
        if self.right_anim.running(self.time) {
            ui.ctx().request_repaint();
        }
        let w = self.right_anim.value(self.time).max(0.0);
        if w < 0.5 {
            return;
        }
        let visible = Rect::from_min_max(Pos2::new(mdi.max.x - w, mdi.min.y), mdi.max);
        let content = Rect::from_min_size(visible.min, Vec2::new(full.max(w), mdi.height()));
        self.note_rect("panel.right", visible);
        self.sidebar_content(ui, visible, content, "right", |app, ui| match tab {
            RightTab::Previews => app.previews_panel(ui),
            RightTab::Search => app.search_panel(ui),
            RightTab::Stats => {
                egui::Frame::new().inner_margin(egui::Margin::same(8)).show(ui, |ui| app.stats_panel(ui));
            }
            RightTab::Script => app.script_panel(ui),
        });
        let handle = Rect::from_min_size(Pos2::new(visible.min.x - 5.0, mdi.min.y), Vec2::new(5.0, mdi.height()));
        match self.sidebar_handle(ui, handle, "panel.right") {
            Some(dx) => {
                let factor = Self::right_factor(tab);
                let start = *self.right_drag.get_or_insert(self.state.right_width);
                self.state.right_width = ((start * factor - dx) / factor).clamp(100.0, 800.0);
            }
            None => self.right_drag = None,
        }
    }

    /// The reference's right sidebar lists the collapsed (shaded) views: it opens on Previews when the
    /// first one is collapsed and closes again when the list empties (`addThumbnail`,
    /// `removeThumbnail`).
    fn track_collapsed_views(&mut self) {
        let n = self.state.windows.iter().filter(|w| w.shaded && matches!(w.kind, WindowKind::Image { .. })).count();
        if n != self.collapsed_views {
            if n > self.collapsed_views && n == 1 && self.state.right_tab.is_none() {
                self.state.right_tab = Some(RightTab::Previews);
            }
            if n == 0 && self.state.right_tab == Some(RightTab::Previews) {
                self.state.right_tab = None;
            }
            self.collapsed_views = n;
        }
    }

    fn console_panel(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        // The reference SidebarWidget top bar of the Console panel: the "Auto-open console on log"
        // checkbox (persisted in QSettings `Console/autoOpen`, default on).
        self.panel_top_bar(ui, 1.0, |app, ui| {
            let mut auto_open = app.settings.console_auto_open;
            let text = egui::RichText::new(app.tr("Auto-open console on log")).size(crate::theme::TEXT).color(t.status_text);
            if ui.checkbox(&mut auto_open, text).changed() {
                app.settings.console_auto_open = auto_open;
                app.settings_persist = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = egui::RichText::new(app.tr("Open Log Folder")).size(crate::theme::TEXT).color(t.status_text);
                if ui.small_button(label).on_hover_text(app.tr("Open the folder containing session log files")).clicked() {
                    app.pending.push(Pending::Ui(crate::menus::UiAction::OpenLogFolder));
                }
            });
        });
        // The read-only QTextEdit: `[HH:mm:ss]` in grey, the message in the colour of its level,
        // Consolas, a 150 px bottom margin so the last line can be scrolled up.
        let mut body = ui.available_rect_before_wrap().shrink2(Vec2::new(4.0, 0.0));
        let input_h = 26.0;
        let input_rect = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - input_h), Pos2::new(body.max.x, body.max.y - 2.0));
        body.max.y -= input_h + 2.0;
        self.console_input_row(ui, input_rect);
        let mut console_menu: Option<egui::Response> = None;
        let resp = ui
            .scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                egui::ScrollArea::vertical().id_salt("console.lines").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    let font = FontId::monospace(crate::theme::TEXT);
                    let mut runs = Vec::with_capacity(2 * self.session.log.len());
                    for line in &self.session.log {
                        let c = match line.level {
                            LogLevel::Info => t.log_info,
                            LogLevel::Success => t.log_success,
                            LogLevel::Warning => t.log_warning,
                            LogLevel::Error => t.log_error,
                            LogLevel::Action => t.text_blue,
                        };
                        runs.push((format!("[{}] ", line.stamp), Color32::GRAY));
                        runs.push((format!("{}\n", crate::l10n::t_dyn(&line.text)), c));
                    }
                    // One selectable text: a drag, Ctrl+A and Ctrl+C copy any part of the log.
                    let view = crate::qt::log_text(ui, egui::Id::unique("console.text"), &runs, font);
                    console_menu = Some(view);
                    ui.add_space(150.0);
                });
            })
            .response;
        // The QTextEdit context menu: copy the text, clear the console.
        let resp = console_menu.unwrap_or_else(|| resp.interact(Sense::click()));
        resp.context_menu(|ui| {
            crate::qt::menu_fit(ui, &[self.tr("Copy"), self.tr("Clear"), self.tr("Open Log Folder")]);
            if crate::qt::menu_item(ui, false, self.tr("Copy")).clicked() {
                // The lines as the console shows them, in the language of the interface.
                let text: String = self.session.log.iter().map(|l| format!("[{}] {}\n", l.stamp, crate::l10n::t_dyn(&l.text))).collect();
                ui.ctx().copy_text(text);
                ui.close();
            }
            if crate::qt::menu_item(ui, false, self.tr("Clear")).clicked() {
                self.pending.push(Pending::ClearConsole);
                ui.close();
            }
            ui.separator();
            if crate::qt::menu_item(ui, false, self.tr("Open Log Folder")).clicked() {
                self.pending.push(Pending::Ui(crate::menus::UiAction::OpenLogFolder));
                ui.close();
            }
        });
    }

    /// The command line under the log: any command of AstroT runs on the active image when Enter
    /// is pressed, as in the command line program; Up and Down recall the lines run before, Tab
    /// completes the name of a command, `help` lists the commands.
    fn console_input_row(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let id = egui::Id::unique("console.input");
        // Tab and the arrow keys belong to the line while it has the focus.
        let focused = ui.memory(|m| m.has_focus(id));
        let (tab, up, down) = if focused {
            ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                )
            })
        } else {
            (false, false, false)
        };
        let mut moved = false;
        if up && !self.console_history.is_empty() {
            let at = self.console_recall.map_or(self.console_history.len() - 1, |k| k.saturating_sub(1));
            self.console_recall = Some(at);
            self.console_input = self.console_history[at].clone();
            moved = true;
        }
        if down && let Some(k) = self.console_recall {
            if k + 1 < self.console_history.len() {
                self.console_recall = Some(k + 1);
                self.console_input = self.console_history[k + 1].clone();
            } else {
                self.console_recall = None;
                self.console_input.clear();
            }
            moved = true;
        }
        if tab && !self.console_input.contains(char::is_whitespace) {
            let typed = self.console_input.to_ascii_lowercase();
            let names: Vec<&'static str> =
                self.session.engine.commands().iter().map(|c| c.name).filter(|n| n.starts_with(typed.as_str())).collect();
            if let Some(first) = names.first() {
                // The longest prefix shared by every match; one match gets its space too.
                let mut common = first.len();
                for n in &names[1..] {
                    common = common.min(first.bytes().zip(n.bytes()).take_while(|(a, b)| a == b).count());
                }
                self.console_input = first[..common].to_string();
                if names.len() == 1 {
                    self.console_input.push(' ');
                } else if common == typed.len() {
                    self.session.log(LogLevel::Info, names.join(" "));
                }
                moved = true;
            }
        }
        let mut enter = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(egui::RichText::new(">").monospace().color(PALETTE.status_text));
                let mut line = std::mem::take(&mut self.console_input);
                let mut out = egui::TextEdit::singleline(&mut line)
                    .id(id)
                    .font(FontId::monospace(crate::theme::TEXT))
                    .hint_text(self.tr("Type a command and press Enter (help lists the commands)"))
                    .desired_width(f32::INFINITY)
                    .show(ui);
                if moved {
                    let end = egui::text::CCursor::new(line.chars().count());
                    out.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                    out.state.store(ui.ctx(), id);
                }
                enter = ui.input(|i| i.key_pressed(egui::Key::Enter)) && (focused || out.response.lost_focus());
                <egui::Response as Clone>::clone(&out.response).on_hover_text(self.tr(
                    "Runs a command of AstroT on the active image. Up and Down recall the previous lines, Tab completes the command name.",
                ));
                self.console_input = line;
            });
        });
        if enter {
            let line = self.console_input.trim().to_string();
            self.console_input.clear();
            self.console_recall = None;
            ui.memory_mut(|m| m.request_focus(id));
            if !line.is_empty() {
                if self.console_history.last() != Some(&line) {
                    self.console_history.push(line.clone());
                }
                self.pending.push(Pending::ExecLine(line));
            }
        }
    }

    /// `HeaderPanel` (left sidebar): margins 5, the "Filter FITS keys..." box that keeps
    /// the cards whose key, value or comment contains the text, and the read-only Key / Value /
    /// Comment table with alternating rows and whole-row selection (`#0055aa`). "Copy Selected" in
    /// the context menu and Ctrl+C copy the selected cards as `KEY = value / comment` lines.
    fn header_panel(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        let body = ui.available_rect_before_wrap().shrink(5.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let mut filter = std::mem::take(&mut self.header_filter);
            let r = ui.add(
                egui::TextEdit::singleline(&mut filter)
                    .hint_text(self.tr("Filter FITS keys..."))
                    .background_color(Color32::from_rgb(0x33, 0x33, 0x33))
                    .text_color(Color32::WHITE)
                    .margin(egui::Margin::same(4))
                    .desired_width(f32::INFINITY),
            );
            if r.changed() {
                self.header_selected.clear();
            }
            self.header_filter = filter;
            let needle = self.header_filter.trim().to_lowercase();
            let doc = self.state.active_doc();
            if doc != self.header_doc {
                self.header_doc = doc;
                self.header_selected.clear();
            }
            let rows: Vec<(usize, String, String, String)> = doc
                .and_then(|d| self.session.doc(d))
                .map(|d| {
                    d.image
                        .meta
                        .cards
                        .iter()
                        .enumerate()
                        .map(|(i, card)| (i, card.key.clone(), card_value(&card.value), card.comment.clone()))
                        .filter(|(_, k, v, c)| {
                            needle.is_empty()
                                || k.to_lowercase().contains(&needle)
                                || v.to_lowercase().contains(&needle)
                                || c.to_lowercase().contains(&needle)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let copy = |rows: &[(usize, String, String, String)], selected: &std::collections::BTreeSet<usize>| -> String {
                rows.iter()
                    .filter(|(i, ..)| selected.contains(i))
                    .map(|(_, k, v, c)| if c.is_empty() { format!("{k} = {v}\n") } else { format!("{k} = {v} / {c}\n") })
                    .collect()
            };
            let frame =
                egui::Frame::NONE.fill(Color32::from_rgb(0x22, 0x22, 0x22)).stroke(Stroke::new(1.0, Color32::from_rgb(0x44, 0x44, 0x44)));
            let table = frame
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    let font = FontId::proportional(crate::theme::TEXT);
                    let key_w = rows
                        .iter()
                        .map(|(_, k, ..)| k.clone())
                        .chain([self.tr("Key").to_string()])
                        .map(|k| ui.painter().layout_no_wrap(k, font.clone(), Color32::WHITE).size().x)
                        .fold(40.0f32, f32::max)
                        + 8.0;
                    let rest = ((ui.available_width() - key_w) / 2.0).max(40.0);
                    let widths = [key_w, rest, rest];
                    // Header row (`#333`, `#eee`, padding 4, border `#444`).
                    let (hr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
                    let mut x = hr.min.x;
                    for (k, label) in [self.tr("Key"), self.tr("Value"), self.tr("Comment")].into_iter().enumerate() {
                        let cell = Rect::from_min_size(Pos2::new(x, hr.min.y), Vec2::new(widths[k], hr.height()));
                        ui.painter().rect_filled(cell, CornerRadius::ZERO, Color32::from_rgb(0x33, 0x33, 0x33));
                        ui.painter().rect_stroke(
                            cell,
                            CornerRadius::ZERO,
                            Stroke::new(1.0, Color32::from_rgb(0x44, 0x44, 0x44)),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            cell.left_center() + Vec2::new(4.0, 0.0),
                            Align2::LEFT_CENTER,
                            crate::l10n::t(label),
                            font.clone(),
                            Color32::from_rgb(0xee, 0xee, 0xee),
                        );
                        x += widths[k];
                    }
                    let (shift, command) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
                    egui::ScrollArea::vertical().id_salt("header.body").auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (n, (i, k, v, c)) in rows.iter().enumerate() {
                            // Word-wrapped cells, the row as tall as its tallest cell.
                            let galleys: Vec<_> = [k, v, c]
                                .iter()
                                .enumerate()
                                .map(|(col, s)| {
                                    ui.painter().layout((*s).clone(), font.clone(), Color32::from_rgb(0xdd, 0xdd, 0xdd), widths[col] - 8.0)
                                })
                                .collect();
                            let h = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max) + 8.0;
                            let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
                            let selected = self.header_selected.contains(i);
                            let bg = if selected {
                                t.tab_checked
                            } else if n % 2 == 1 {
                                Color32::from_rgb(0x2a, 0x2a, 0x2a)
                            } else {
                                Color32::from_rgb(0x22, 0x22, 0x22)
                            };
                            ui.painter().rect_filled(row, CornerRadius::ZERO, bg);
                            let mut x = row.min.x;
                            for (col, g) in galleys.into_iter().enumerate() {
                                let cell = Rect::from_min_size(Pos2::new(x, row.min.y), Vec2::new(widths[col], h));
                                ui.painter().rect_stroke(
                                    cell,
                                    CornerRadius::ZERO,
                                    Stroke::new(1.0, Color32::from_rgb(0x44, 0x44, 0x44)),
                                    egui::StrokeKind::Inside,
                                );
                                ui.painter().galley(cell.min + Vec2::new(4.0, 4.0), g, Color32::from_rgb(0xdd, 0xdd, 0xdd));
                                x += widths[col];
                            }
                            if resp.clicked() || resp.secondary_clicked() && !selected {
                                if command {
                                    if !self.header_selected.remove(i) {
                                        self.header_selected.insert(*i);
                                    }
                                } else if shift && let Some(&anchor) = self.header_selected.iter().next() {
                                    let (a, b) = (anchor.min(*i), anchor.max(*i));
                                    self.header_selected.extend(rows.iter().map(|r| r.0).filter(|j| (a..=b).contains(j)));
                                } else {
                                    self.header_selected.clear();
                                    self.header_selected.insert(*i);
                                }
                            }
                        }
                    });
                })
                .response;
            let text = copy(&rows, &self.header_selected);
            table.interact(Sense::click()).context_menu(|ui| {
                crate::qt::menu_fit(ui, &[self.tr("Copy Selected")]);
                if crate::qt::menu_item(ui, false, self.tr("Copy Selected")).clicked() {
                    if !text.is_empty() {
                        ui.ctx().copy_text(text.clone());
                    }
                    ui.close();
                }
            });
            let hovered = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| body.contains(p));
            // Ctrl+C reaches the window as the Copy event of the system (or as the key itself).
            let copy_pressed = ui.input_mut(|i| {
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::C)
            });
            if hovered && !text.is_empty() && copy_pressed {
                ui.ctx().copy_text(text);
            }
        });
    }

    /// `HistoryPanel` (left sidebar): a plain list with alternating row colors; the
    /// first entry is "[Initial State]", followed by the applied operations (current state in
    /// bold and selected) and the redoable entries in reverse order below it. Clicking a row
    /// jumps the image to that history state (undo towards the top, redo towards the bottom).
    fn history_panel(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        let Some(id) = self.state.active_doc() else {
            ui.label(egui::RichText::new(crate::l10n::t("No image selected.")).color(t.status_text));
            return;
        };
        let Some(doc) = self.session.doc(id) else { return };
        let applied = applied_steps(doc);
        let any = applied.iter().any(|h| crate::bundles::step_of_history(h).is_some());
        let stepped = !doc.undo.is_empty();
        let mut compare: Option<(usize, Option<usize>)> = None;
        let mut ask: Option<Pending> = None;
        let restorable = doc.replaced.is_some();
        let (row, undone) = (doc.undo.len(), doc.redo.len());
        // What the step chosen in the list allows: change its settings, take it out.
        let (edit, remove) = if self.engine_busy() || self.replay.is_some() {
            let wait = self.tr("Wait for the end of the operation in progress.").to_string();
            (Some(wait.clone()), Some(wait))
        } else if row == 0 {
            let choose = self.tr("Choose a step in the list first.").to_string();
            (Some(choose.clone()), Some(choose))
        } else {
            (crate::historyedit::uneditable(&self.session, doc, row), crate::historyedit::blocked(&self.session, doc, row))
        };
        let font = FontId::proportional(crate::theme::TEXT);
        let width: f32 = ["Save as Script...", "Compare...", "Apply to a Folder..."]
            .iter()
            .map(|b| {
                let text = ui.painter().layout_no_wrap(self.tr(b).to_string(), font.clone(), Color32::WHITE);
                text.size().x + 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x
            })
            .sum();
        let rows = if width + 16.0 > ui.max_rect().width() { 2.0 } else { 1.0 };
        self.panel_top_bar(ui, rows, |app, ui| {
            let text = egui::RichText::new(app.tr("Save as Script...")).size(crate::theme::TEXT);
            let r = ui
                .add_enabled(any, egui::Button::new(text))
                .on_hover_text(app.tr("Saves the steps of the history as a JavaScript file: the Script Console runs it on another image"));
            let r = r.on_disabled_hover_text(app.tr("The history has no step with its settings yet."));
            app.note_rect("history.save_script", r.rect);
            if r.clicked() {
                app.save_history_script(id);
            }
            let text = egui::RichText::new(app.tr("Compare...")).size(crate::theme::TEXT);
            let r = ui.add_enabled(stepped || undone > 0, egui::Button::new(text)).on_hover_text(
                app.tr("Shows the image before its last step beside the image of now; with an earlier step chosen in the list, that state beside the last one"),
            );
            let r = r.on_disabled_hover_text(app.tr("The history has no steps yet."));
            app.note_rect("history.compare", r.rect);
            if r.clicked() {
                let now = app.session.doc(id).map_or(0, |d| d.current_step());
                compare = Some(if undone > 0 { (now, Some(now + undone)) } else { (now.saturating_sub(1), None) });
            }
            let text = egui::RichText::new(app.tr("Apply to a Folder...")).size(crate::theme::TEXT);
            let r = ui
                .add_enabled(any, egui::Button::new(text))
                .on_hover_text(app.tr("Opens Batch Processing with these steps: they run on every image of a folder"));
            let r = r.on_disabled_hover_text(app.tr("The history has no step with its settings yet."));
            app.note_rect("history.batch", r.rect);
            if r.clicked() {
                app.open_batch(Some(id));
            }
        });
        if row + undone > 0 {
            // the same left edge as the buttons above
            let left = egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 2, bottom: 4 });
            left.show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let change = "Opens the tool of the step chosen in the list, with the values it had. When you press Apply, a question asks what to do with the steps after it";
                    let remove_tip = "Takes the step chosen in the list out of the image and makes the ones after it again, with the settings they had";
                    let copy = "Opens a copy of the image as it was at the step chosen in the list, to try something else. This image keeps its history";
                    let items = [
                        ("Change the Settings...", "edit", &edit, change, Pending::EditStep { doc: id, step: row }),
                        ("Remove this Step", "remove", &remove, remove_tip, Pending::RemoveStep { doc: id, step: row }),
                        ("New Image from this State", "copy", &None, copy, Pending::CopyStep { doc: id, row }),
                    ];
                    for (label, name, why, tip, action) in items {
                        let r = ui.add_enabled(why.is_none(), egui::Button::new(self.tr(label)));
                        self.note_rect(&format!("history.{name}"), r.rect);
                        let r = match why {
                            Some(why) => r.on_disabled_hover_text(why),
                            None => r.on_hover_text(self.tr(tip)),
                        };
                        if r.clicked() {
                            ask = Some(action);
                        }
                    }
                })
            });
        }
        if let Some(e) = self.history_edit.filter(|e| e.doc == id) {
            ui.add(
                egui::Label::new(t_step("Step %1 is open in its window: Apply changes it and asks about the ones after it.", e.step))
                    .wrap(),
            );
        } else if restorable {
            let r = ui
                .button(self.tr("Undo the Change of the History"))
                .on_hover_text(self.tr("Puts back the steps as they were before the last change of the history"));
            self.note_rect("history.restore", r.rect);
            if r.clicked() {
                ask = Some(Pending::RestoreSteps { doc: id });
            }
        }
        if self.session.doc(id).is_some_and(crate::session::history_full) {
            let text = egui::RichText::new(self.tr("There is no more room for the history: the next step removes the oldest one."));
            let note = |ui: &mut egui::Ui| {
                // the panel clips what passes its edge
                ui.set_max_width((ui.available_width().min(ui.clip_rect().right() - ui.cursor().left()) - 8.0).max(100.0));
                ui.add(egui::Label::new(text.color(t.log_warning)).wrap())
            };
            let r = egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 2)).show(ui, note).inner.on_hover_text(
                self.tr("The steps of large images go to temporary files on the disk when the memory is full, and the disk has no room for them: at least 10 GB always stay free. Free some space, or save a copy of the image to keep this state."),
            );
            self.note_rect("history.full", r.rect);
        }
        let Some(doc) = self.session.doc(id) else { return };
        // Row index of the current state: 0 = initial state, 1..=undo = applied operations.
        let current = doc.undo.len();
        let redoable: Vec<String> = doc.redo.iter().rev().map(|s| s.entry.clone().unwrap_or_else(|| s.label.clone())).collect();
        let mut rects = Vec::new();
        // the rows start and end where the buttons above do
        let list = egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 0));
        egui::ScrollArea::vertical().id_salt("history.list").auto_shrink([false, false]).show(ui, |ui| {
            list.show(ui, |ui| {
                ui.set_width(ui.available_width().min(ui.clip_rect().right() - ui.cursor().left() - 8.0).max(60.0));
                ui.spacing_mut().item_spacing.y = 2.0;
                let mut draw_row = |ui: &mut egui::Ui, index: usize, text: &str| {
                    // QListWidget `setAlternatingRowColors(true)`.
                    if index % 2 == 1 {
                        let r = ui.available_rect_before_wrap();
                        let text_h = ui.fonts_mut(|f| f.row_height(&FontId::proportional(crate::theme::TEXT)));
                        let stripe = Rect::from_min_size(r.min, Vec2::new(r.width(), (text_h + 6.0).max(crate::qt::ROW_H)));
                        ui.painter().rect_filled(stripe, CornerRadius::same(crate::qt::RADIUS), t.alt_row);
                    }
                    let is_current = index == current;
                    let (shown, details) = history_label(text);
                    let label = egui::RichText::new(shown).font(FontId::proportional(crate::theme::TEXT)).color(t.console_text);
                    let label = if is_current { label.strong() } else { label };
                    let resp = crate::qt::list_row(ui, is_current, label);
                    let resp = match details {
                        Some(tip) => resp.on_hover_text(tip),
                        None => resp,
                    };
                    rects.push(resp.rect);
                    if resp.clicked() {
                        if index < current {
                            self.pending.push(Pending::JumpHistory { doc: id, steps: current - index });
                        } else if index > current {
                            self.pending.push(Pending::RedoHistory { doc: id, steps: index - current });
                        }
                    }
                };
                draw_row(ui, 0, &first_state(doc));
                for (i, h) in applied.iter().enumerate() {
                    draw_row(ui, i + 1, h);
                }
                for (j, h) in redoable.iter().enumerate() {
                    draw_row(ui, current + 1 + j, h);
                }
            })
        });
        for (i, r) in rects.into_iter().enumerate() {
            self.note_rect(&format!("history.step.{i}"), r);
        }
        self.pending.extend(ask);
        if let Some((step, with)) = compare {
            self.open_compare_step(id, step, with);
        }
    }

    /// The Save dialog for the history of the image `doc` as a script; without dialogs (the
    /// headless host and the tests) the script goes beside the working folder of the session.
    fn save_history_script(&mut self, doc: u64) {
        let Some(d) = self.session.doc(doc) else { return };
        let stem = Some(crate::filedlg::name_for(&d.title)).filter(|s| !s.is_empty()).unwrap_or_else(|| "image".into());
        let text = history_script(&d.title, &applied_steps(d));
        let name = format!("{stem}_history.js");
        if !self.native_dialogs {
            let path = self.session.engine.cwd.join(&name).to_string_lossy().into_owned();
            self.write_history_script(&path, &text);
            return;
        }
        if self.file_sheet.is_some() {
            return;
        }
        let shown = crate::filedlg::save_as_format(crate::l10n::t("Save as Script..."), &name, crate::l10n::t("JavaScript files"), "js");
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                if let Some(path) = chosen.into_iter().next() {
                    app.write_history_script(&path, &text);
                }
            }),
        );
    }

    fn write_history_script(&mut self, path: &str, text: &str) {
        match astrot_core::atomic::save(path, text) {
            Ok(()) => self.session.log(LogLevel::Info, format!("History saved as a script: {path}")),
            Err(e) => self.session.log(LogLevel::Error, format!("Cannot save the script {path}: {e}")),
        }
    }

    /// The taskbar entry flashes (the Dock icon bounces on macOS) when a task of at least
    /// [`ATTENTION_AFTER`] seconds ends while AstroT is in the background.
    fn attention_after_work(&mut self, ctx: &egui::Context) {
        let busy = self.engine_busy() || self.anim.busy();
        match (self.busy_since, busy) {
            (None, true) => self.busy_since = Some(self.time),
            (Some(start), false) => {
                self.busy_since = None;
                let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
                if self.time - start >= ATTENTION_AFTER && !focused {
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
                    self.attention_requests += 1;
                }
            }
            _ => {}
        }
    }

    /// Files and folders dropped on the window: images open in the background, a folder becomes
    /// the folder of the frames of the frame window on top (Stacking, Calibration, Registration,
    /// Planet Stacking, Live Stacking).
    pub(crate) fn drop_paths(&mut self, paths: Vec<std::path::PathBuf>) {
        let (folders, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_dir());
        let is_project = |p: &&std::path::PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("astrotproj"));
        if let Some(project) = files.iter().find(is_project) {
            self.open_file(&project.to_string_lossy());
            return;
        }
        let images: Vec<std::path::PathBuf> = files.into_iter().filter(|p| crate::loader::accepts(p)).collect();
        if !images.is_empty() {
            self.loader.start(images, self.repaint.as_ref());
        }
        let Some(folder) = folders.first() else { return };
        let target = self.state.windows.iter().rev().find(|w| {
            !w.shaded
                && matches!(
                    w.kind,
                    WindowKind::Stacking(_)
                        | WindowKind::Registration(_)
                        | WindowKind::Preprocessing(_)
                        | WindowKind::PlanetStacking(_)
                        | WindowKind::LiveStack(_)
                        | WindowKind::Nights(_)
                        | WindowKind::SortFrames(_)
                        | WindowKind::LightCurve(_)
                        | WindowKind::Moving(_)
                )
        });
        let Some(window) = target.map(|w| w.id) else {
            // no window waits for frames: the one that says what they are
            let window = self.open_sort_frames();
            self.sort_folder(window, &folder.to_string_lossy());
            return;
        };
        let path = folder.to_string_lossy().into_owned();
        if matches!(self.state.window(window).map(|w| &w.kind), Some(WindowKind::Nights(_))) {
            folders.iter().for_each(|f| self.add_nights(window, &f.to_string_lossy()));
            self.state.activate(window);
            return;
        }
        if matches!(self.state.window(window).map(|w| &w.kind), Some(WindowKind::SortFrames(_))) {
            self.sort_folder(window, &path);
        } else if matches!(self.state.window(window).map(|w| &w.kind), Some(WindowKind::LightCurve(_))) {
            self.light_folder(window, &path);
        } else if matches!(self.state.window(window).map(|w| &w.kind), Some(WindowKind::Moving(_))) {
            self.moving_folder(window, &path);
        } else {
            self.set_frames_folder(window, path);
        }
        self.state.activate(window);
    }

    /// The folder of the frames of the window `window`, as its Folder button sets it.
    fn set_frames_folder(&mut self, window: u64, path: String) {
        let work = self.step_dir_of(&path);
        match self.state.window_mut(window).map(|w| &mut w.kind) {
            Some(WindowKind::Stacking(f)) => {
                // the result follows the folder, unless it was sent somewhere else
                if f.output == crate::seqtools::StackingForm::result_of(&f.folder) {
                    f.output = crate::seqtools::StackingForm::result_of(&path);
                }
                (f.folder, f.work) = (path, work);
                f.scan();
            }
            Some(WindowKind::Registration(f)) => {
                (f.folder, f.output_dir) = (path, work);
                f.scan();
            }
            Some(WindowKind::Preprocessing(f)) => {
                f.lights_folder = path;
                f.lights.clear();
            }
            Some(WindowKind::PlanetStacking(f)) => {
                f.folder = path;
                f.scan();
            }
            Some(WindowKind::LiveStack(f)) => f.folder = path,
            _ => {}
        }
    }

    /// `RightSidebarWidget` Previews page: the "Hide minimized views" top bar (persisted
    /// in QSettings `RightSidebar/hideMinimizedViews`; checked, the collapsed sub-windows also
    /// leave the MDI area) and one `ThumbnailItem` per collapsed view in creation order: a
    /// thumbnail (4:3, the width of the panel, at least 200x150) with a black 1 px border, the elided title (10 px, `#ccc`) below it,
    /// `#333` rounded hover, a click restores and activates the view.
    fn previews_panel(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        self.panel_top_bar(ui, 1.0, |app, ui| {
            let mut hide_min = app.settings.hide_minimized_views;
            let text = egui::RichText::new(app.tr("Hide minimized views")).size(crate::theme::TEXT).color(t.status_text);
            // A narrow panel cuts the text, the pointer shows it whole.
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            if ui.checkbox(&mut hide_min, text).on_hover_text(app.tr("Hide minimized views")).changed() {
                app.settings.hide_minimized_views = hide_min;
                app.settings_persist = true;
            }
        });
        let wins: Vec<(u64, String)> = self
            .state
            .windows
            .iter()
            .filter(|w| w.shaded && matches!(w.kind, WindowKind::Image { .. }))
            .map(|w| (w.id, w.title.clone()))
            .collect();
        let mut wins = wins;
        wins.sort_by_key(|(id, _)| *id);
        egui::ScrollArea::vertical().id_salt("previews.list").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            // The thumbnail fills the width of the panel in a 4:3 box, at least 200x150.
            let thumb_w = (ui.available_width() - 8.0).max(200.0);
            let thumb_h = (thumb_w * 0.75).round();
            for (id, title) in wins {
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0 + thumb_h + 3.0 + 18.0 + 4.0), Sense::click());
                self.note_rect(&format!("previews.{id}"), rect);
                crate::qt::named(&resp, &title);
                if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(0x33, 0x33, 0x33));
                }
                let thumb = Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::new(rect.width() - 8.0, thumb_h));
                if let Some(vt) = self.textures.get(&id) {
                    let [iw, ih] = vt.image_size;
                    let s = (thumb.width() / iw as f32).min(thumb_h / ih as f32);
                    let r = Rect::from_center_size(thumb.center(), Vec2::new(iw as f32 * s, ih as f32 * s));
                    let flip = match self.state.window(id).map(|w| &w.kind) {
                        Some(WindowKind::Image { doc }) => self.session.doc(*doc).is_some_and(|d| !d.image.meta.display_top_down),
                        _ => false,
                    };
                    ui.painter().image(vt.tex.id(), r, crate::theme::image_uv(!flip), Color32::WHITE);
                }
                ui.painter().rect_stroke(thumb, CornerRadius::ZERO, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Inside);
                let label = Rect::from_min_size(Pos2::new(rect.min.x + 4.0, thumb.max.y + 3.0), Vec2::new(rect.width() - 8.0, 18.0));
                let elided = crate::qt::elide_in(ui.painter(), &title, FontId::proportional(crate::theme::TEXT), thumb.width() - 4.0);
                ui.painter().text(label.center(), Align2::CENTER_CENTER, elided, FontId::proportional(crate::theme::TEXT), t.tab_text);
                if resp.on_hover_text(crate::l10n::t(&title)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    if self.state.window(id).is_some_and(|w| w.shaded) {
                        self.state.toggle_shade(id);
                    }
                    self.state.activate(id);
                }
            }
            ui.add_space(8.0);
        });
    }

    /// `RightSidebarWidget` Search page: the search box in the top bar (`#333`, border
    /// `#555`, 11 px, "Search functions...") and every menu action sorted alphabetically, one flat
    /// left-aligned button per row (padding 6/10, `#ccc`, `#3a3a3a` bottom line, `#444` hover).
    fn search_panel(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        self.panel_top_bar(ui, 1.0, |app, ui| {
            let hint = app.tr("Search functions...").to_string();
            let edit = egui::TextEdit::singleline(&mut app.state.search)
                .hint_text(hint)
                .font(FontId::proportional(crate::theme::TEXT))
                .background_color(Color32::from_rgb(0x33, 0x33, 0x33))
                .desired_width(f32::INFINITY);
            let r = ui.add(edit);
            app.note_rect("search.input", r.rect);
            if app.search_focus {
                r.request_focus();
                app.search_focus = false;
            }
        });
        let q = self.state.search.trim().to_lowercase();
        let lang = self.settings.language;
        let mut items: Vec<(String, &'static menus::MenuItem)> = menus::MENU
            .iter()
            .map(|item| {
                let raw = menus::leaf(item.path);
                (crate::l10n::tr(lang, raw).to_string(), item)
            })
            .filter(|(shown, item)| {
                q.is_empty()
                    || shown.to_lowercase().contains(&q)
                    || menus::leaf(item.path).to_lowercase().contains(&q)
                    || item.path.to_lowercase().contains(&q)
            })
            .collect();
        items.sort_by_key(|(label, _)| label.to_lowercase());
        items.dedup_by_key(|(label, _)| label.to_lowercase());
        egui::ScrollArea::vertical().id_salt("search.results").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            for (label, item) in items {
                let galley = ui.painter().layout(label, FontId::proportional(crate::theme::TEXT), t.tab_text, ui.available_width() - 20.0);
                let h = galley.size().y + 12.0;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::ZERO, t.tab_hover);
                }
                ui.painter().galley(Pos2::new(rect.min.x + 10.0, rect.min.y + 6.0), galley, t.tab_text);
                ui.painter().line_segment(
                    [rect.left_bottom() - Vec2::new(0.0, 0.5), rect.right_bottom() - Vec2::new(0.0, 0.5)],
                    Stroke::new(1.0, Color32::from_rgb(0x3a, 0x3a, 0x3a)),
                );
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_ui(|ui| {
                    let mut parts: Vec<&str> = Vec::new();
                    let mut rest = item.path;
                    while let Some((head, tail)) = menus::split_level(rest) {
                        parts.push(crate::l10n::tr(lang, head));
                        rest = tail;
                    }
                    parts.push(crate::l10n::tr(lang, rest));
                    ui.label(parts.join(" / "));
                });
                if resp.clicked() {
                    self.pending.push(Pending::Menu(item));
                }
            }
            ui.add_space(8.0);
        });
    }

    /// Qt `QString::number(v, 'e', prec)`: mantissa with `prec` decimals and a
    /// signed exponent of at least two digits (Rust prints `e3`, Qt `e+03`).
    fn qt_scientific(v: f64, prec: usize) -> String {
        let s = format!("{v:.prec$e}");
        let Some(pos) = s.find('e') else { return s };
        let (mant, exp) = (&s[..pos], &s[pos + 1..]);
        let (sign, digits) = if let Some(d) = exp.strip_prefix('-') { ("-", d) } else { ("+", exp) };
        let digits = if digits.len() == 1 { format!("0{digits}") } else { digits.to_string() };
        format!("{mant}e{sign}{digits}")
    }

    /// `ImageStatsWidget` as the Stats tab of the right sidebar: the same
    /// status row, the same four sections with the same 24 labels and number
    /// formats, and the bottom-pinned "Calculate Statistics" button. The values
    /// come from `astrot_engine::`panel_stats`` (a port of the upstream
    /// pipeline) and are cached per document like the upstream
    /// `m_statsCache[subWindow]`.
    fn stats_panel(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        let active = self.state.active_doc();

        // Click on the button of the previous frame is handled here so the
        // freshly computed values render in this same frame.
        if self.pending_stats_calc.take().is_some()
            && let Some(id) = active
            && let Some(doc) = self.session.doc(id)
        {
            let (stats, status) = astrot_engine::tstar_panel_stats(&doc.image);
            self.stats_cache = Some((id, Box::new(stats), status));
        }

        let cached: Option<&(u64, Box<astrot_engine::PanelStats>, astrot_engine::PanelStatus)> =
            active.and_then(|id| self.stats_cache.as_ref().filter(|c| c.0 == id));
        let status: &'static str = if cached.is_some() { "Status: Cached" } else { "Status: Ready" };
        ui.label(egui::RichText::new(crate::l10n::t(status)).color(t.status_text).size(crate::theme::TEXT));
        ui.add_space(4.0);

        let body = ui.available_rect_before_wrap();
        // The button and the space before it.
        let btn_h = crate::qt::text_bar(ui, ui.spacing().button_padding.y).max(22.0);
        egui::ScrollArea::vertical()
            .id_salt("stats_scroll")
            .max_height((body.height() - btn_h - 4.0 - 2.0 * ui.spacing().item_spacing.y).max(40.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let section = |ui: &mut egui::Ui, title: &str| {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(crate::l10n::t(title)).strong().size(crate::theme::TEXT).color(Color32::WHITE));
                };
                let row = |ui: &mut egui::Ui, text: String| {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(text).size(crate::theme::TEXT).color(t.status_text));
                    });
                };
                let s = cached.map(|c| &*c.1);
                let num = |f: fn(&astrot_engine::PanelStats) -> f64, prec: usize| {
                    s.map(|x| format!("{:.*}", prec, f(x))).unwrap_or_else(|| "N/A".to_string())
                };
                let int = |f: fn(&astrot_engine::PanelStats) -> usize| s.map(|x| f(x).to_string()).unwrap_or_else(|| "N/A".to_string());

                section(ui, "Global Statistics");

                row(ui, format!("{} {}", crate::l10n::t("Median:"), num(|x| x.global_median, 4)));
                row(ui, format!("{} {}", crate::l10n::t("Mean:"), num(|x| x.global_mean, 4)));
                row(ui, format!("{} {}", crate::l10n::t("Min:"), num(|x| x.global_min, 4)));
                row(ui, format!("{} {}", crate::l10n::t("Max:"), num(|x| x.global_max, 4)));
                row(ui, format!("{} {}", crate::l10n::t("StdDev:"), num(|x| x.global_stddev, 4)));
                row(ui, format!("{} {}", crate::l10n::t("MAD:"), num(|x| x.global_mad, 4)));
                row(ui, format!("{} {}", crate::l10n::t("AvgDev:"), num(|x| x.global_avgdev, 4)));
                row(
                    ui,
                    format!(
                        "{} {}",
                        crate::l10n::t("Noise Estimate:"),
                        s.map(|x| Self::qt_scientific(x.global_noise, 3)).unwrap_or_else(|| "N/A".to_string())
                    ),
                );

                section(ui, "Stellar Profile");
                row(ui, format!("{} {}", crate::l10n::t("Stars:"), int(|x| x.stars_count)));
                row(ui, format!("{} {} px", crate::l10n::t("Median FWHM:"), num(|x| x.median_fwhm, 2)));
                row(ui, format!("{} {} px", crate::l10n::t("Mean FWHM:"), num(|x| x.mean_fwhm, 2)));
                row(ui, format!("{} {} px", crate::l10n::t("Min FWHM:"), num(|x| x.min_fwhm, 2)));
                row(ui, format!("{} {} px", crate::l10n::t("Max FWHM:"), num(|x| x.max_fwhm, 2)));
                row(ui, format!("{} {} px", crate::l10n::t("StdDev FWHM:"), num(|x| x.stddev_fwhm, 2)));
                row(ui, format!("{} {}", crate::l10n::t("Best Fit Profile:"), s.map(|x| x.best_profile.as_str()).unwrap_or("N/A")));
                row(ui, format!("{} {} px", crate::l10n::t("Best FWHM:"), num(|x| x.best_fwhm, 2)));

                section(ui, "Stellar Shape");
                row(ui, format!("{} {}", crate::l10n::t("Mean Roundness:"), num(|x| x.mean_roundness, 2)));
                row(ui, format!("{} {}", crate::l10n::t("Min Roundness:"), num(|x| x.min_roundness, 2)));
                row(ui, format!("{} {}", crate::l10n::t("Max Roundness:"), num(|x| x.max_roundness, 2)));
                row(ui, format!("{} {}", crate::l10n::t("StdDev Roundness:"), num(|x| x.stddev_roundness, 2)));

                section(ui, "Photometry & Background");
                row(ui, format!("{} {}", crate::l10n::t("Mean Background:"), num(|x| x.mean_background, 4)));
                row(ui, format!("{} {}", crate::l10n::t("Mean Flux:"), num(|x| x.mean_flux, 2)));
                row(ui, format!("{} {}", crate::l10n::t("Max Peak:"), num(|x| x.max_peak, 4)));
                row(ui, format!("{} {}", crate::l10n::t("Saturated Stars:"), int(|x| x.saturated_count)));
                row(ui, format!("{} {}", crate::l10n::t("Mean RMSE:"), num(|x| x.mean_rmse, 4)));
                row(
                    ui,
                    format!(
                        "{} {}",
                        crate::l10n::t("Best Flux:"),
                        s.map(|x| Self::qt_scientific(x.best_flux, 2)).unwrap_or_else(|| "N/A".to_string())
                    ),
                );
            });

        // Pinned at the bottom like `m_calculateBtn` after `mainLayout->addStretch()`.
        ui.add_space(4.0);
        let enabled = active.is_some();
        let btn = egui::Button::new(egui::RichText::new(crate::l10n::t("Calculate Statistics")).size(crate::theme::TEXT))
            .fill(if enabled { Color32::from_rgb(0x33, 0x33, 0x33) } else { Color32::from_rgb(0x1a, 0x1a, 0x1a) })
            .stroke(Stroke::new(1.0, if enabled { Color32::from_rgb(0x55, 0x55, 0x55) } else { Color32::from_rgb(0x33, 0x33, 0x33) }))
            .corner_radius(2.0);
        let size = Vec2::new(body.width(), btn_h);
        if ui.add_enabled_ui(enabled, |ui| ui.add_sized(size, btn)).inner.clicked() && active.is_some() {
            self.pending_stats_calc = Some(());
            ui.ctx().request_repaint();
        }
    }

    /// The right-sidebar Script panel: port of the reference's `ScriptConsoleWidget`
    /// (`src/widgets/ScriptConsoleWidget.cpp`, GPL-3.0). The whole panel is a
    /// South-tab QTabWidget with two pages - Console and API Reference - plus the
    /// The command line and Script Browser that AstroT keeps on the
    /// same dock (Script Browser stays here, next to the console).
    fn script_panel(&mut self, ui: &mut egui::Ui) {
        use crate::state::ScriptPanelTab;
        let tab = self.state.script_panel_tab;
        let tabbar_h = crate::qt::text_bar(ui, 3.0);
        let avail = ui.available_size();
        let content = egui::vec2(avail.x, (avail.y - tabbar_h - ui.spacing().item_spacing.y).max(10.0));
        ui.allocate_ui_with_layout(content, egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_width(content.x);
            match tab {
                ScriptPanelTab::Console => self.js_console_tab(ui),
                ScriptPanelTab::ApiReference => self.js_api_reference_tab(ui),
            }
        });
        // Bottom tab bar (QTabWidget South, #2d2d2d tabs on #1e1e1e pane).
        egui::Frame::new().fill(egui::Color32::from_rgb(0x1e, 0x1e, 0x1e)).inner_margin(egui::Margin::ZERO).show(ui, |ui| {
            ui.push_id("js.tabbar", |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (tb, label) in
                        [(ScriptPanelTab::Console, self.tr("Console")), (ScriptPanelTab::ApiReference, self.tr("API Reference"))]
                    {
                        let selected = self.state.script_panel_tab == tb;
                        let text = egui::RichText::new(crate::l10n::t(label)).size(crate::theme::TEXT).color(if selected {
                            egui::Color32::from_gray(0xdd)
                        } else {
                            egui::Color32::from_gray(0x88)
                        });
                        let r = egui::Frame::new()
                            .fill(if selected {
                                egui::Color32::from_rgb(0x1e, 0x1e, 0x1e)
                            } else {
                                egui::Color32::from_rgb(0x2d, 0x2d, 0x2d)
                            })
                            .inner_margin(egui::Margin::symmetric(10, 3))
                            .show(ui, |ui| ui.label(text))
                            .response;
                        if r.clicked() {
                            self.state.script_panel_tab = tb;
                        }
                        self.note_rect(&format!("js.tab.{label}"), r.rect);
                    }
                });
            });
        });
    }

    /// Console page: toolbar (Scripts combo + refresh + Templates combo, Open,
    /// Save, Clear, Stop, Run), the code editor with JS syntax highlighting,
    /// the output log, and the status bar. The .atsf scripts keep their own
    /// Script Browser window (Process menu), as in the reference.
    fn js_console_tab(&mut self, ui: &mut egui::Ui) {
        let t = PALETTE;
        self.js_toolbar(ui);
        // One editable editor over the output log, as `ScriptConsoleWidget`'s splitter
        // ({200, 100}): two thirds for the code, the rest for the log and the status bar.
        let total = ui.available_height();
        let editor_h = (total * 0.62).max(70.0);
        self.js_editor_view(ui, editor_h);
        self.js_output_view(ui);
        self.js_status_bar(ui, &t);
    }

    /// Toolbar of the console: exact `ScriptConsoleWidget::setupToolbar` layout -
    /// Scripts combo (teal) + refresh + Templates combo, Open, Save, |, Clear,
    /// Stop (armed only while running, red) and Run (green, bold).
    fn js_toolbar(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(egui::Color32::from_rgb(0x25, 0x25, 0x25))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0x33, 0x33, 0x33)))
            .inner_margin(egui::Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.x = 3.0;
                // The two lists share what the buttons leave of the row, up to the width of their
                // texts; a panel too narrow for that has the buttons on a second row.
                let buttons: f32 = ["Open", "Save", "Clear", "Stop", "Run"].iter().map(|b| crate::qt::button_width(ui, self.tr(b))).sum();
                let lists = ui.available_width() - 26.0;
                let one_row = lists - buttons - 16.0 >= 200.0;
                let list_w = ((if one_row { lists - buttons - 16.0 } else { lists }) / 2.0).clamp(60.0, 140.0);
                ui.horizontal(|ui| {
                    // Scripts combo: .js files from the scripts dir.
                    let scripts = self.js_script_files();
                    let mut picked: Option<String> = None;
                    egui::ComboBox::from_id_salt("js.scripts")
                        .selected_text(
                            egui::RichText::new(self.tr("Scripts...")).size(crate::theme::TEXT).color(crate::theme::PALETTE.text_blue),
                        )
                        .width(list_w)
                        .truncate()
                        .show_ui(ui, |ui| {
                            for f in &scripts {
                                if crate::qt::menu_item(
                                    ui,
                                    false,
                                    egui::RichText::new(crate::l10n::t(f)).size(crate::theme::TEXT).color(egui::Color32::from_gray(0xcc)),
                                )
                                .clicked()
                                {
                                    picked = Some(f.clone());
                                }
                            }
                        });
                    if let Some(name) = picked {
                        self.js_scripts_pick = None;
                        self.js_load_named_script(&name);
                    }
                    // Refresh button (the reference has the refresh.svg icon here).
                    let rr = egui::Button::new(egui::RichText::new("R").size(crate::theme::TEXT)).min_size(egui::vec2(20.0, 20.0));
                    let rr = ui.add(rr).on_hover_text(self.tr("Refresh Scripts List"));
                    self.note_rect("js.refresh", rr.rect);
                    if rr.clicked() {
                        self.js_scripts_dir_cache = None;
                    }
                    // Templates combo.
                    let mut template_pick: Option<usize> = None;
                    egui::ComboBox::from_id_salt("js.templates")
                        .selected_text(
                            egui::RichText::new(self.tr("Templates...")).size(crate::theme::TEXT).color(egui::Color32::from_gray(0xcc)),
                        )
                        .width(list_w)
                        .truncate()
                        .show_ui(ui, |ui| {
                            for (i, (name, _)) in crate::jsconsole_data::TEMPLATES.iter().enumerate() {
                                if crate::qt::menu_item(
                                    ui,
                                    false,
                                    egui::RichText::new(crate::l10n::t(name))
                                        .size(crate::theme::TEXT)
                                        .color(egui::Color32::from_gray(0xcc)),
                                )
                                .clicked()
                                {
                                    template_pick = Some(i);
                                }
                            }
                        });
                    if let Some(i) = template_pick {
                        // The reference fills the editor with the template and resets the combo.
                        self.state.js_editor = crate::jsconsole_data::TEMPLATES[i].1.to_string();
                        self.js_template_pick = None;
                    }
                    if one_row {
                        self.js_toolbar_buttons(ui);
                    }
                });
                if !one_row {
                    ui.horizontal(|ui| self.js_toolbar_buttons(ui));
                }
            });
    }

    /// Open, Save, Clear, Stop and Run, at the right end of the row.
    fn js_toolbar_buttons(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Run button (green, bold; disabled while running).
            let running = self.js_rt.is_running();
            let run_bg = if running { egui::Color32::from_rgb(0x33, 0x33, 0x33) } else { egui::Color32::from_rgb(0x0e, 0x64, 0x29) };
            let rb = egui::Button::new(egui::RichText::new(self.tr("Run")).size(crate::theme::TEXT).strong().color(if running {
                egui::Color32::from_rgb(0x66, 0x66, 0x66)
            } else {
                egui::Color32::WHITE
            }))
            .fill(run_bg)
            .min_size(egui::vec2(34.0, 20.0));
            let rb = ui.add_enabled(!running, rb).on_hover_text(self.tr("Execute Script (Ctrl+Enter)"));
            self.note_rect("js.run", rb.rect);
            if rb.clicked() {
                self.js_run();
            }
            // Stop button (enabled only while running; red text).
            let sb = egui::Button::new(egui::RichText::new(self.tr("Stop")).size(crate::theme::TEXT).color(if running {
                egui::Color32::from_rgb(0xff, 0x66, 0x66)
            } else {
                egui::Color32::from_rgb(0x88, 0x88, 0x88)
            }))
            .min_size(egui::vec2(34.0, 20.0));
            let sb = ui.add_enabled(running, sb).on_hover_text(self.tr("Stop Script"));
            self.note_rect("js.stop", sb.rect);
            if sb.clicked() {
                self.js_rt.stop();
                self.js_calls.clear();
                if self.runs_for_script() {
                    self.stop_work();
                }
                self.js_push(crate::jsconsole::LineKind::Warn, "Cancellation requested.".to_string());
            }
            // Clear: the code and the output
            if ui
                .button(egui::RichText::new(self.tr("Clear")).size(crate::theme::TEXT))
                .on_hover_text(self.tr("Clear the script and the output"))
                .clicked()
            {
                self.state.js_editor.clear();
                self.state.js_status_file = None;
                self.js_rt.clear_output();
                self.js_status_notice = None;
            }
            // 1px separator like the C++ QFrame
            let (sep_rect, _) = ui.allocate_exact_size(egui::vec2(1.0, 18.0), egui::Sense::hover());
            ui.painter().rect_filled(sep_rect, 0.0, egui::Color32::from_rgb(0x55, 0x55, 0x55));
            // Save / Open
            if ui.button(egui::RichText::new(self.tr("Save")).size(crate::theme::TEXT)).on_hover_text(self.tr("Save Script File")).clicked()
            {
                self.js_open_save_browser(true);
            }
            if ui.button(egui::RichText::new(self.tr("Open")).size(crate::theme::TEXT)).on_hover_text(self.tr("Load Script File")).clicked()
            {
                self.js_open_save_browser(false);
            }
        });
    }

    /// The code editor: monospace on #1e1e1e with the JS syntax highlighter
    /// colors of `JSSyntaxHighlighter` (keywords purple, the reference globals teal...).
    fn js_editor_view(&mut self, ui: &mut egui::Ui, height: f32) {
        /// Size of the code, as the output log below it.
        const JS_EDITOR_FONT: f32 = crate::theme::TEXT;
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap_width: f32| {
            let job = crate::jsconsole::js_highlight_job(text.as_str(), JS_EDITOR_FONT);
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let frame = egui::Frame::new().fill(egui::Color32::from_rgb(0x1e, 0x1e, 0x1e)).inner_margin(egui::Margin::symmetric(2, 2));
        frame.show(ui, |ui| {
            let r = ui.add(
                egui::TextEdit::multiline(&mut self.state.js_editor)
                    .font(egui::FontId::monospace(JS_EDITOR_FONT))
                    .desired_width(f32::INFINITY)
                    .min_size(egui::vec2(ui.available_width(), height))
                    .layouter(&mut layouter)
                    .hint_text(crate::l10n::t("// Write your AstroT script here...\n// Select a template from the dropdown to get started.\n\nvar view = App.activeWindow();\nConsole.log(\"Hello from AstroT!\");")),
            );
            self.note_rect("js.editor", r.rect);
            // Ctrl+Enter = Run (the reference tooltip "Execute Script (Ctrl+Enter)").
            if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command) {
                self.js_run();
            }
        });
    }

    /// Output log pane (#1a1a1a): the welcome message until the first output
    /// line arrives, else the runtime's rows (console levels + status).
    fn js_output_view(&mut self, ui: &mut egui::Ui) {
        // The log fills what the editor leaves, above the status bar.
        let h = (ui.available_height() - crate::qt::text_bar(ui, 2.0) - ui.spacing().item_spacing.y - 4.0).max(48.0);
        let frame = egui::Frame::new().fill(egui::Color32::from_rgb(0x1a, 0x1a, 0x1a)).inner_margin(egui::Margin::symmetric(4, 2));
        let lines: Vec<(crate::jsconsole::LineKind, String)> = self.js_rt.output.lock().map(|o| o.clone()).unwrap_or_default();
        frame.show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("js.output").stick_to_bottom(true).auto_shrink([false, false]).max_height(h).show(
                ui,
                |ui| {
                    if lines.is_empty() {
                        ui.label(
                            egui::RichText::new(self.tr("AstroT JavaScript Console"))
                                .size(crate::theme::TEXT)
                                .color(crate::theme::PALETTE.text_blue),
                        );
                        ui.label(
                            egui::RichText::new(self.tr("Type or paste a script above, then click Run."))
                                .size(crate::theme::TEXT)
                                .color(egui::Color32::from_gray(0x66)),
                        );
                        ui.label(
                            egui::RichText::new(self.tr("See the API Reference tab for available commands."))
                                .size(crate::theme::TEXT)
                                .color(egui::Color32::from_gray(0x66)),
                        );
                    }
                    for (kind, text) in &lines {
                        let color = match kind {
                            crate::jsconsole::LineKind::Std => egui::Color32::from_gray(0xcc),
                            crate::jsconsole::LineKind::Warn => egui::Color32::from_rgb(0xff, 0xaa, 0x00),
                            crate::jsconsole::LineKind::Err => egui::Color32::from_rgb(0xff, 0x66, 0x66),
                            crate::jsconsole::LineKind::Info => egui::Color32::from_gray(0xcc),
                            crate::jsconsole::LineKind::Status => crate::theme::PALETTE.text_blue,
                        };
                        ui.label(egui::RichText::new(crate::l10n::t(text)).font(egui::FontId::monospace(crate::theme::TEXT)).color(color));
                    }
                },
            );
        });
    }

    /// Status bar row (#252525, top border): Ready / file name / Running... /
    /// Completed / Failed - same strings the C++ widget sets.
    fn js_status_bar(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens) {
        let _ = t;
        let (text, color) = if self.js_rt.is_running() {
            (self.tr("Running...").to_string(), crate::theme::PALETTE.text_blue)
        } else {
            match self.js_rt.state {
                crate::jsconsole::ScriptState::Ready | crate::jsconsole::ScriptState::Running => (
                    self.js_status_notice
                        .clone()
                        .or_else(|| self.state.js_status_file.clone())
                        .unwrap_or_else(|| self.tr("Ready").to_string()),
                    egui::Color32::from_gray(0x88),
                ),
                crate::jsconsole::ScriptState::Completed => (self.tr("Completed").to_string(), crate::theme::PALETTE.text_blue),
                crate::jsconsole::ScriptState::Failed => (self.tr("Failed").to_string(), egui::Color32::from_rgb(0xff, 0x66, 0x66)),
                crate::jsconsole::ScriptState::Cancelled => (self.tr("Stopped").to_string(), egui::Color32::from_rgb(0xff, 0xaa, 0x00)),
            }
        };
        egui::Frame::new().fill(egui::Color32::from_rgb(0x25, 0x25, 0x25)).inner_margin(egui::Margin::symmetric(6, 2)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let r = ui.add(egui::Label::new(egui::RichText::new(text).size(crate::theme::TEXT).color(color)).truncate());
            self.note_rect("js.status", r.rect);
        });
    }

    /// API Reference page: a search field over four sections (quick start, the global objects,
    /// the processes of the reference's scripting API with their typed properties, and every tool of the
    /// engine with its parameters). Double-clicking an example appends it to the editor.
    fn js_api_reference_tab(&mut self, ui: &mut egui::Ui) {
        let heading = crate::theme::PALETTE.text_blue;
        let name_c = crate::theme::PALETTE.text_blue;
        let sub_c = egui::Color32::from_rgb(0xce, 0x91, 0x78);
        let prop_c = crate::theme::PALETTE.text_blue;
        let method_c = egui::Color32::from_rgb(0xdc, 0xdc, 0xaa);
        let note_c = egui::Color32::from_gray(0x88);
        egui::Frame::new().fill(egui::Color32::from_rgb(0x25, 0x25, 0x25)).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(egui::RichText::new(self.tr("AstroT Scripting API Reference")).size(crate::theme::TEXT).strong().color(heading));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(self.tr("Search:")).size(crate::theme::TEXT));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.js_api_filter)
                        .hint_text(crate::examples::shown("getPixel"))
                        .desired_width(ui.available_width()),
                );
                self.note_rect("js.api.search", r.rect);
            });
        });
        let filter = self.js_api_filter.trim().to_ascii_lowercase();
        let hit = |texts: &[&str]| filter.is_empty() || texts.iter().any(|t| t.to_ascii_lowercase().contains(&filter));
        let mut inserted: Option<String> = None;
        let example = |ui: &mut egui::Ui, code: &str, inserted: &mut Option<String>, label: &str| {
            let ex =
                ui.label(egui::RichText::new(label).size(crate::theme::TEXT).italics().color(egui::Color32::from_rgb(0x6a, 0x99, 0x55)));
            if ex.double_clicked() {
                *inserted = Some(code.to_string());
            }
            ui.label(egui::RichText::new(code).size(crate::theme::TEXT).monospace().color(egui::Color32::from_gray(0x9a)));
        };
        let ex_label = self.tr("Example (double-click to insert)").to_string();
        // The footer hint below the tree keeps its line, so the panel's tab bar stays visible.
        let hint = self.tr("Double-click an example to insert it into the editor.").to_string();
        let hint_h = crate::qt::text_bar(ui, 4.0);
        let tree_h = (ui.available_height() - hint_h - ui.spacing().item_spacing.y).max(40.0);
        egui::ScrollArea::vertical().id_salt("js.api.tree").auto_shrink([false, false]).max_height(tree_h).show(ui, |ui| {
            // The texts keep off the right edge, where the scroll bar shows.
            ui.set_max_width(ui.available_width() - 10.0);
            // 1. Quick start.
            if filter.is_empty() {
                egui::CollapsingHeader::new(egui::RichText::new(self.tr("Quick start")).size(crate::theme::TEXT).strong().color(heading))
                    .id_salt("js.api.quick")
                    .default_open(true)
                    .show(ui, |ui| {
                        for line in crate::jsconsole_data::QUICK_START {
                            ui.label(
                                egui::RichText::new(crate::l10n::t(line)).size(crate::theme::TEXT).color(egui::Color32::from_gray(0xc8)),
                            );
                            ui.add_space(2.0);
                        }
                        example(ui, crate::jsconsole_data::QUICK_START_EXAMPLE, &mut inserted, &ex_label);
                    });
            }
            // 2. Global objects and 3. the processes of the reference's API.
            for (section, processes) in [("Global objects", false), ("Processes (scripting API)", true)] {
                let entries: Vec<&crate::jsconsole_data::ApiEntry> = crate::jsconsole_data::API_ENTRIES
                    .iter()
                    .filter(|e| (e.ty == "process") == processes)
                    .filter(|e| hit(&[e.name, e.desc]) || e.methods.iter().any(|(m, d)| hit(&[m, d])))
                    .collect();
                if entries.is_empty() {
                    continue;
                }
                // A search opens what it finds (its own open state, so the plain view keeps its own).
                let searching = !filter.is_empty();
                let few = entries.len() <= 4;
                egui::CollapsingHeader::new(egui::RichText::new(self.tr(section)).size(crate::theme::TEXT).strong().color(heading))
                    .id_salt(("js.api.section", section, searching))
                    .default_open(searching)
                    .show(ui, |ui| {
                        for entry in entries {
                            egui::CollapsingHeader::new(egui::RichText::new(entry.name).size(crate::theme::TEXT).strong().color(name_c))
                                .id_salt(("js.api.entry", entry.name, searching))
                                .default_open(searching && few)
                                .show(ui, |ui| {
                                    if !entry.desc.is_empty() {
                                        ui.label(
                                            egui::RichText::new(crate::l10n::t(entry.desc))
                                                .size(crate::theme::TEXT)
                                                .italics()
                                                .color(note_c),
                                        );
                                    }
                                    let spec = crate::jsconsole_data::PROCESSES.iter().find(|p| p.id == entry.name);
                                    match spec {
                                        Some(spec) => {
                                            ui.label(
                                                egui::RichText::new(self.tr("Properties")).size(crate::theme::TEXT).strong().color(sub_c),
                                            );
                                            egui::Grid::new(("js.api.props", entry.name))
                                                .num_columns(4)
                                                .spacing([10.0, 2.0])
                                                .striped(true)
                                                .show(ui, |ui| {
                                                    for h in ["Property", "Type", "Default"] {
                                                        ui.label(egui::RichText::new(self.tr(h)).size(crate::theme::TEXT).strong());
                                                    }
                                                    crate::qt::last_head(
                                                        ui,
                                                        egui::RichText::new(self.tr("Description")).size(crate::theme::TEXT).strong(),
                                                    );
                                                    ui.end_row();
                                                    for prop in spec.props {
                                                        ui.label(
                                                            egui::RichText::new(prop.name)
                                                                .size(crate::theme::TEXT)
                                                                .monospace()
                                                                .color(prop_c),
                                                        );
                                                        ui.label(
                                                            egui::RichText::new(self.tr(crate::jsconsole_data::type_name(prop.ty)))
                                                                .size(crate::theme::TEXT),
                                                        );
                                                        ui.label(
                                                            egui::RichText::new(prop.dflt.trim_matches('"'))
                                                                .size(crate::theme::TEXT)
                                                                .monospace(),
                                                        );
                                                        let key = format!("{}.{}", spec.id, prop.name);
                                                        let desc = entry
                                                            .props
                                                            .iter()
                                                            .find(|(n, _)| *n == prop.name)
                                                            .map(|(_, d)| crate::l10n::t(d).to_string());
                                                        let note = crate::jsconsole_data::PROPERTY_NOTES
                                                            .iter()
                                                            .find(|(k, _)| *k == key)
                                                            .map(|(_, n)| crate::l10n::t(n).to_string());
                                                        // The Default column holds the real value: the
                                                        // default written in the sentence goes.
                                                        let desc = desc.map(|d| crate::jsconsole_data::without_default(&d));
                                                        let text = match (desc, note) {
                                                            (Some(d), Some(n)) => format!("{d} {n}"),
                                                            (Some(d), None) => d,
                                                            (None, Some(n)) => n,
                                                            (None, None) => String::new(),
                                                        };
                                                        ui.add(
                                                            egui::Label::new(
                                                                egui::RichText::new(text).size(crate::theme::TEXT).color(note_c),
                                                            )
                                                            .wrap(),
                                                        );
                                                        ui.end_row();
                                                    }
                                                });
                                            if !spec.cmd.starts_with('@') {
                                                ui.label(
                                                    egui::RichText::new(format!("{} {}", self.tr("Runs the tool:"), spec.cmd))
                                                        .size(crate::theme::TEXT)
                                                        .monospace()
                                                        .color(note_c),
                                                );
                                                // What that tool does, from its own reference.
                                                let tool = spec.cmd.split_whitespace().next().unwrap_or("");
                                                if let Some(c) = self.session.engine.find(tool) {
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(crate::l10n::t(c.summary))
                                                                .size(crate::theme::TEXT)
                                                                .color(egui::Color32::from_gray(0xb0)),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                            }
                                        }
                                        None => {
                                            if !entry.props.is_empty() {
                                                ui.label(
                                                    egui::RichText::new(self.tr("Properties"))
                                                        .size(crate::theme::TEXT)
                                                        .strong()
                                                        .color(sub_c),
                                                );
                                                for (name, desc) in entry.props {
                                                    ui.label(
                                                        egui::RichText::new(format!("{name}: {}", crate::l10n::t(desc)))
                                                            .size(crate::theme::TEXT)
                                                            .color(prop_c),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                    if !entry.methods.is_empty() {
                                        ui.label(egui::RichText::new(self.tr("Methods")).size(crate::theme::TEXT).strong().color(sub_c));
                                        for (name, desc) in entry.methods {
                                            ui.label(egui::RichText::new(*name).size(crate::theme::TEXT).monospace().color(method_c));
                                            if !desc.is_empty() {
                                                ui.label(egui::RichText::new(crate::l10n::t(desc)).size(crate::theme::TEXT).color(note_c));
                                            }
                                        }
                                    }
                                    if !entry.example.is_empty() {
                                        example(ui, entry.example, &mut inserted, &ex_label);
                                    }
                                });
                        }
                    });
            }
            // 4. Every tool of the engine.
            let tools: Vec<&astrot_engine::CommandSpec> = {
                let mut v: Vec<&astrot_engine::CommandSpec> = self
                    .session
                    .engine
                    .commands()
                    .iter()
                    .filter(|c| hit(&[c.name, c.summary]) || c.params.iter().any(|p| hit(&[p.key, p.label])))
                    .collect();
                v.sort_by_key(|c| c.name);
                v
            };
            if !tools.is_empty() {
                let title = format!("{} ({})", self.tr("Tools: every tool with every parameter"), tools.len());
                let searching = !filter.is_empty();
                let few = tools.len() <= 4;
                egui::CollapsingHeader::new(egui::RichText::new(title).size(crate::theme::TEXT).strong().color(heading))
                    .id_salt(("js.api.tools", searching))
                    .default_open(searching && tools.len() <= 40)
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(
                                self.tr("Use them with new Tool(name) or Tools.run(name, values, view); the keys are those below."),
                            )
                            .size(crate::theme::TEXT)
                            .color(note_c),
                        );
                        for spec in tools {
                            egui::CollapsingHeader::new(
                                egui::RichText::new(spec.name).size(crate::theme::TEXT).strong().monospace().color(name_c),
                            )
                            .id_salt(("js.api.tool", spec.name, searching))
                            .default_open(searching && few)
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(crate::l10n::t(spec.summary)).size(crate::theme::TEXT).italics().color(note_c),
                                );
                                ui.label(
                                    egui::RichText::new(format!("{} {}", self.tr("Command:"), spec.usage))
                                        .size(crate::theme::TEXT)
                                        .monospace()
                                        .color(egui::Color32::from_gray(0x9a)),
                                );
                                let params: Vec<&astrot_engine::Param> =
                                    spec.params.iter().filter(|p| !matches!(p.kind, astrot_engine::ParamKind::Info { .. })).collect();
                                if params.is_empty() {
                                    ui.label(egui::RichText::new(self.tr("No parameters.")).size(crate::theme::TEXT).color(note_c));
                                } else {
                                    egui::Grid::new(("js.api.tool.grid", spec.name))
                                        .num_columns(5)
                                        .spacing([10.0, 2.0])
                                        .striped(true)
                                        .show(ui, |ui| {
                                            for h in ["Key", "Type", "Range or options", "Default"] {
                                                ui.label(egui::RichText::new(self.tr(h)).size(crate::theme::TEXT).strong());
                                            }
                                            crate::qt::last_head(
                                                ui,
                                                egui::RichText::new(self.tr("Description")).size(crate::theme::TEXT).strong(),
                                            );
                                            ui.end_row();
                                            for p in &params {
                                                let (ty, range, default) = crate::jsconsole_data::param_cells(p);
                                                ui.label(egui::RichText::new(p.key).size(crate::theme::TEXT).monospace().color(prop_c));
                                                ui.label(egui::RichText::new(self.tr(ty)).size(crate::theme::TEXT));
                                                ui.label(egui::RichText::new(range).size(crate::theme::TEXT).monospace());
                                                ui.label(egui::RichText::new(default).size(crate::theme::TEXT).monospace());
                                                // The row of the window and what it does.
                                                let label = crate::l10n::t(p.label.trim().trim_end_matches(':')).to_string();
                                                let tip = crate::tooltips::for_param(spec.name, p).unwrap_or_default();
                                                let text = match (label.is_empty(), tip.is_empty()) {
                                                    (false, false) => format!("{label}: {tip}"),
                                                    (false, true) => label,
                                                    (true, _) => tip,
                                                };
                                                ui.add(
                                                    egui::Label::new(egui::RichText::new(text).size(crate::theme::TEXT).color(note_c))
                                                        .wrap(),
                                                );
                                                ui.end_row();
                                            }
                                        });
                                }
                                example(ui, &crate::jsconsole_data::tool_example(spec), &mut inserted, &ex_label);
                            });
                        }
                    });
            }
        });
        if let Some(code) = inserted {
            self.state.js_editor.push_str(&code);
            if !self.state.js_editor.ends_with('\n') {
                self.state.js_editor.push('\n');
            }
            self.state.script_panel_tab = crate::state::ScriptPanelTab::Console;
        }
        egui::Frame::new().fill(egui::Color32::from_rgb(0x25, 0x25, 0x25)).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(egui::Label::new(egui::RichText::new(hint).size(crate::theme::TEXT).color(note_c)).truncate());
        });
    }

    /// Kick the current editor content on the runtime worker, mirroring
    /// `ScriptConsoleWidget::onRunScript` (output cleared, timestamped status).
    fn js_run(&mut self) {
        let script = self.state.js_editor.trim().to_string();
        if script.is_empty() {
            self.js_push(crate::jsconsole::LineKind::Warn, "No script to run.".to_string());
            return;
        }
        self.js_rt.clear_output();
        self.js_push(crate::jsconsole::LineKind::Status, format!("Running script... [{}]", crate::jsconsole::hms_now()));
        self.js_rt.start(script);
    }

    pub(crate) fn js_push(&mut self, kind: crate::jsconsole::LineKind, text: String) {
        if let Ok(mut o) = self.js_rt.output.lock() {
            o.push((kind, text));
        }
    }

    /// `.js` files visible in the scripts directory (the Scripts combo of the
    /// console). The scan is cached until the refresh button clears it.
    fn js_script_files(&mut self) -> Vec<String> {
        if self.js_scripts_dir_cache.is_none() {
            let dir = js_scripts_dir(self.session.engine.cwd.as_path(), self.settings.scripts_dir.as_str());
            let mut names: Vec<String> = dir
                .as_ref()
                .and_then(|d| std::fs::read_dir(d).ok())
                .map(|rd| {
                    rd.filter_map(|e| e.ok())
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("js")))
                        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .collect()
                })
                .unwrap_or_default();
            names.extend(crate::jsconsole_data::EXAMPLE_SCRIPTS.iter().map(|(n, _)| n.to_string()));
            names.sort();
            names.dedup();
            let dir = dir.unwrap_or_else(|| self.session.engine.cwd.clone());
            self.js_scripts_dir_cache = Some((dir, names));
        }
        self.js_scripts_dir_cache.as_ref().map(|(_, v)| v.clone()).unwrap_or_default()
    }

    /// Scripts combo handler (`onScriptSelected`): load one script into the editor, the file of
    /// the JS-Scripts folder when there is one, the built-in example otherwise.
    fn js_load_named_script(&mut self, name: &str) {
        let path = self.js_scripts_dir_cache.as_ref().map(|(d, _)| d.join(name));
        let text = match path.as_ref().filter(|p| p.is_file()) {
            Some(p) => astrot_core::textfile::read(p).map(|t| (t, p.display().to_string())).map_err(|e| {
                format!(
                    "{}
{e}",
                    p.display()
                )
            }),
            None => crate::jsconsole_data::EXAMPLE_SCRIPTS
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(n, t)| (t.to_string(), format!("example {n}")))
                .ok_or_else(|| format!("{name}: not found")),
        };
        match text {
            Ok((text, from)) => {
                self.state.js_editor = text;
                self.state.js_status_file = Some(name.to_string());
                self.js_push(crate::jsconsole::LineKind::Status, format!("Loaded script: {from}"));
            }
            Err(e) => self.js_push(crate::jsconsole::LineKind::Err, format!("Failed to open script: {e}")),
        }
    }

    /// Open/Save of the console toolbar: reuses the in-app file browser with the
    /// JavaScript filter (`BrowserMode::JsEdit`/`JsSave`).
    fn js_open_save_browser(&mut self, save: bool) {
        let mode = if save { crate::state::BrowserMode::JsSave } else { crate::state::BrowserMode::JsEdit };
        let dir = self
            .js_scripts_dir_cache
            .as_ref()
            .map(|(d, _)| d.display().to_string())
            .unwrap_or_else(|| self.session.engine.cwd.display().to_string());
        let name = if save { self.state.js_status_file.clone().unwrap_or_else(|| "script.js".to_string()) } else { String::new() };
        self.browse(mode, if save { "Save JavaScript" } else { "Load JavaScript" }, dir, name);
    }

    /// Opens the file dialog of `mode`. The application shows the dialog of the system, like
    /// the reference's `QFileDialog` (Windows, macOS, the GNOME or KDE portal); the headless host and the
    /// tests use the in-app browser, which the control channel can drive.
    pub(crate) fn browse(&mut self, mode: crate::state::BrowserMode, title: &str, dir: String, name: String) {
        if !self.native_dialogs {
            self.state.add_window(title, WindowKind::Browser { mode, dir, name }, [520.0, 460.0]);
            return;
        }
        // one file dialog at a time: the open one answers first
        if self.file_sheet.is_some() {
            return;
        }
        self.file_dialog(crate::filedlg::run(mode, title, &dir, &name), Box::new(move |app, chosen| app.browse_answer(mode, chosen)));
    }

    /// The answer of a file dialog now, or once its sheet closes (macOS).
    pub(crate) fn file_dialog(&mut self, shown: crate::filedlg::Shown, then: FileAnswer) {
        match shown {
            crate::filedlg::Shown::Done(chosen) => then(self, chosen),
            crate::filedlg::Shown::Waiting(waiting) => self.file_sheet = Some((waiting, then)),
            crate::filedlg::Shown::Browser(spec) => {
                // one at a time: the one left open gives way
                if let Some((old, _, before)) = self.file_browser.take() {
                    self.state.close_window(old);
                    before(self, Vec::new());
                }
                let (mode, title, mut dir, name) = spec.browser();
                if !std::path::Path::new(&dir).is_dir() {
                    dir = self.session.engine.cwd.display().to_string();
                }
                let id = self.state.add_window(title, WindowKind::Browser { mode, dir, name }, [520.0, 460.0]);
                self.file_browser = Some((id, spec, then));
            }
        }
    }

    /// The answer of the browser `id` shown in place of a dialog (nothing when it was cancelled);
    /// false when that browser is none of them.
    pub(crate) fn file_browser_answer(&mut self, id: u64, path: Option<String>) -> bool {
        let Some((_, spec, then)) = self.file_browser.take_if(|(window, ..)| *window == id) else { return false };
        let picked = spec.paths(path.map(std::path::PathBuf::from).into_iter().collect());
        then(self, picked);
        true
    }

    /// Whether a dialog of the system is open beside the window: the window takes no clicks and no
    /// keys until it answers.
    pub fn file_dialog_open(&self) -> bool {
        self.file_sheet.is_some()
    }

    /// The file dialog still open, polled at every frame until it answers.
    fn pump_file_sheet(&mut self, ctx: &egui::Context) {
        // a browser closed from its title bar picked nothing
        if let Some(id) = self.file_browser.as_ref().map(|(id, ..)| *id).filter(|id| self.state.window(*id).is_none()) {
            self.file_browser_answer(id, None);
        }
        let Some((waiting, _)) = self.file_sheet.as_mut() else { return };
        match waiting.poll() {
            Some(chosen) => {
                if let Some((_, then)) = self.file_sheet.take() {
                    then(self, chosen);
                }
                ctx.request_repaint();
            }
            None => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
        }
    }

    /// What the dialog of [`Self::browse`] picked.
    fn browse_answer(&mut self, mode: crate::state::BrowserMode, chosen: Vec<String>) {
        if chosen.is_empty()
            && matches!(
                mode,
                crate::state::BrowserMode::Pick
                    | crate::state::BrowserMode::PickSave
                    | crate::state::BrowserMode::PickDir
                    | crate::state::BrowserMode::PickMany
            )
        {
            self.state.pick_target = None;
        }
        if chosen.is_empty() && matches!(mode, crate::state::BrowserMode::ProjectOpen | crate::state::BrowserMode::ProjectSave) {
            self.project_dialog_cancelled();
        }
        if chosen.is_empty() && mode == crate::state::BrowserMode::ProjectRelink {
            self.project_relink_chosen(None);
        }
        if mode == crate::state::BrowserMode::PickMany {
            if let Some((window, key)) = self.state.pick_target.take() {
                for path in chosen {
                    self.pending.push(Pending::ToolFilePicked { browser: 0, window, key: key.clone(), path });
                }
            }
            return;
        }
        if mode == crate::state::BrowserMode::Open {
            // `MainWindow::openFile`: the selection is read in parallel in the background.
            let paths = crate::parx::map_collect(&chosen[..], |p| self.session.engine.resolve(p));
            self.loader.start(paths, self.repaint.as_ref());
            return;
        }
        for path in chosen {
            self.browse_chosen(mode, path, None);
        }
    }

    // ------------------------------------------------------------------ MDI background

    /// The vector logo rendered for a square of `side` points on this display. The drawing is
    /// rendered again only when the physical size changes by a step of 16 pixels, so a window that
    /// is being resized does not render it on every frame; within a step the texture is scaled by
    /// less than 3 %, which the linear filter keeps sharp.
    fn logo_ui_texture(&mut self, ctx: &egui::Context, side: f32) -> Option<egui::TextureHandle> {
        let physical = (side * ctx.pixels_per_point()).round().max(1.0) as u32;
        let step = physical.div_ceil(16) * 16;
        if let Some((cached, tex)) = &self.logo_ui
            && *cached == step
        {
            return Some(tex.clone());
        }
        let image = crate::assets::render_logo_ui(step)?;
        let tex = ctx.load_texture("logo_ui", image, egui::TextureOptions::LINEAR);
        self.logo_ui = Some((step, tex.clone()));
        Some(tex)
    }

    fn mdi_background(&mut self, ui: &mut egui::Ui, r: Rect) {
        let t = PALETTE;
        let p = ui.painter_at(r);
        p.rect_filled(r, CornerRadius::ZERO, t.mdi_bg);
        self.workspace_menu(ui, r);
        // At most 400 points: a mark in the middle of the workspace, not a wallpaper.
        let side = 400.0f32.min(r.width()).min(r.height());
        if side >= 1.0
            && let Some(tex) = self.logo_ui_texture(ui.ctx(), side)
        {
            // The texture is rendered for the physical size of the square, so it maps one pixel to
            // one pixel; it is drawn with the proportions of its view box.
            let [w, h] = tex.size();
            let scale = side / w.max(h) as f32;
            let rect = Rect::from_center_size(r.center(), Vec2::new(w as f32 * scale, h as f32 * scale));
            p.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_white_alpha(64));
        }
        let mut at = Pos2::new(r.min.x + 25.0, r.min.y + 21.0);
        p.text(at, Align2::LEFT_TOP, crate::l10n::t("Shortcuts"), FontId::proportional(19.0), t.mdi_hint_text);
        at.y += 28.0;
        for line in [
            "Ctrl+O: open image",
            "Ctrl+S: save image",
            "Shift + draw a selection: create a new view",
            "Ctrl+Z / Ctrl+Shift+Z: undo / redo",
            "Ctrl+D: duplicate the image",
            "Ctrl+E: export for the web",
            "Ctrl+H: history",
            "Ctrl+F: search",
        ] {
            p.text(at, Align2::LEFT_TOP, crate::l10n::t(line), FontId::proportional(16.0), t.mdi_hint_text);
            at.y += 24.0;
        }
        // The version and the working folder, right-aligned in the opposite corner: a long path
        // grows to the left, and one wider than the workspace loses its beginning.
        let font = FontId::proportional(16.0);
        let fits = |text: &str| p.layout_no_wrap(text.to_string(), font.clone(), t.mdi_hint_text).size().x <= r.width() - 50.0;
        let cwd = self.session.engine.cwd.display().to_string();
        let cwd = cwd.strip_prefix(r"\\?\").unwrap_or(&cwd);
        let folder = folder_line(crate::l10n::t("Current working folder: %1"), cwd, fits);
        let version = format!("{} {}", crate::l10n::t("Version"), env!("CARGO_PKG_VERSION"));
        let corner = Pos2::new(r.max.x - 25.0, r.max.y - 21.0);
        p.text(corner - Vec2::new(0.0, 24.0), Align2::RIGHT_BOTTOM, version, font.clone(), t.mdi_hint_text);
        p.text(corner, Align2::RIGHT_BOTTOM, folder, font.clone(), t.mdi_hint_text);
        // The panel is for a workspace without tools; the welcome window goes with it.
        if self.state.windows.iter().all(|w| matches!(w.kind, WindowKind::Image { .. } | WindowKind::Welcome)) {
            self.start_panel(ui, r);
        }
    }

    /// The menu of a right click on the empty workspace: what a session starts from.
    fn workspace_menu(&mut self, ui: &mut egui::Ui, r: Rect) {
        const ROWS: [(&str, &str, UiAction); 5] = [
            ("open", "Open Image", UiAction::OpenFile),
            ("new_project", "New Workspace Project", UiAction::ProjectNew),
            ("open_project", "Open Project", UiAction::ProjectOpen),
            ("run_script", "Run Script", UiAction::RunScript),
            ("settings", "Settings", UiAction::Settings),
        ];
        let resp = ui.interact(r, egui::Id::unique("mdi_background"), Sense::click());
        resp.context_menu(|ui| {
            let texts = ROWS.map(|(_, text, _)| self.tr(text).to_string());
            let recent = ["Recent Images", "Recent Projects"].map(|t| self.tr(t).to_string());
            Self::menu_width(ui, &texts.iter().chain(&recent).map(String::as_str).collect::<Vec<_>>(), 30.0);
            // the names of the submenus start where the text of a row does
            ui.spacing_mut().button_padding.x = 8.0;
            for ((name, _, action), text) in ROWS.into_iter().zip(&texts) {
                if matches!(name, "new_project" | "run_script" | "settings") {
                    ui.separator();
                }
                let row = Self::menu_row(ui, text, true);
                self.note_rect(&format!("workspace.menu.{name}"), row.rect);
                if row.clicked() {
                    self.pending.push(Pending::Ui(action));
                    ui.close();
                }
                match name {
                    "open" => self.recent_menu(ui, true),
                    "open_project" => self.recent_menu(ui, false),
                    _ => {}
                }
            }
        });
    }

    // ------------------------------------------------------------------ actions

    pub(crate) fn open_tool(&mut self, command: &str) -> Result<u64, String> {
        // The statistics of the stars have one window, the one with their distributions and the
        // median star.
        let command = if matches!(command, "star_analysis" | "star_stats") { "psf_viewer" } else { command };
        let spec = self.session.engine.find(command).ok_or_else(|| format!("unknown command {command}"))?;
        let canon = spec.name.to_string();
        // The composition of files is part of the Combine Channels window.
        if canon == "rgbcomp" {
            return Ok(self.open_combine());
        }
        // These two have a window of their own.
        if matches!(canon.as_str(), "batch_process" | "export_web" | "surface_mosaic") {
            let own = match canon.as_str() {
                "export_web" => self.open_web_export(),
                "surface_mosaic" => self.open_surface(),
                _ => self.open_batch(None),
            };
            return Ok(own);
        }
        // the two-file form of the fit is for the scripts: its window works on the active image
        // and the blink runs the frames of a folder too
        let needs = (spec.needs_image && canon != "blink_comparator") || canon == "linear_fit";
        let spec_params = spec.params;
        // The requested spelling decides the settings the window opens on; the canonical name is
        // the one the window runs.
        let mut values = self.opening_values(command).ok_or_else(|| format!("{canon} has no tool dialog"))?;
        // Aberration Remover manages its ONNX model directly in its AI Processing dialog:
        // pre-populate the model field from the verified local model store when already installed.
        if canon == "rar"
            && values.get("model").and_then(Value::as_str).is_none_or(str::is_empty)
            && let Some(path) = self.session.engine.installed_rar_model()
        {
            values["model"] = serde_json::json!(path);
        }
        let target = self.state.active_doc();
        // Levelling the backgrounds of the channels would undo a colour calibration.
        if canon == "abe"
            && let Some(d) = target.and_then(|d| self.session.doc(d))
            && d.history.iter().any(|line| line.starts_with("pcc ") || line.starts_with("spcc "))
        {
            values["normalize"] = serde_json::json!(false);
        }
        if needs && target.is_none() {
            self.session.log(LogLevel::Warning, "Please select an image first.");
            return Err("No Image: please select an image first".into());
        }
        if canon == "blink_comparator" && target.is_none() {
            values["frames"] = serde_json::json!(true);
        }
        // From wherever it opens (a menu, the search, a right click), it is a tool used last.
        if let Some(item) = menus::MENU
            .iter()
            .find(|m| m.path.starts_with(TOOLS) && matches!(m.action, menus::Action::Tool(c) if c.eq_ignore_ascii_case(command)))
        {
            self.recent.add_tool(item.path);
        }
        // A tool made for colour or for monochrome images says so when it opens, not after its
        // options have been set and Apply pressed.
        let channels = target.and_then(|d| self.session.doc(d)).map(|d| d.image.channels());
        if let (Some(need), Some(have)) = (crate::dialogs::required_channels(&canon), channels)
            && need != have
        {
            let text = if need == 3 { "This tool needs a color (RGB) image." } else { "This tool needs a monochrome image." };
            self.session.log(LogLevel::Warning, format!("{}: {text}", crate::dialogs::tool_title(&canon)));
            self.show_console_temporarily(2.0);
            return Err(text.into());
        }
        // A window with a single image to choose opens on the active one (the reference's view combos
        // start on `currentViewer()`); an empty combo asked for a choice that was already made.
        let required: Vec<&'static str> =
            spec_params.iter().filter(|p| matches!(p.kind, astrot_engine::ParamKind::View { optional: false })).map(|p| p.key).collect();
        if let ([key], Some(doc)) = (required.as_slice(), target)
            && values.get(*key).is_none_or(Value::is_null)
        {
            values[*key] = serde_json::json!(doc);
        }
        // A command without options has nothing to ask: its menu entry is an action, and the
        // reference runs it at once instead of opening a window with an empty form.
        if spec_params.is_empty() {
            // A download asks first: it fetches large files from the internet (the ASTAP
            // database installer is about 870 MB and starts when it arrives), then it runs on a
            // worker so the interface keeps answering.
            if let Some(text) = crate::msgbox::download_question(&canon) {
                self.message_box = Some(crate::msgbox::MessageBox {
                    title: self.tr("Download").to_string(),
                    text: crate::l10n::t(text).to_string(),
                    buttons: vec![crate::msgbox::Answer::Yes, crate::msgbox::Answer::No],
                    topic: crate::msgbox::Topic::RunLine(canon),
                });
                return Ok(0);
            }
            // A download runs on the session even when an image is open: it is no change of that
            // image. The other commands without options still work on the image when there is one.
            let Some(doc) = target.filter(|_| !canon.starts_with("download_")) else {
                // A command that needs no image and asks nothing: it runs on the session.
                let out = self.session.engine.exec_json(&canon, &values).map_err(|e| e.to_string())?;
                for m in out.messages {
                    self.session.log(LogLevel::Info, m);
                }
                return Ok(0);
            };
            self.run_on_doc(doc, &canon, &values)?;
            return Ok(doc);
        }
        if let Some(existing) =
            self.state.windows.iter().find(|w| matches!(&w.kind, WindowKind::Tool { command, .. } if *command == canon)).map(|w| w.id)
        {
            self.state.activate(existing);
            return Ok(existing);
        }
        for (key, doc) in crate::tstar_dialogs::opening_pair(&canon, &self.pixel_math_refs()) {
            values[key] = serde_json::json!(doc);
        }
        let title = crate::dialogs::tool_title(&canon);
        // a title that already names the tool does not get the word twice
        let line = if title.ends_with("Tool") { format!("Opening {title}...") } else { format!("Opening {title} Tool...") };
        self.session.log(LogLevel::Action, line);
        let size = crate::dialogs::tool_size(&canon, spec_params.len());
        // The preview is on in every window that has its box.
        let preview = crate::tstar_dialogs::layout_for(&canon).map_or_else(|| crate::mdi::previewable(&canon), |l| l.preview);
        let id = self.state.add_window(title, WindowKind::Tool { command: canon, target, values, preview }, size);
        // `MainWindow::centerToolWindow`: a tool window opens in the centre of the workspace,
        // clamped so it remains reachable on compact screens.
        let [aw, ah] = self.state.mdi_size;
        if let Some(w) = self.state.window_mut(id) {
            if aw > 0.0 {
                w.rect[2] = w.rect[2].min((aw - 8.0).max(300.0));
            }
            if ah > 0.0 {
                w.rect[3] = w.rect[3].min((ah - 8.0).max(240.0));
            }
            w.rect[0] = ((aw - w.rect[2]) / 2.0).max(0.0).floor();
            w.rect[1] = ((ah - w.rect[3]) / 2.0).max(0.0).floor();
        }
        Ok(id)
    }

    /// The values the window of a command opens on, before the image has a say.
    fn opening_values(&self, command: &str) -> Option<Value> {
        let spec = self.session.engine.find(command)?;
        if command == "create_mask" {
            return Some(crate::maskcanvas::mask_dialog_values());
        }
        let mut values = crate::dialogs::overlay_defaults(spec.params, self.session.engine.dialog_defaults(command)?);
        if let Some(init) = crate::tstar_dialogs::layout_for(spec.name).and_then(|l| l.init) {
            init(&mut values);
        }
        Some(values)
    }

    /// The values of a tool that belong to the image it works on, taken anew when it turns from
    /// the image `left` to another one: the image it asks for, what the header gives, and what was
    /// drawn on the frame. The settings chosen by hand stay.
    fn take_values_of_image(&mut self, id: u64, left: Option<u64>) {
        let Some(WindowKind::Tool { command, target, .. }) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let Some(opening) = self.opening_values(&command) else { return };
        let size = |doc: Option<u64>| self.session.doc(doc?).map(|d| (d.image.width(), d.image.height()));
        let same_size = size(left).is_some() && size(left) == size(target);
        let views: Vec<&'static str> = self
            .session
            .engine
            .find(&command)
            .map(|s| s.params.iter().filter(|p| matches!(p.kind, astrot_engine::ParamKind::View { .. })).map(|p| p.key).collect())
            .unwrap_or_default();
        let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(id).map(|w| &mut w.kind) else { return };
        let Some(map) = values.as_object_mut() else { return };
        if let (Some(old), Some(new)) = (left, target) {
            let holds = |map: &serde_json::Map<String, Value>, key: &str| map.get(key).and_then(Value::as_u64);
            // of two images, the one the tool works on follows the selection; the other takes the
            // image left when it would be the same one
            let pair = [("base", "file"), ("file", "starless")].into_iter().find(|(a, b)| {
                (map.contains_key("base") && *a == "base" || map.contains_key("starless") && *b == "starless") && holds(map, a).is_some()
            });
            if let Some((own, other)) = pair {
                if holds(map, own) == Some(old) {
                    map.insert(own.to_string(), serde_json::json!(new));
                    if holds(map, other) == Some(new) {
                        map.insert(other.to_string(), serde_json::json!(old));
                    }
                }
            } else {
                for key in views.into_iter().chain(["reference_doc"]) {
                    if holds(map, key) == Some(old) {
                        map.insert(key.to_string(), serde_json::json!(new));
                    }
                }
            }
            if map.get("selected").is_some_and(|s| *s == serde_json::json!([old])) {
                map.insert("selected".into(), serde_json::json!([new]));
            }
        }
        // a crop drawn on one frame serves the others of its size
        if command == "crop_rotate" && same_size {
            return;
        }
        for key in crate::dialogs::keys_of_image(&command, map) {
            match opening.get(key) {
                Some(v) => map.insert(key.to_string(), v.clone()),
                None => map.remove(key),
            };
        }
        if let Some(ctx) = &self.repaint {
            crate::tstar_dialogs::forget_texts(ctx, id);
        }
    }

    /// Stops what runs for a window that closes: its tool, its lines, its session, its searches.
    fn stop_work_of(&mut self, id: u64) {
        let running = self.job.as_ref().is_some_and(|j| j.window == id)
            || self.continuum_job.as_ref().is_some_and(|j| j.window == id)
            || self.runs_for(id);
        if let Some(job) = self.job.as_mut().filter(|j| j.window == id) {
            job.closed = true;
        }
        if running {
            self.stop_work();
        }
        // a live session stops when its handle goes
        if let Some(mut run) = self.live_runs.remove(&id) {
            run.stop_now();
        }
        if matches!(self.state.window(id).map(|w| &w.kind), Some(WindowKind::AnimExport(_))) {
            self.anim.cancel();
        }
        if matches!(self.state.window(id).map(|w| &w.kind), Some(WindowKind::WebExport(_))) {
            self.web = Default::default();
        }
        if matches!(self.state.window(id).map(|w| &w.kind), Some(WindowKind::SurfaceMosaic(_))) {
            self.surface = Default::default();
        }
        self.lookups.retain(|(window, _)| *window != id);
    }

    /// Apply a menu entry (also used by `ui.menu.invoke`).
    pub fn invoke_menu(&mut self, item: &MenuItem) -> Result<(), String> {
        if item.path.starts_with(TOOLS) && !matches!(item.action, menus::Action::Tool(_)) {
            self.recent.add_tool(item.path);
        }
        match item.action {
            Action::Tool(c) => self.open_tool(c).map(|_| ()),
            Action::Run(c) => self.run_on_active(c, &Value::Object(Default::default())),
            Action::Ui(a) => self.ui_action(a),
        }
    }

    pub(crate) fn run_on_active(&mut self, command: &str, params: &Value) -> Result<(), String> {
        // A command that works on the session (the workspace project) runs as typed, with or
        // without an image.
        if command == "project_new" {
            return match self.session.exec_line(None, command) {
                Ok((_, out)) => {
                    for m in out.messages {
                        self.session.log(LogLevel::Info, m);
                    }
                    Ok(())
                }
                Err(e) => {
                    self.session.log(LogLevel::Error, format!("{command}: {e}"));
                    Err(e.to_string())
                }
            };
        }
        let Some(doc) = self.state.active_doc() else {
            self.session.log(LogLevel::Warning, "Please select an image first.");
            return Err("No Image".into());
        };
        // The synthesis of the stars takes a while on a large frame: it runs on the worker thread with
        // its progress in the status bar, and the interface stays live.
        if command == "synthstar" && self.background_jobs && !self.engine_busy() {
            return self.spawn_tool_job(0, doc, command.into(), "Star Synthesis".into(), params.clone(), false, None, None);
        }
        self.run_on_doc(doc, command, params)
    }

    /// Run a command on an explicit document and apply its structured output to the visible UI.
    pub(crate) fn run_on_doc(&mut self, doc: u64, command: &str, params: &Value) -> Result<(), String> {
        let result = self.session.apply(doc, command, params);
        self.ran_on_doc(doc, command, params, result)
    }

    /// What follows a tool run on an image: its lines in the console and its overlays.
    fn ran_on_doc(
        &mut self,
        doc: u64,
        command: &str,
        params: &Value,
        result: astrot_core::Result<astrot_engine::Outcome>,
    ) -> Result<(), String> {
        match result {
            Ok(out) => {
                let clear = params.get("clear").and_then(Value::as_bool).unwrap_or(false);
                self.update_display_overlays(doc, command, clear, out.data.as_ref());
                for m in out.messages {
                    self.session.log(LogLevel::Info, m);
                }
                if command.eq_ignore_ascii_case("show") {
                    self.annotation_doc = Some(doc);
                }
                self.after_geometry_change(doc);
                Ok(())
            }
            Err(e) => {
                self.session.log(LogLevel::Error, format!("{command}: {e}"));
                Err(e.to_string())
            }
        }
    }

    /// Apply structured command results to the overlays shown by MDI and Snapshot.
    pub(crate) fn update_display_overlays(&mut self, doc: u64, command: &str, clear: bool, data: Option<&Value>) {
        if command.eq_ignore_ascii_case("findstar") {
            self.star_overlay_doc = Some(doc);
            self.star_overlays = data
                .and_then(|value| value.get("list"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|star| {
                    let number = |key: &str| star.get(key).and_then(Value::as_f64).filter(|v| v.is_finite());
                    Some(StarOverlay {
                        x: number("x")?,
                        y: number("y")?,
                        fwhmx: number("fwhmx")?,
                        fwhmy: number("fwhmy")?,
                        angle_deg: number("angle")?,
                        saturated: star.get("has_saturated").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect();
        } else if command.eq_ignore_ascii_case("clearstar") {
            if self.star_overlay_doc == Some(doc) {
                self.star_overlays.clear();
            }
        } else if command.eq_ignore_ascii_case("tilt") {
            if clear {
                if self.tilt_overlay_doc == Some(doc) {
                    self.tilt_overlay = None;
                }
            } else {
                self.tilt_overlay_doc = Some(doc);
                self.tilt_overlay = data.and_then(|value| {
                    let values = value.get("quadrants")?.as_array()?;
                    if values.len() != 4 {
                        return None;
                    }
                    let quadrants: [f32; 4] = std::array::from_fn(|index| values[index].as_f64().unwrap_or(f64::NAN) as f32);
                    let centre_fwhm = value.get("centre_fwhm")?.as_f64()? as f32;
                    (quadrants.iter().all(|v| v.is_finite() && *v > 0.0) && centre_fwhm.is_finite() && centre_fwhm > 0.0)
                        .then_some(TiltOverlay { quadrants, centre_fwhm })
                });
            }
        } else if command.eq_ignore_ascii_case("isophote") {
            // The fitted ellipses open their profile window: intensity, ellipticity and position
            // angle against the semi-major axis, the same rows the command can write to a CSV.
            if let Some(rows) = data.and_then(|value| value.get("rows")).and_then(Value::as_array) {
                self.open_isophote_viewer(rows);
            }
        }
    }

    /// After a command, an undo or a redo: the view keeps its zoom and its place, and fits the
    /// image again only when its size changed.
    pub(crate) fn after_geometry_change(&mut self, doc: u64) {
        let now = self.session.doc(doc).map(|d| [d.image.width(), d.image.height()]);
        if now.is_some() && self.shown_dims.get(&doc).copied() == now {
            return;
        }
        if let Some(w) = self.state.image_window_of(doc).and_then(|id| self.state.window_mut(id)) {
            w.fit = true;
            w.pan = [0.0, 0.0];
        }
    }

    pub fn ui_action(&mut self, a: UiAction) -> Result<(), String> {
        let doc = self.state.active_doc();
        let need_doc = || doc.ok_or_else(|| "No Image: please select an image first".to_string());
        match a {
            UiAction::RunScript => {
                self.open_script_browser();
                Ok(())
            }
            UiAction::ScriptRunnerWindow => {
                self.open_script_runner();
                Ok(())
            }
            UiAction::OpenFile | UiAction::SaveFile | UiAction::SetHome => {
                let mode = match a {
                    UiAction::OpenFile => BrowserMode::Open,
                    UiAction::SaveFile => BrowserMode::Save,
                    UiAction::SetHome => BrowserMode::Home,
                    _ => BrowserMode::Script,
                };
                if mode == BrowserMode::Save {
                    need_doc()?;
                }
                let name = match (mode, doc.and_then(|d| self.session.doc(d))) {
                    (BrowserMode::Save, Some(d)) => {
                        let shown = self.state.image_window_of(d.id).and_then(|w| self.state.window(w)).map(|w| w.title.as_str());
                        crate::filedlg::name_for(shown.unwrap_or(&d.title))
                    }
                    _ => String::new(),
                };
                let title = match mode {
                    BrowserMode::Open => "Open Image(s)",
                    BrowserMode::Save => "Save Image As",
                    BrowserMode::Home => "Select Home Directory",
                    BrowserMode::Script => "Run Script",
                    // JsEdit/JsSave browsers are created by the script console itself.
                    BrowserMode::JsEdit => "Load JavaScript",
                    BrowserMode::JsSave => "Save JavaScript",
                    BrowserMode::Pick => "Select File",
                    BrowserMode::PickSave => "Save File",
                    BrowserMode::PickDir => "Select Folder",
                    BrowserMode::PickMany => "Select RAW Files",
                    BrowserMode::ProjectOpen => "Open Workspace Project",
                    BrowserMode::ProjectSave => "Save Workspace Project As",
                    BrowserMode::ProjectRelink => "Select relink root folder",
                };
                let dir = self.session.engine.cwd.display().to_string();
                self.browse(mode, title, dir, name);
                Ok(())
            }
            UiAction::Undo => {
                let d = need_doc()?;
                self.no_project_job()?;
                let label = self.session.undo(d).map_err(|e| e.to_string())?;
                self.session.log(LogLevel::Info, format!("Undo: {label}"));
                self.after_geometry_change(d);
                Ok(())
            }
            UiAction::Redo => {
                let d = need_doc()?;
                self.no_project_job()?;
                let label = self.session.redo(d).map_err(|e| e.to_string())?;
                self.session.log(LogLevel::Info, format!("Redo: {label}"));
                self.after_geometry_change(d);
                Ok(())
            }
            UiAction::ZoomIn | UiAction::ZoomOut | UiAction::FitToScreen | UiAction::Zoom100 => {
                let d = need_doc()?;
                let id = self.state.image_window_of(d).ok_or("no image window")?;
                let current = self.current_zoom(id);
                if let Some(w) = self.state.window_mut(id) {
                    match a {
                        UiAction::ZoomIn => {
                            w.zoom = (current * 1.25).min(64.0);
                            w.fit = false;
                        }
                        UiAction::ZoomOut => {
                            w.zoom = (current / 1.25).max(0.01);
                            w.fit = false;
                        }
                        UiAction::FitToScreen => {
                            w.fit = true;
                            w.pan = [0.0, 0.0];
                        }
                        _ => {
                            w.zoom = 1.0;
                            w.fit = false;
                        }
                    }
                }
                Ok(())
            }
            UiAction::ExtractChannels => {
                let d = need_doc()?;
                let (title, img) = self.session.doc(d).map(|x| (x.title.clone(), x.image.clone())).ok_or("no document")?;
                let stem = crate::mdi::child_title(&title, "");
                // One document per channel, whatever their number: a mono frame gives back its
                // single layer, a frame with four or more gives one document each.
                const SUFFIXES: [&str; 8] = ["R", "G", "B", "C", "M", "Y", "K", "L"];
                for c in 0..img.channels() {
                    let plane = astrot_ops::extract_channel(&img, c).map_err(|e| e.to_string())?;
                    let suffix = SUFFIXES[c % SUFFIXES.len()];
                    let id = self.session.add_image(format!("{stem}_{suffix}"), plane, None);
                    self.show_doc(id);
                }
                self.session.log(LogLevel::Success, "Channels extracted.");
                Ok(())
            }
            UiAction::CombineChannels => {
                self.open_combine();
                Ok(())
            }
            UiAction::ShowHeader => {
                // The reference's FITS Header Editor: the cards of the image and the Set/Delete row. The
                // Header panel of the left strip stays a separate surface, opened by its own tab.
                if self.state.active_doc().is_some() {
                    let _ = self.open_tool("header_edit");
                } else {
                    self.state.left_tab = Some(LeftTab::Header);
                }
                Ok(())
            }
            UiAction::ToggleWcsGrid => {
                let doc = need_doc()?;
                let has_wcs = self.session.doc(doc).and_then(|image| astrot_core::wcs::Wcs::from_meta(&image.image.meta)).is_some();
                if !has_wcs {
                    return Err("A plate-solved image is required to show the WCS grid".into());
                }
                self.wcs_grid_visible = !self.wcs_grid_visible;
                self.session
                    .log(LogLevel::Info, if self.wcs_grid_visible { "WCS grid and compass shown" } else { "WCS grid and compass hidden" });
                Ok(())
            }
            UiAction::RemoveMask => {
                let doc = need_doc()?;
                if self.session.doc(doc).is_some_and(|d| d.mask.is_none()) {
                    self.session.log(LogLevel::Warning, "No mask to remove.");
                    return Ok(());
                }
                self.session.apply(doc, "remove_mask", &serde_json::json!({})).map_err(|e| e.to_string())?;
                if let Some(win) = self.state.image_window_of(doc) {
                    self.mask_overlay_off.insert(win);
                }
                self.session.log(LogLevel::Info, "Mask Removed.");
                Ok(())
            }
            UiAction::Bundles => {
                self.open_bundles();
                Ok(())
            }
            UiAction::CompareImages => {
                self.open_compare();
                Ok(())
            }
            UiAction::ExportAnimation => {
                self.open_anim_export();
                Ok(())
            }
            UiAction::DuplicateImage => {
                if let Some(id) =
                    self.state.active.filter(|id| matches!(self.state.window(*id).map(|w| &w.kind), Some(WindowKind::Image { .. })))
                {
                    self.duplicate_view(id);
                }
                Ok(())
            }
            UiAction::ToggleHistory => {
                let shown = self.state.left_tab == Some(LeftTab::History);
                self.state.left_tab = if shown { None } else { Some(LeftTab::History) };
                Ok(())
            }
            UiAction::ExportWeb => {
                self.open_web_export();
                Ok(())
            }
            UiAction::MultiNight => {
                self.open_nights();
                Ok(())
            }
            UiAction::SortFrames => {
                self.open_sort_frames();
                Ok(())
            }
            UiAction::LightCurve => {
                self.open_light_curve();
                Ok(())
            }
            UiAction::SolarObjects => {
                self.open_solar();
                Ok(())
            }
            UiAction::MovingObjects => {
                self.open_moving();
                Ok(())
            }
            UiAction::Period => {
                self.open_period(None);
                Ok(())
            }
            UiAction::BatchProcessing => {
                self.open_batch(None);
                Ok(())
            }
            UiAction::LiveStacking => {
                self.open_live_stacking();
                Ok(())
            }
            UiAction::ToggleMaskOverlay => {
                if let Some(win) = doc.and_then(|d| self.state.image_window_of(d))
                    && !self.mask_overlay_off.remove(&win)
                {
                    self.mask_overlay_off.insert(win);
                }
                Ok(())
            }
            UiAction::Snapshot => self.save_display_snapshot(need_doc()?),
            UiAction::ClipboardSnapshot => self.copy_display_snapshot(need_doc()?),
            UiAction::TileGrid | UiAction::TileVertical | UiAction::TileHorizontal => {
                self.tile(a);
                Ok(())
            }
            UiAction::BurnDisplay => {
                // `MainWindow::onBurnDisplay`: the view as it is shown (mode, target median,
                // linked channels, inversion, false colour and channel) becomes the pixels, then
                // the view goes back to linear, not inverted and not in false colour.
                need_doc()?;
                let d = self.state.shown();
                let mode = match d.mode {
                    DisplayMode::Linear => "linear",
                    DisplayMode::AutoStretch => "autostretch",
                    DisplayMode::Histogram => "histogram",
                    DisplayMode::ArcSinh => "arcsinh",
                    DisplayMode::Sqrt => "sqrt",
                    DisplayMode::Log => "log",
                };
                let mut line = format!("burn_display -mode={mode} -target={}", d.target_median);
                if d.linked {
                    line.push_str(" -linked");
                }
                if d.inverted {
                    line.push_str(" -inverted");
                }
                if d.false_color {
                    line.push_str(" -falsecolor");
                }
                // Settings > 24-bit: on, every mode (inversion and false colour too) is burnt at
                // full precision; off, through the 16-bit tables of the view.
                if !self.settings.stf_24bit {
                    line.push_str(" -table");
                }
                if let Some(lock) = d.lock.filter(|_| d.mode == DisplayMode::AutoStretch) {
                    let v: Vec<String> = lock.iter().flat_map(|p| [p.shadows, p.midtones, p.highlights]).map(|x| x.to_string()).collect();
                    line.push_str(&format!(" -curves={}", v.join(",")));
                }
                match d.channel_view {
                    astrot_stretch::display::ChannelView::R => line.push_str(" -channel=r"),
                    astrot_stretch::display::ChannelView::G => line.push_str(" -channel=g"),
                    astrot_stretch::display::ChannelView::B => line.push_str(" -channel=b"),
                    astrot_stretch::display::ChannelView::Rgb => {}
                }
                self.exec_console_line(&line)?;
                self.state.display.mode = DisplayMode::Linear;
                self.state.display.inverted = false;
                self.state.display.false_color = false;
                self.state.display.channel_view = astrot_stretch::display::ChannelView::Rgb;
                self.show_console_temporarily(2.0);
                Ok(())
            }
            UiAction::Settings => {
                self.open_settings_window();
                Ok(())
            }
            UiAction::Stacking => {
                let dir = self.session.engine.cwd.display().to_string();
                // The window opens on the stacking defaults of the settings (the engine's).
                let work = self.step_dir_of(&dir);
                let mut form = crate::seqtools::StackingForm::with_work(dir, work);
                form.rejection = crate::settings::rejection_index(&self.settings.stack_rejection);
                form.norm = crate::settings::norm_index(&self.settings.stack_norm);
                form.drizzle_scale = self.settings.drizzle_scale.clamp(0.1, 3.0);
                form.sync_rejection_values();
                self.state.add_window("Image Stacking", WindowKind::Stacking(Box::new(form)), [1200.0, 740.0]);
                Ok(())
            }
            UiAction::PlanetStacking => {
                let dir = self.session.engine.cwd.display().to_string();
                self.state.add_window(
                    "Planet Stacking",
                    WindowKind::PlanetStacking(Box::new({
                        let mut form = crate::seqtools::PlanetForm::new(dir);
                        form.keep = self.settings.planet_stack_percent.clamp(1, 100) as i32;
                        form
                    })),
                    [1160.0, 680.0],
                );
                Ok(())
            }
            UiAction::ProjectNew => {
                self.project_menu(crate::workspace::ProjectStep::New);
                Ok(())
            }
            UiAction::ProjectOpen => {
                self.project_menu(crate::workspace::ProjectStep::Open);
                Ok(())
            }
            UiAction::ProjectSave => {
                self.project_save();
                Ok(())
            }
            UiAction::ProjectSaveAs => {
                self.project_save_as();
                Ok(())
            }
            UiAction::ProjectClose => {
                self.project_menu(crate::workspace::ProjectStep::Close);
                Ok(())
            }
            UiAction::ProjectDelete => {
                self.project_menu(crate::workspace::ProjectStep::Delete(String::new()));
                Ok(())
            }
            UiAction::Preprocessing => {
                let dir = self.session.engine.cwd.display().to_string();
                let mut form = crate::seqtools::PrepForm::new(dir);
                form.masters_dir = self.settings.masters_dir.clone();
                self.state.add_window("Image Calibration", WindowKind::Preprocessing(Box::new(form)), [1180.0, 716.0]);
                Ok(())
            }
            UiAction::About => {
                self.state.add_window("About AstroT", WindowKind::About, [450.0, 270.0]);
                Ok(())
            }
            UiAction::Help => {
                self.state.add_window("Help & Tutorial", WindowKind::Help, [800.0, 600.0]);
                Ok(())
            }
            UiAction::ScriptConsole => {
                self.state.right_tab = if self.state.right_tab == Some(RightTab::Script) { None } else { Some(RightTab::Script) };
                Ok(())
            }
            UiAction::PdfViewer => {
                self.state.add_window("PDF Viewer", WindowKind::Pdf { path: String::new(), page: 0, scale: 1.0 }, [900.0, 700.0]);
                Ok(())
            }
            UiAction::AllCommands => {
                self.state.add_window("All Commands", WindowKind::Palette { filter: String::new() }, [620.0, 640.0]);
                Ok(())
            }
            UiAction::OpenLogFolder => {
                let dir = astrot_core::logger::log_dir()
                    .ok_or_else(|| "The data folder of the user is unknown (no home directory)".to_string())?;
                std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                if !self.system_open_enabled {
                    return Ok(());
                }
                #[cfg(target_os = "windows")]
                let spawned = std::process::Command::new("explorer").arg(&dir).spawn();
                #[cfg(target_os = "macos")]
                let spawned = std::process::Command::new("open").arg(&dir).spawn();
                #[cfg(all(unix, not(target_os = "macos")))]
                let spawned = std::process::Command::new("xdg-open").arg(&dir).spawn();
                spawned.map(|_| ()).map_err(|e| format!("Could not open the log folder {}: {e}", dir.display()))
            }
            UiAction::DownloadAiComponents => {
                self.download_ai_components();
                Ok(())
            }
            UiAction::CheckForUpdates => {
                self.start_update_check(true);
                if !self.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Update)) {
                    self.state.add_window("Check for updates", WindowKind::Update, [660.0, 560.0]);
                }
                Ok(())
            }
            UiAction::WelcomeScreen => {
                self.state.add_window("Welcome to AstroT", WindowKind::Welcome, [700.0, 520.0]);
                Ok(())
            }
            // The two tools of the quick links of the About window.
            UiAction::Annotation | UiAction::ColorProfile => {
                let tool = if a == UiAction::Annotation { "annotate" } else { "icctool" };
                if self.session.engine.find(tool).is_none() {
                    return Err(format!("{a:?}: the command `{tool}` is not registered"));
                }
                self.open_tool(tool).map(|_| ())
            }
            UiAction::ConvertRaw => {
                // `ConversionDialog`: a list of files written one by one.
                self.open_tool("convert_raw_fits").map(|_| ())
            }
            UiAction::Registration => {
                let dir = self.session.engine.cwd.display().to_string();
                let work = self.step_dir_of(&dir);
                let mut form = crate::seqtools::RegisterForm::new(dir);
                form.output_dir = work;
                form.scan();
                self.state.add_window("Image Registration", WindowKind::Registration(Box::new(form)), [1120.0, 640.0]);
                Ok(())
            }
        }
    }

    /// Crop and resample the display buffer to the visible image portion of the active MDI view,
    /// then composite the catalogue, star, tilt and WCS layers that are visible in the MDI image.
    fn crop_display_view(&self, doc: u64, rendered: crate::snapshot::Rgba) -> Result<crate::snapshot::Rgba, String> {
        let window_id = self.state.image_window_of(doc).ok_or_else(|| "The active image has no visible window".to_string())?;
        let window = self.state.window(window_id).ok_or_else(|| "The active image window is closed".to_string())?;
        let image = self.session.doc(doc).ok_or_else(|| "The active image is closed".to_string())?;
        let (full_w, full_h) = (image.image.width() as f32, image.image.height() as f32);
        let (area_w, area_h) = if window.maximized {
            let border = PALETTE.sub_border_width + 2.0;
            (
                (self.state.mdi_size[0] - 2.0 * border - PALETTE.sub_strip_width - 2.0).max(1.0),
                (self.state.mdi_size[1] - 2.0 * border - PALETTE.title_bar_height - 2.0).max(1.0),
            )
        } else {
            let area = crate::mdi::image_area_size(window);
            ((area.x - 2.0).max(1.0), (area.y - 2.0).max(1.0))
        };
        let zoom = if window.fit { (area_w / full_w).min(area_h / full_h) } else { window.zoom };
        if !zoom.is_finite() || zoom <= 0.0 {
            return Err("The image view has an invalid zoom".into());
        }
        let left = (area_w - full_w * zoom) / 2.0 - window.pan[0] * zoom;
        let top = (area_h - full_h * zoom) / 2.0 - window.pan[1] * zoom;
        let (x0, x1) = ((-left / zoom).clamp(0.0, full_w), ((area_w - left) / zoom).clamp(0.0, full_w));
        let (y0, y1) = ((-top / zoom).clamp(0.0, full_h), ((area_h - top) / zoom).clamp(0.0, full_h));
        if x1 <= x0 || y1 <= y0 {
            return Err("The image is outside the visible window".into());
        }
        let out_w = (((x1 - x0) * zoom).round().max(1.0).min(area_w.ceil()).min(MAX_VIEW_SIDE as f32)) as usize;
        let out_h = (((y1 - y0) * zoom).round().max(1.0).min(area_h.ceil()).min(MAX_VIEW_SIDE as f32)) as usize;
        let len = out_w.checked_mul(out_h).and_then(|n| n.checked_mul(4)).ok_or_else(|| "Snapshot dimensions overflow".to_string())?;
        let mut data = vec![0_u8; len];
        crate::parx::chunks_exact_mut_enum(&mut data, out_w * 4, |y, row| {
            let image_y = y0 + (y as f32 + 0.5) * (y1 - y0) / out_h as f32;
            for x in 0..out_w {
                let image_x = x0 + (x as f32 + 0.5) * (x1 - x0) / out_w as f32;
                let pixel = sample_display_pixel(&rendered, image_x / full_w, image_y / full_h);
                row[x * 4..x * 4 + 4].copy_from_slice(&pixel);
            }
        });
        let mut snapshot = crate::snapshot::Rgba { width: out_w, height: out_h, data };
        let scale_x = out_w as f32 / (x1 - x0);
        let scale_y = out_h as f32 / (y1 - y0);
        if self.star_overlay_doc == Some(doc) {
            let marks: Vec<crate::snapshot::StarMark> = self
                .star_overlays
                .iter()
                .map(|star| crate::snapshot::StarMark {
                    center: ((star.x as f32 - x0) * scale_x, (star.y as f32 - y0) * scale_y),
                    radius_x: (star.fwhmx * 2.0) as f32 * scale_x,
                    radius_y: (star.fwhmy * 2.0) as f32 * scale_y,
                    angle_deg: star.angle_deg as f32,
                    saturated: star.saturated,
                })
                .collect();
            crate::snapshot::draw_star_marks(&mut snapshot, &marks);
        }
        if self.wcs_grid_visible
            && let Some(wcs) = astrot_core::wcs::Wcs::from_meta(&image.image.meta)
        {
            crate::snapshot::draw_wcs_grid_overlay(&mut snapshot, &wcs, image.image.width(), image.image.height(), (x0, y0, x1, y1), 0);
        }
        if self.annotation_doc == Some(doc) {
            let scale = (scale_x + scale_y) * 0.5;
            let wcs = astrot_core::wcs::Wcs::from_meta(&image.image.meta);
            let marks: Vec<crate::snapshot::AnnotationMark> = self
                .session
                .engine
                .annotations
                .iter()
                .filter_map(|annotation| {
                    let (x, y) = annotation.position?;
                    let px = (x as f32 - x0) * scale_x;
                    let py = (y as f32 - y0) * scale_y;
                    let radius = crate::snapshot::annotation_radius_px(annotation, wcs.as_ref()).map(|r| r * scale);
                    let end = annotation.end_position.map(|(x, y)| ((x as f32 - x0) * scale_x, (y as f32 - y0) * scale_y));
                    Some(crate::snapshot::AnnotationMark {
                        x: px,
                        y: py,
                        label: annotation.name.clone(),
                        radius,
                        end,
                        label_only: crate::snapshot::annotation_label_only(annotation, radius),
                    })
                })
                .collect();
            crate::snapshot::draw_annotation_marks(&mut snapshot, &marks);
        }
        if self.tilt_overlay_doc == Some(doc)
            && let Some(tilt) = self.tilt_overlay
        {
            crate::snapshot::draw_tilt_overlay(
                &mut snapshot,
                image.image.width(),
                image.image.height(),
                (x0, y0, x1, y1),
                crate::snapshot::TiltMetrics { quadrants: tilt.quadrants, centre_fwhm: tilt.centre_fwhm },
            );
        }
        if self.session.engine.disto
            && let Some(wcs) = astrot_core::wcs::Wcs::from_meta(&image.image.meta)
        {
            crate::snapshot::draw_wcs_distortion_overlay(&mut snapshot, &wcs, image.image.width(), image.image.height(), (x0, y0, x1, y1));
        }
        Ok(snapshot)
    }

    /// The values of the open Annotation Tool, `None` when it is closed.
    pub(crate) fn annotator_values(&self) -> Option<serde_json::Value> {
        self.state.windows.iter().find_map(|w| match &w.kind {
            WindowKind::Tool { command, values, .. } if command == "annotate" => Some(values.clone()),
            _ => None,
        })
    }

    /// `MainWindow` save with "Burn Annotations": `getDisplayImage` of the viewer at full
    /// resolution, `AnnotationOverlay::renderToPainter` over it (grid, catalogue objects, compass,
    /// drawn shapes, every size scaled by the inverse of the zoom that fits the frame in the viewer),
    /// written as an 8-bit image.
    fn save_burnt(&mut self, doc: u64, path: &str) -> Result<(), String> {
        let values = self.annotator_values().unwrap_or_default();
        let flag = |k: &str| values.get(k).and_then(serde_json::Value::as_bool).unwrap_or(true);
        let d = self.session.doc(doc).ok_or_else(|| "No Image: please select an image first".to_string())?;
        let image = d.image.clone();
        let preview_lut = d.preview_lut;
        let (w, h) = (image.width(), image.height());
        let flip = !image.meta.display_top_down;
        let options = DisplayOptions { max_width: w, max_height: h, hd: self.settings.stf_24bit, ..self.state.shown() };
        let rendered = crate::viewcolor::render_view(&image, &options, None, preview_lut.as_ref());
        if rendered.width != w || rendered.height != h {
            return Err("The displayed image is empty".into());
        }
        let mut rgba = crate::snapshot::Rgba { width: w, height: h, data: rendered.rgba };
        // the rows of a FITS frame as the viewer shows them, top first
        if flip {
            let row = w * 4;
            let mut flipped = Vec::with_capacity(rgba.data.len());
            for y in (0..h).rev() {
                flipped.extend_from_slice(&rgba.data[y * row..(y + 1) * row]);
            }
            rgba.data = flipped;
        }
        let wcs = astrot_core::wcs::Wcs::from_meta(&image.meta);
        // `drawWCSGridToImage` of the annotator, painted with the objects
        let grid = wcs.as_ref().filter(|_| flag("wcs_grid"));
        let compass_pos = values.get("compass_pos").and_then(serde_json::Value::as_str).unwrap_or("Center").to_string();
        let compass = wcs.as_ref().filter(|_| flag("show_compass")).map(|wcs| (wcs, compass_pos.as_str()));
        // `fittedZoom`: the zoom that fits the frame in the viewer of the image, 0.98 of it
        let (vw, vh) = self
            .state
            .windows
            .iter()
            .find(|win| matches!(&win.kind, WindowKind::Image { doc: d, .. } if *d == doc))
            .map_or((1000.0, 800.0), |win| (f64::from(win.rect[2]), f64::from(win.rect[3] - 30.0)));
        let fitted = ((vw / w as f64).min(vh / h as f64) * 0.98).max(0.1);
        let drawn: Vec<(crate::catalog_overlay::Drawn, Color32)> = self
            .annot
            .get(&doc)
            .map(|layer| {
                let top = |q: [f32; 2]| (f64::from(q[0]), if flip { h as f64 - f64::from(q[1]) } else { f64::from(q[1]) });
                layer
                    .shapes
                    .iter()
                    .filter_map(|s| {
                        let color = Color32::from_rgb(s.color[0], s.color[1], s.color[2]);
                        let (a, b) = (top(s.a), top(s.b));
                        let shape = match s.kind {
                            1 => crate::catalog_overlay::Drawn::Circle { center: a, radius: (b.0 - a.0).hypot(b.1 - a.1) },
                            2 => crate::catalog_overlay::Drawn::Rect { a, b },
                            3 => crate::catalog_overlay::Drawn::Arrow { from: a, to: b },
                            4 if !s.text.is_empty() => crate::catalog_overlay::Drawn::Text { at: a, text: s.text.clone() },
                            _ => return None,
                        };
                        Some((shape, color))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let objects = if self.annotation_doc == Some(doc) { self.session.engine.catalog_objects.clone() } else { Vec::new() };
        let look = wcs.as_ref().map_or(crate::catalog_overlay::Look { scale: 1.0, pa: 0.0, flipped: false }, |wcs| {
            crate::catalog_overlay::Look::of(wcs, flip)
        });
        if !objects.is_empty() || !drawn.is_empty() || compass.is_some() || grid.is_some() {
            crate::catalog_overlay::burn(&mut rgba, &objects, &drawn, look, flip, 1.0 / fitted, compass, grid);
        }
        // an 8-bit RGB frame, top row first, written in the format of the extension
        let n = w * h;
        let mut planar = vec![0.0f32; n * 3];
        for i in 0..n {
            for c in 0..3 {
                planar[c * n + i] = f32::from(rgba.data[i * 4 + c]) / 255.0;
            }
        }
        let mut out = astrot_core::Image::from_planar(w, h, 3, planar).map_err(|e| e.to_string())?;
        out.meta.display_top_down = true;
        let full = self.session.engine.resolve(path);
        self.session.write_file(&full, &out, astrot_core::SampleFormat::U8).map_err(|e| e.to_string())?;
        self.session.log(LogLevel::Success, format!("Saved with Annotations: {}", full.display()));
        Ok(())
    }

    fn render_display_snapshot(&mut self, doc: u64) -> Result<crate::snapshot::Rgba, String> {
        let preview = self.preview_for(doc).map(|(_, image)| (*image).clone());
        let source = preview
            .as_ref()
            .or_else(|| self.session.doc(doc).map(|d| &d.image))
            .ok_or_else(|| "No Image: please select an image first".to_string())?;
        let options =
            DisplayOptions { max_width: MAX_VIEW_SIDE, max_height: MAX_VIEW_SIDE, hd: self.settings.stf_24bit, ..self.state.shown() };
        let lut = self.session.doc(doc).and_then(|d| d.preview_lut);
        let rendered = crate::viewcolor::render_view(source, &options, None, lut.as_ref());
        if rendered.width == 0 || rendered.height == 0 {
            return Err("The displayed image is empty".into());
        }
        let displayed = crate::snapshot::Rgba { width: rendered.width, height: rendered.height, data: rendered.rgba };
        self.crop_display_view(doc, displayed)
    }

    fn save_display_snapshot(&mut self, doc: u64) -> Result<(), String> {
        let snapshot = self.render_display_snapshot(doc)?;
        let png = snapshot.to_png()?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
        let path = self.session.engine.cwd.join(format!("AstroT-Snapshot-{stamp}.png"));
        astrot_core::atomic::save(&path, png).map_err(|e| format!("{}: {e}", path.display()))?;
        self.session.log(LogLevel::Success, format!("Display snapshot saved to {}", path.display()));
        Ok(())
    }

    fn copy_display_snapshot(&mut self, doc: u64) -> Result<(), String> {
        let snapshot = self.render_display_snapshot(doc)?;
        self.pending_clipboard_image = Some(egui::ColorImage::from_rgba_unmultiplied([snapshot.width, snapshot.height], &snapshot.data));
        self.session.log(LogLevel::Info, "Display snapshot copy request queued for the clipboard backend.");
        Ok(())
    }

    /// `tileImageViews` (smart grid: 2 views side by side, up to 4 in 2x2, then a square
    /// grid), `tileImageViewsVertical` (stacked, full width) and `tileImageViewsHorizontal` (side
    /// by side, full height): the visible, not collapsed image views in creation order, in whole
    /// pixel cells, each fitted to its cell.
    fn tile(&mut self, a: UiAction) {
        let mut ids: Vec<u64> = self.state.image_windows();
        ids.retain(|id| self.state.window(*id).is_some_and(|w| !w.shaded));
        ids.sort_unstable();
        let n = ids.len();
        if a == UiAction::TileGrid && n < 2 {
            self.session.log(LogLevel::Warning, "Need at least 2 images to tile.");
            return;
        }
        if n == 0 {
            self.session.log(LogLevel::Warning, "No images to arrange.");
            return;
        }
        let [aw, ah] = self.state.mdi_size;
        let (cols, rows) = match a {
            UiAction::TileVertical => (1, n),
            UiAction::TileHorizontal => (n, 1),
            _ if n == 2 => (2, 1),
            _ if n <= 4 => (2, 2),
            _ => {
                let c = (n as f64).sqrt().ceil() as usize;
                (c, n.div_ceil(c))
            }
        };
        let (cw, ch) = ((aw / cols as f32).floor(), (ah / rows as f32).floor());
        for (i, id) in ids.into_iter().enumerate() {
            if let Some(w) = self.state.window_mut(id) {
                let (cx, cy) = ((i % cols) as f32, (i / cols) as f32);
                w.rect = [cx * cw, cy * ch, cw, ch];
                w.fit = true;
                w.pan = [0.0, 0.0];
                w.maximized = false;
            }
            self.user_sized.insert(id);
        }
        let msg = match a {
            UiAction::TileVertical => format!("Arranged {n} images vertically."),
            UiAction::TileHorizontal => format!("Arranged {n} images horizontally."),
            _ => format!("Tiled {n} images in {cols}x{rows} layout."),
        };
        self.session.log(LogLevel::Success, msg);
        self.show_console_temporarily(2.0);
    }

    pub(crate) fn run_pending(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        for p in pending {
            // While a tool runs on the worker thread the engine is lent out: what needs it waits
            // for the result, the view actions run at once.
            if self.engine_busy() && p.refused_during_job() {
                self.must_wait();
                continue;
            }
            if self.engine_busy() && !p.runs_during_job() {
                self.pending.push(p);
                continue;
            }
            let bump = self.session.log_bump;
            if let Err(e) = self.run_one(p) {
                self.report_unless_told(bump, &e);
            }
        }
    }

    /// Writes an error in the console, and opens it.
    pub(crate) fn report_error(&mut self, e: &str) {
        self.session.log(LogLevel::Error, crate::dialogs::plain_error(e));
        self.show_console_temporarily(2.0);
    }

    /// The same for an error the operation has not told in the console since `bump`.
    fn report_unless_told(&mut self, bump: u64, e: &str) {
        let told = self.session.log_bump != bump
            && self.session.log.last().is_some_and(|l| matches!(l.level, LogLevel::Error | LogLevel::Warning));
        if !told {
            self.report_error(e);
        }
    }

    /// Apply of a tool window from its button: an error the tool did not write to the log goes
    /// there too (the console opens on it), in the plain text of the dialogs, so pressing Apply
    /// never looks like nothing happened.
    fn apply_tool_reported(&mut self, id: u64) -> Result<(), String> {
        let bump = self.session.log_bump;
        let result = self.apply_tool_in(id, self.background_jobs);
        let Err(e) = result else { return Ok(()) };
        let plain = crate::dialogs::plain_error(&e);
        let logged = self.session.log_bump != bump
            && self.session.log.last().is_some_and(|l| matches!(l.level, LogLevel::Error | LogLevel::Warning));
        if !logged {
            let title = match self.state.window(id).map(|w| &w.kind) {
                Some(WindowKind::Tool { command, .. }) => crate::dialogs::tool_title(command),
                _ => String::new(),
            };
            let text = if title.is_empty() || plain.starts_with(&title) { plain.clone() } else { format!("{title}: {plain}") };
            self.session.log(LogLevel::Error, text);
            self.show_console_temporarily(2.0);
        }
        Err(plain)
    }

    pub(crate) fn run_one(&mut self, p: Pending) -> Result<(), String> {
        if self.ask_before_ai_download(&p) || self.ask_before_cosmic_download(&p) {
            return Ok(());
        }
        match p {
            Pending::Ui(a) => self.ui_action(a),
            Pending::Menu(item) => self.invoke_menu(item),
            Pending::OpenTool(c) => self.open_tool(&c).map(|_| ()),
            Pending::Run(c) => self.run_on_active(&c, &Value::Object(Default::default())),
            Pending::ApplyTool(id) => self.apply_tool_reported(id),
            Pending::NbExtract { window, step } => {
                self.nbextract_step(window, step);
                Ok(())
            }
            Pending::ResetTool(id) => {
                self.reset_tool(id);
                Ok(())
            }
            Pending::CloseWindow(id) => {
                self.close_window(id);
                Ok(())
            }
            Pending::ExecLine(line) if self.background_jobs && !is_console_help(&line) => {
                self.start_console_line(line);
                Ok(())
            }
            Pending::ExecLine(line) => self.exec_console_line(&line),
            // The file chosen in the in-app browser: a failure is told in the console, as for the
            // files the loader opens in the background.
            Pending::OpenPlanet(path) => self.open_planet(&path).map(|_| ()),
            Pending::ShowResult(r) => self.show_result(r),
            Pending::OpenPath(path) if self.background_jobs => {
                let path = astrot_core::paths::native_text(&path);
                self.loader.start(vec![std::path::PathBuf::from(path)], self.repaint.as_ref());
                Ok(())
            }
            Pending::OpenPath(path) => self.open_path(&path).map(|_| ()).map_err(|e| self.log_open_error(&path, &e)),
            Pending::SavePath(doc, path, sample, burn) => {
                // The reference's "Burn Annotations": the frame as the viewer shows it, with the overlay of
                // the Annotation Tool painted over it, written at 8 bits.
                if burn && self.annotator_values().is_some() {
                    self.save_burnt(doc, &path)
                } else {
                    // The shapes of the Annotation Tool go into the file with the catalogue labels.
                    let drawn = match (burn, self.annot.get(&doc), self.session.doc(doc)) {
                        (true, Some(layer), Some(d)) => annot_items(layer, d.image.width(), d.image.height()),
                        _ => Vec::new(),
                    };
                    let saved = self.session.save_with_items(doc, std::path::Path::new(&path), sample, burn, &drawn);
                    saved.map_err(|e| {
                        // A failed save is told in the console, not only in the status bar.
                        let reason = crate::dialogs::plain_error(&e.to_string());
                        self.session.log(LogLevel::Error, format!("Save failed: {reason}"));
                        self.show_console_temporarily(2.0);
                        reason
                    })
                }
            }
            Pending::SetHome(dir) => {
                let r = self.session.engine.exec_line(&format!("cd \"{dir}\"")).map(|_| ()).map_err(|e| e.to_string());
                if r.is_ok() {
                    self.recent.set_folder(&self.session.engine.cwd);
                    self.session.log(LogLevel::Success, format!("Home Directory changed to: {dir}"));
                }
                r
            }
            Pending::RunScriptFile(path) => self.run_script_file(&path),
            Pending::CombineRun(id) => self.combine_run(id),
            Pending::OpenScriptInRunner { browser, path } => {
                self.open_script_in_runner(browser, &path);
                Ok(())
            }
            Pending::GenMaskPreview(id) => self.gen_mask_preview(id),
            Pending::SaveMaskName { doc, name } => {
                if !name.is_empty()
                    && let Some(d) = self.session.doc(doc)
                    && let Some(mask) = d.mask.clone()
                {
                    let (w, h) = (d.image.width(), d.image.height());
                    self.session.engine.masks.insert(name.clone(), (mask, w, h));
                    self.session.log(LogLevel::Info, format!("Mask saved as '{name}'."));
                }
                Ok(())
            }
            Pending::EditStep { doc, step } => self.edit_step(doc, step),
            Pending::RemoveStep { doc, step } => self.remove_step(doc, step, self.background_jobs),
            Pending::RestoreSteps { doc } => self.restore_steps(doc),
            Pending::CopyStep { doc, row } => self.copy_step(doc, row),
            Pending::JumpHistory { doc, steps } => {
                self.no_project_job()?;
                for _ in 0..steps {
                    match self.session.undo(doc) {
                        Ok(_) => {}
                        Err(e) => return Err(e.to_string()),
                    }
                }
                self.after_geometry_change(doc);
                Ok(())
            }
            Pending::RedoHistory { doc, steps } => {
                self.no_project_job()?;
                for _ in 0..steps {
                    match self.session.redo(doc) {
                        Ok(_) => {}
                        Err(e) => return Err(e.to_string()),
                    }
                }
                self.after_geometry_change(doc);
                Ok(())
            }
            Pending::PickToolFile { window, key } => {
                // Start the browser where the row already points, otherwise in the session folder.
                let current = self
                    .state
                    .window(window)
                    .and_then(|w| match &w.kind {
                        WindowKind::Tool { values, .. } => values.get(&key).and_then(Value::as_str).map(str::to_string),
                        _ => None,
                    })
                    .unwrap_or_default();
                let start = std::path::Path::new(&current);
                let dir = if current.is_empty() {
                    self.session.engine.cwd.display().to_string()
                } else if start.is_dir() {
                    start.display().to_string()
                } else {
                    start.parent().map(|p| p.display().to_string()).unwrap_or_else(|| self.session.engine.cwd.display().to_string())
                };
                let name = start.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // The role of a text row of the tool (`file_role`): a file to write, or a folder.
                let role = self
                    .state
                    .window(window)
                    .and_then(|w| match &w.kind {
                        WindowKind::Tool { command, .. } => Some(command.clone()),
                        _ => None,
                    })
                    .and_then(|c| {
                        self.session
                            .engine
                            .find(&c)
                            .and_then(|s| s.params.iter().find(|p| p.key == key).and_then(|p| crate::dialogs::file_role(&c, p)))
                    });
                let folder = key.ends_with("_dir") || role == Some(crate::dialogs::FileRole::Folder);
                let many = key.ends_with("_files") || key.starts_with("list:");
                let for_prep = key.starts_with("prep_");
                let key_saves = key == "solar_preset_save";
                self.state.pick_target = Some((window, key));
                if many {
                    let title = if for_prep || self.state.pick_target.as_ref().is_some_and(|t| t.1.starts_with("list:")) {
                        "Select Frames"
                    } else {
                        "Select RAW Files"
                    };
                    self.browse(BrowserMode::PickMany, title, dir, String::new());
                } else if folder {
                    self.browse(BrowserMode::PickDir, "Select Folder", dir, String::new());
                } else if role == Some(crate::dialogs::FileRole::Save) || key_saves {
                    self.browse(BrowserMode::PickSave, "Save File", dir, name);
                } else {
                    self.browse(BrowserMode::Pick, "Select File", dir, name);
                }
                Ok(())
            }
            Pending::ToolFilePicked { browser, window, key, path } => {
                if let Some(field) = key.strip_prefix("settings_") {
                    // only the one `_dir` the Browse button appends
                    let field = field.strip_suffix("_dir").filter(|f| !f.is_empty()).unwrap_or(field);
                    if let Some(w) = self.state.window_mut(window)
                        && let WindowKind::Settings { draft } = &mut w.kind
                    {
                        match field {
                            "graxpert_path" => draft.graxpert_path = path,
                            "starnet_path" => draft.starnet_path = path,
                            "astap_exe" => draft.astap_exe = path,
                            "astap_database" => draft.astap_database = path,
                            "project_root" => draft.project_root = path,
                            "rcastro_exe" => draft.rcastro_exe = path,
                            "scripts_dir" => draft.scripts_dir = path,
                            _ => {}
                        }
                    }
                    self.close_window(browser);
                    return Ok(());
                }
                // A row of several files: every picked file goes after the ones already there.
                if let Some(field) = key.strip_prefix("list:") {
                    if let Some(w) = self.state.window_mut(window)
                        && let WindowKind::Tool { command, values, .. } = &mut w.kind
                    {
                        let separator = if command == "supernova_scan" { "," } else { "\n" };
                        let held = values.get(field).and_then(Value::as_str).unwrap_or("").trim_end().to_string();
                        values[field] = Value::from(if held.is_empty() { path } else { format!("{held}{separator}{path}") });
                    }
                    self.close_window(browser);
                    return Ok(());
                }
                if key == "script_runner_load" {
                    match astrot_core::textfile::read(&path) {
                        Ok(text) => {
                            if let Some(w) = self.state.window_mut(window)
                                && let WindowKind::ScriptRunner(f) = &mut w.kind
                            {
                                f.text = text;
                                f.file = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned());
                            }
                        }
                        Err(e) => self.session.log(LogLevel::Error, format!("Cannot open script file: {path}: {e}")),
                    }
                    self.close_window(browser);
                    return Ok(());
                }
                if let Some(field) = key.strip_prefix("live_") {
                    if let Some(w) = self.state.window_mut(window)
                        && let WindowKind::LiveStack(f) = &mut w.kind
                    {
                        match field {
                            "folder_dir" => f.folder = path,
                            "dark" => f.dark = path,
                            "flat" => f.flat = path,
                            _ => {}
                        }
                    }
                    self.close_window(browser);
                    return Ok(());
                }
                if key.starts_with("prep_") {
                    if let Some(w) = self.state.window_mut(window)
                        && let WindowKind::Preprocessing(f) = &mut w.kind
                    {
                        match key.as_str() {
                            "prep_bias" => f.bias = path,
                            "prep_dark" => f.dark = path,
                            "prep_flat" => f.flat = path,
                            "prep_darkflat" => f.darkflat = path,
                            "prep_lights_dir" => {
                                f.lights_folder = path;
                                f.lights.clear();
                            }
                            "prep_output_dir" => f.output_dir = path,
                            "prep_masters_dir" => {
                                self.settings.masters_dir = path.clone();
                                f.masters_dir = path;
                                f.match_masters();
                            }
                            "prep_lights_files" => {
                                if !f.lights.contains(&path) {
                                    f.lights.push(path);
                                }
                            }
                            other => {
                                let kind = other.trim_start_matches("prep_").trim_end_matches("_files").to_string();
                                f.sources.push((kind, path));
                            }
                        }
                    }
                    if key == "prep_masters_dir" {
                        self.save_masters_dir();
                    }
                    self.close_window(browser);
                    return Ok(());
                }
                if key == "solar_preset_load" || key == "solar_preset_save" {
                    self.solar_preset_file(window, &key, &path);
                    self.close_window(browser);
                    return Ok(());
                }
                if let Some(row) = key.strip_prefix("combine.") {
                    if let Some(w) = self.state.window_mut(window)
                        && let WindowKind::Combine(f) = &mut w.kind
                        && let Some(source) = f.source_mut(row)
                    {
                        *source = crate::combine::Source::File(path);
                    }
                    self.close_window(browser);
                    return Ok(());
                }
                if key == "stack_folder_dir" || key == "reg_folder_dir" {
                    self.set_frames_folder(window, path);
                    self.close_window(browser);
                    return Ok(());
                }
                if key == "stack_add_night" {
                    if let Some(w) = self.state.window_mut(window)
                        && let WindowKind::Stacking(f) = &mut w.kind
                        && let Err(e) = f.add_night(&path)
                    {
                        f.log.push(format!("error: {e}"));
                    }
                    self.close_window(browser);
                    return Ok(());
                }
                if key == "planet_dark" || key == "planet_flat" {
                    if let Some(w) = self.state.window_mut(window)
                        && let WindowKind::PlanetStacking(f) = &mut w.kind
                    {
                        if key == "planet_dark" { f.dark = path } else { f.flat = path }
                    }
                    self.close_window(browser);
                    return Ok(());
                }
                if key == "reg_output_dir" || key == "reg_external" {
                    if let Some(w) = self.state.window_mut(window)
                        && let WindowKind::Registration(f) = &mut w.kind
                    {
                        if key == "reg_external" {
                            f.external = path;
                        } else {
                            f.output_dir = path;
                        }
                    }
                    self.close_window(browser);
                    return Ok(());
                }
                if let Some(w) = self.state.window_mut(window)
                    && let WindowKind::Tool { values, .. } = &mut w.kind
                {
                    if key.ends_with("_files") {
                        // `ConversionDialog::onAddFiles`: a file already in the list is not added twice.
                        let list = values.as_object_mut().map(|m| m.entry(key.clone()).or_insert_with(|| Value::Array(Vec::new())));
                        if let Some(Value::Array(a)) = list
                            && !a.iter().any(|v| v.as_str() == Some(path.as_str()))
                        {
                            a.push(Value::String(path));
                        }
                    } else if let Some(map) = values.as_object_mut() {
                        map.insert(key, Value::String(path));
                    }
                }
                self.close_window(browser);
                Ok(())
            }
            Pending::ClearConsole => {
                self.session.log.clear();
                self.session.log(LogLevel::Action, "Console log cleared by the user.");
                Ok(())
            }
            Pending::ApplySettings { id, draft } => {
                self.apply_settings(id, *draft);
                Ok(())
            }
        }
    }

    /// The copies kept of the frames of images that were closed are let go, and the shared copy
    /// of a frame once no tool window is left to use it.
    fn forget_closed_docs(&mut self) {
        let session = &self.session;
        let open = |doc: &u64| session.doc(*doc).is_some();
        let tools = self.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Tool { .. }));
        if self.full_frame.as_ref().is_some_and(|(d, r, _)| !tools || session.doc(*d).is_none_or(|s| s.revision != *r)) {
            self.full_frame = None;
        }
        if self.hist_cache.as_ref().is_some_and(|(d, _, _)| !open(d)) {
            self.hist_cache = None;
        }
        self.proxy_cache.retain(|d, _| open(d));
        self.live_curves.retain(|d, _| open(d));
        self.spike_stars.retain(|d, _| open(d));
        self.spike_base.retain(|d, _| open(d));
        self.annot.retain(|d, _| open(d));
    }

    /// What a tool kept of the image it worked on goes once it turns to another one: its
    /// preview, its canvases (mask, samples, defect points, dark mask, peeker) and the count of
    /// results Reset would undo (they belong to the previous image).
    fn forget_retargeted(&mut self) {
        for (id, left) in std::mem::take(&mut self.state.retargeted) {
            self.take_values_of_image(id, left);
            self.tool_results.remove(&id);
            self.textures.remove(&id);
            self.aux_textures.remove(&id);
            self.preview_cache.remove(&id);
            self.full_previews.remove(&id);
            self.preview_jobs.remove(&id);
            self.failed_previews.remove(&id);
            self.preview_since.remove(&id);
            self.pending_textures.remove(&id);
            self.preview_debounce.remove(&id);
            self.brush.remove(&id);
            self.mask_canvases.drop_window(id);
            self.sample_canvases.drop_window(id);
            self.defect_canvases.drop_window(id);
            self.spectral_views.remove(&id);
            self.drop_dark_mask(id);
        }
    }

    pub fn close_window(&mut self, id: u64) {
        self.stop_work_of(id);
        self.drop_sharp_channels(id);
        self.tool_results.remove(&id);
        if let Some(ctx) = &self.repaint {
            crate::film::forget(ctx, id);
            crate::movingwin::forget(ctx, id);
        }
        self.aux_textures.remove(&id);
        // The two textures of a Blink Comparator.
        for slot in [id ^ (1u64 << 62), id ^ (1u64 << 62) ^ (1u64 << 61)] {
            self.aux_textures.remove(&slot);
        }
        self.brush.remove(&id);
        // The overlay of the Annotation Tool goes with it (it comes back when the tool reopens).
        self.annot_shown.remove(&id);
        if let Some(crate::state::WindowKind::Tool { command, target: Some(doc), .. }) = self.state.window(id).map(|w| &w.kind)
            && command == "annotate"
            && self.annotation_doc == Some(*doc)
        {
            self.annotation_doc = None;
        }
        // A Live Mask Preview is a child of its Create Mask window: it dies with it.
        let orphan_previews: Vec<u64> = self
            .state
            .windows
            .iter()
            .filter_map(|w| match w.kind {
                crate::state::WindowKind::MaskPreview { source, .. } if source == id => Some(w.id),
                _ => None,
            })
            .collect();
        for pid in orphan_previews {
            self.mask_canvases.drop_window(pid);
            self.state.close_window(pid);
            self.textures.remove(&pid);
        }
        self.mask_canvases.drop_window(id);
        self.sample_canvases.drop_window(id);
        self.defect_canvases.drop_window(id);
        self.spectral_views.remove(&id);
        self.analyses.remove(&id);
        self.ghs_panels.remove(&id);
        self.dist_plots.remove(&id);
        self.clip_stats.remove(&id);
        self.pdf_textures.remove(&id);
        self.mask_overlay_off.remove(&id);
        self.content_need.remove(&id);
        self.slider_lack.remove(&id);
        self.drop_dark_mask(id);
        if self.state.window(id).is_some_and(|w| w.linked) {
            self.unlink_view(id);
        }
        let doc = self.state.window(id).and_then(|w| if let WindowKind::Image { doc } = w.kind { Some(doc) } else { None });
        self.state.close_window(id);
        self.textures.remove(&id);
        self.opened_at.remove(&id);
        self.closing.remove(&id);
        self.user_sized.remove(&id);
        self.fit_passes.remove(&id);
        self.fit_dims.remove(&id);
        self.min_dims.remove(&id);
        self.preview_cache.remove(&id);
        self.full_previews.remove(&id);
        self.preview_jobs.remove(&id);
        self.failed_previews.remove(&id);
        self.preview_since.remove(&id);
        self.pending_textures.remove(&id);
        self.preview_debounce.remove(&id);
        if let Some(doc) = doc
            && self.state.image_window_of(doc).is_none()
        {
            self.shown_dims.remove(&doc);
            self.session.close(doc);
        }
    }

    /// The open views and the active one as the script worker reads them (`App.windows()`,
    /// `App.activeWindow()`): sent every frame, and at once when a call opens or shows an image,
    /// so the next line of the script already sees the new window.
    fn js_publish_views(&mut self) {
        let views: Vec<crate::jsconsole::JsViewInfo> = self
            .session
            .docs
            .iter()
            .map(|d| crate::jsconsole::JsViewInfo {
                id: d.id as i64,
                title: d.title.clone(),
                width: d.image.width() as u32,
                height: d.image.height() as u32,
                channels: d.image.channels() as u32,
                file_path: d.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
                object_name: d.image.meta.get_str("OBJECT").unwrap_or_default().to_string(),
            })
            .collect();
        let active = self.state.active_doc().unwrap_or(0) as i64;
        self.js_rt.ui.publish_views(views, active);
    }

    /// Per-frame pump for the script console (`JSRuntime`/`ScriptConsoleWidget` port):
    /// publish the open views to the JS worker and answer its host calls.  The reference answers
    /// these in the GUI thread through queued signal/slot delivery; the egui equivalent
    /// is a drain of the inbox every frame, with every request answered inline.
    fn js_runtime_pump(&mut self, ctx: &egui::Context) {
        // Keep repainting while a scripted dialog is open.
        if self.js_dialog.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        self.js_rt.poll_done();
        self.js_publish_views();
        while let Ok(req) = self.js_rt.ui.rx.try_recv() {
            self.js_calls.push_back(req);
        }
        // while a tool runs on the worker thread the engine is lent out, and the script waits
        while !self.engine_busy() {
            let Some((call, reply)) = self.js_calls.pop_front() else { break };
            self.js_host_call(call, reply);
        }
        // Finish banner, exactly once per run (`onScriptFinished`): keep the status
        // lines in the output log even when the panel is hidden.
        if self.js_last_state == crate::jsconsole::ScriptState::Running && !self.js_rt.is_running() {
            // The previews a script put on the views end with it: every view goes back to its own
            // display stretch (the reference kept the last table until the image was replaced).
            let docs: Vec<u64> =
                self.session.docs.iter().filter(|d| d.preview_tables.is_some() || d.preview_lut.is_some()).map(|d| d.id).collect();
            for d in docs {
                let _ = self.session.set_preview_tables(d, None);
                let _ = self.session.set_preview_lut(d, None);
            }
            let (kind, msg) = match self.js_rt.state {
                crate::jsconsole::ScriptState::Completed => {
                    (Some(crate::jsconsole::LineKind::Info), format!("Script finished successfully. [{}]", crate::jsconsole::hms_now()))
                }
                crate::jsconsole::ScriptState::Cancelled => {
                    (Some(crate::jsconsole::LineKind::Warn), format!("Script stopped. [{}]", crate::jsconsole::hms_now()))
                }
                crate::jsconsole::ScriptState::Failed => (None, String::new()), // error text already logged
                _ => (None, String::new()),
            };
            if let Some(kind) = kind {
                self.js_push(kind, msg);
            }
        }
        self.js_last_state = self.js_rt.state;
        if self.js_rt.is_running() {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }

    /// Answer one script-console host request (`HostCall` -> `HostReply`), using the same
    /// session primitives the command console uses so `executeOn(view.image)` lands on the
    /// same engine path as a hand-typed command.
    /// A tool of a script with the values of its window, run here.
    fn js_exec_values(&mut self, id: i64, cmd: &str, json: &str, reply: &std::sync::mpsc::Sender<crate::jsconsole::HostReply>) {
        use crate::jsconsole::HostReply as R;
        let done = (|| -> Result<String, String> {
            let spec = self.session.engine.find(cmd).ok_or_else(|| format!("Tool: unknown tool `{cmd}`"))?;
            let (canon, needs) = (spec.name.to_string(), spec.needs_image);
            let values: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("{canon}: invalid values: {e}"))?;
            let values = self.resolve_views(&canon, values)?;
            let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
            // The way the Apply button of the window runs the tool: on the image when there
            // is one (a download never touches it), on the session otherwise.
            let start = self.session.log.len();
            match did.filter(|_| !canon.starts_with("download_")) {
                Some(d) => self.run_on_doc(d, &canon, &values)?,
                None if needs => return Err("Please select an image first.".into()),
                None => {
                    let out = self.session.engine.exec_json(&canon, &values).map_err(|e| e.to_string())?;
                    for m in out.messages {
                        self.session.log(LogLevel::Info, m);
                    }
                }
            }
            Ok(self.session.log[start.min(self.session.log.len())..].iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n"))
        })();
        let _ = reply.send(match done {
            Ok(t) => R::Text(t),
            Err(e) => R::Error(e),
        });
    }

    /// The same on the worker thread, the script waiting for the answer.
    fn js_tool(
        &mut self,
        doc: u64,
        job: crate::session::ApplyJob,
        command: String,
        values: Value,
        reply: std::sync::mpsc::Sender<crate::jsconsole::HostReply>,
    ) {
        use crate::jsconsole::HostReply as R;
        let ctx = self.repaint.clone().unwrap_or_default();
        let (start, stopped) = (self.session.log_bump, reply.clone());
        let work = move |engine: &mut astrot_engine::Engine| -> crate::continuumjob::Done {
            let result = astrot_core::catch_panic("tool", || crate::session::ApplyJob::run(engine, &job));
            Box::new(move |app, _| {
                let result = app.session.finish_apply(job, result);
                let done = app.ran_on_doc(doc, &command, &values, result);
                app.js_publish_views();
                let new = (app.session.log_bump - start) as usize;
                let log = &app.session.log[app.session.log.len().saturating_sub(new)..];
                let _ = reply.send(match done {
                    Ok(()) => R::Text(log.iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n")),
                    Err(e) => R::Error(e),
                });
            })
        };
        let stopped: crate::continuumjob::Done = Box::new(move |_, _| {
            let _ = stopped.send(R::Error(crate::linejobs::STOPPED.to_string()));
        });
        self.start_window_work(&ctx, crate::continuumjob::SCRIPT, work, stopped);
    }

    pub(crate) fn js_host_call(&mut self, call: crate::jsconsole::HostCall, reply: std::sync::mpsc::Sender<crate::jsconsole::HostReply>) {
        use crate::jsconsole::{HostCall as C, HostReply as R};
        let respond = |r: R| {
            let _ = reply.send(r);
        };
        match call {
            C::Open { path } => match self.session.open(std::path::Path::new(&path)) {
                Ok(id) => {
                    self.show_doc(id);
                    self.js_publish_views();
                    respond(R::ViewId(id as i64));
                }
                Err(e) => respond(R::Error(e.to_string())),
            },
            C::Refresh { id } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                if let Some(did) = did
                    && self.session.doc(did).is_some()
                {
                    self.textures.remove(&did);
                    self.state.active = self.state.image_window_of(did).or(self.state.active);
                }
                respond(R::Unit);
            }
            C::Log { ty, msg } => {
                let level = match ty {
                    1 => LogLevel::Success,
                    2 => LogLevel::Warning,
                    3 => LogLevel::Error,
                    _ => LogLevel::Info,
                };
                self.session.log(level, msg);
                respond(R::Unit);
            }
            // on the worker thread, the script waiting for the answer
            C::Exec { id, cmd } if self.background_jobs => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                let reply = reply.clone();
                self.run_line_for_script(did, cmd, move |app, out| {
                    app.js_publish_views();
                    let _ = reply.send(match out.last().and_then(|l| l.strip_prefix("error: ")) {
                        Some(e) => R::Error(e.to_string()),
                        None => R::Text(out.join("\n")),
                    });
                });
            }
            C::Exec { id, cmd } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match self.session.exec_line(did, &cmd) {
                    Ok((_out_doc, out)) => {
                        for m in &out.messages {
                            self.session.log(LogLevel::Info, m.clone());
                        }
                        if let Some(od) = _out_doc {
                            self.update_display_overlays(od, cmd.split_whitespace().next().unwrap_or(""), false, out.data.as_ref());
                            if self.state.image_window_of(od).is_none() {
                                self.show_doc(od);
                            } else {
                                self.after_geometry_change(od);
                            }
                            self.js_publish_views();
                        }
                        respond(R::Text(out.messages.join(
                            "
",
                        )));
                    }
                    Err(e) => respond(R::Error(e.to_string())),
                }
            }
            // ---- Application facade and image invokables (session round-trips) ----
            C::Undo { id } | C::Redo { id } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                let result = match (did, &call) {
                    (Some(d), C::Undo { .. }) => self.session.undo(d),
                    (Some(d), C::Redo { .. }) => self.session.redo(d),
                    _ => Err(astrot_core::Error::NoImage),
                };
                match result {
                    Ok(label) => {
                        if let Some(d) = did {
                            // Undo/redo changes pixels: drop cached textures immediately,
                            // as if a process had run.
                            self.textures.remove(&d);
                        }
                        respond(R::Text(label));
                    }
                    Err(e) => respond(R::Error(e.to_string())),
                }
            }
            C::PixelGet { id, x, y, c } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                let v = did.and_then(|d| self.session.doc(d)).and_then(|d| d.image.get(x as usize, y as usize, c as usize));
                match v {
                    Some(p) => respond(R::Number(f64::from(p))),
                    None => respond(R::Error("no image or pixel out of range".into())),
                }
            }
            C::PixelSet { id, x, y, c, v } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did {
                    Some(d) => match self.session.set_pixel(d, x as usize, y as usize, c as usize, v as f32) {
                        Ok(true) => respond(R::Unit),
                        Ok(false) => respond(R::Error("pixel out of range".into())),
                        Err(e) => respond(R::Error(e.to_string())),
                    },
                    None => respond(R::Error("no image".into())),
                }
            }
            C::Stats { id } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did.and_then(|d| self.session.doc(d)) {
                    Some(d) => respond(R::Json(crate::jsconsole::image_stats_json(&d.image))),
                    None => respond(R::Error("no image".into())),
                }
            }
            C::Histogram { id, bins } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did.and_then(|d| self.session.doc(d)) {
                    Some(d) => respond(R::Json(crate::jsconsole::image_histogram_json(&d.image, bins as usize))),
                    None => respond(R::Error("no image".into())),
                }
            }
            C::HeaderValue { id, key } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did.and_then(|d| self.session.doc(d)) {
                    Some(d) => {
                        let text = d
                            .image
                            .meta
                            .card(&key)
                            .map(|c| {
                                let v = &c.value;
                                if let Some(x) = v.as_f64() {
                                    if x.fract() == 0.0 { format!("{x:.0}") } else { format!("{x}") }
                                } else if let Some(x) = v.as_i64() {
                                    x.to_string()
                                } else {
                                    v.as_str().unwrap_or("").to_string()
                                }
                            })
                            .unwrap_or_default();
                        respond(R::Text(text));
                    }
                    None => respond(R::Error("no image".into())),
                }
            }
            C::Pixels { id } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did.and_then(|d| self.session.doc(d)) {
                    Some(d) => {
                        let meta = serde_json::json!({
                            "filePath": d.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
                            "objectName": d.image.meta.get_str("OBJECT").unwrap_or_default(),
                            "channels": d.image.channels(),
                            "header": d.image.meta,
                        })
                        .to_string();
                        respond(R::Pixels(
                            d.image.width() as u32,
                            d.image.height() as u32,
                            d.image.channels() as u32,
                            d.image.data().to_vec(),
                            meta,
                        ));
                    }
                    None => respond(R::Error("no image".into())),
                }
            }
            C::Meta { id } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did.and_then(|d| self.session.doc(d)) {
                    Some(d) => {
                        let meta = serde_json::json!({
                            "width": d.image.width(),
                            "height": d.image.height(),
                            "channels": d.image.channels(),
                            "isValid": true,
                            "filePath": d.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
                            "objectName": d.image.meta.get_str("OBJECT").unwrap_or_default(),
                        })
                        .to_string();
                        respond(R::Json(meta));
                    }
                    None => respond(R::Json(
                        "{\"width\":0,\"height\":0,\"channels\":0,\"isValid\":false,\"filePath\":\"\",\"objectName\":\"\"}".into(),
                    )),
                }
            }
            C::SetBuffer { id, w, h, c, data } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did {
                    Some(d) => respond(match self.session.set_buffer(d, w as usize, h as usize, c as usize, data) {
                        Ok(()) => {
                            self.textures.remove(&d);
                            R::Unit
                        }
                        Err(e) => R::Error(e.to_string()),
                    }),
                    None => respond(R::Error("no image".into())),
                }
            }
            C::Save { id, path } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did {
                    Some(d) => respond(match self.session.save(d, std::path::Path::new(&path)) {
                        Ok(()) => R::Unit,
                        Err(e) => R::Error(e.to_string()),
                    }),
                    None => respond(R::Error("no image".into())),
                }
            }
            C::Load { id, path } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did {
                    Some(d) => respond(match self.session.load_into(d, std::path::Path::new(&path)) {
                        Ok(()) => {
                            self.textures.remove(&d);
                            R::Unit
                        }
                        Err(e) => R::Error(e.to_string()),
                    }),
                    None => respond(R::Error("no image".into())),
                }
            }
            C::PushUndo { id, label } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did {
                    Some(d) => respond(match self.session.push_undo(d, &label) {
                        Ok(()) => R::Unit,
                        Err(e) => R::Error(e.to_string()),
                    }),
                    None => respond(R::Error("no image".into())),
                }
            }
            C::SetPreviewLut { id, luts } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did {
                    Some(d) => respond(match self.session.set_preview_lut(d, Some(luts)) {
                        Ok(()) => {
                            self.textures.remove(&d);
                            R::Unit
                        }
                        Err(e) => R::Error(e.to_string()),
                    }),
                    None => respond(R::Error("no image".into())),
                }
            }
            C::ExecValues { id, cmd, json } if self.background_jobs && !cmd.starts_with("download_") => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                let prepared = (|| -> Result<Option<(u64, crate::session::ApplyJob, Value)>, String> {
                    let spec = self.session.engine.find(&cmd).ok_or_else(|| format!("Tool: unknown tool `{cmd}`"))?;
                    let canon = spec.name.to_string();
                    let values: Value = serde_json::from_str(&json).map_err(|e| format!("{canon}: invalid values: {e}"))?;
                    let Some(doc) = did else { return Ok(None) };
                    let values = self.resolve_views(&canon, values)?;
                    let job = self.session.prepare_apply(doc, &canon, &values).map_err(|e| e.to_string())?;
                    Ok(Some((doc, job, values)))
                })();
                match prepared {
                    Err(e) => respond(R::Error(e)),
                    Ok(None) => self.js_exec_values(id, &cmd, &json, &reply),
                    Ok(Some((doc, job, values))) => self.js_tool(doc, job, cmd, values, reply),
                }
            }
            C::ExecValues { id, cmd, json } => self.js_exec_values(id, &cmd, &json, &reply),
            C::Menu { path } => {
                respond(match crate::menus::find(&path) {
                    Some(item) => match self.invoke_menu(item) {
                        Ok(()) => R::Text(item.path.to_string()),
                        Err(e) => R::Error(e),
                    },
                    None => R::Error(format!("App.menu: no menu entry `{path}` (see App.menus())")),
                });
            }
            C::SetPreviewTables { id, luts } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                match did {
                    Some(d) => respond(match self.session.set_preview_tables(d, Some(luts)) {
                        Ok(()) => R::Unit,
                        Err(e) => R::Error(e.to_string()),
                    }),
                    None => respond(R::Error("no image".into())),
                }
            }
            C::ClearPreviewLut { id } => {
                let did = if id > 0 { Some(id as u64) } else { self.state.active_doc() };
                if let Some(d) = did {
                    let _ = self.session.set_preview_tables(d, None);
                }
                match did {
                    Some(d) => respond(match self.session.set_preview_lut(d, None) {
                        Ok(()) => {
                            self.textures.remove(&d);
                            R::Unit
                        }
                        Err(e) => R::Error(e.to_string()),
                    }),
                    None => respond(R::Error("no image".into())),
                }
            }
            // ---- Scripted dialogs (the reference JSDialog) ----
            C::DialogRun { json } => {
                self.js_dialog = Some(crate::jsconsole::JsDialogState::from_run(&json));
                respond(R::Unit);
            }
            C::DialogPoll {} => match self.js_dialog.as_mut() {
                Some(d) => {
                    let out = d.poll_json();
                    if d.closed.is_some() {
                        self.js_dialog = None;
                    }
                    respond(R::Json(out));
                }
                None => respond(R::Json("{\"events\":[],\"closed\":0}".into())),
            },
            C::DialogUpdate { json } => {
                if let Some(d) = self.js_dialog.as_mut() {
                    d.update(&json);
                }
                respond(R::Unit);
            }
            C::DialogClose { result } => {
                if let Some(d) = self.js_dialog.as_mut()
                    && d.closed.is_none()
                {
                    d.closed = Some(result);
                }
                respond(R::Unit);
            }
        }
    }
}

/// `ImageViewer::setPreviewLUT`: map displayed RGB through the per-window
/// 256-entry LUT (after the display stretch, before texture upload).
pub(crate) fn apply_preview_lut(rgba: &mut [u8], lut: &[[u8; 256]; 3]) {
    crate::parx::chunks_exact_mut(&mut (rgba)[..], 4, |px| {
        px[0] = lut[0][px[0] as usize];
        px[1] = lut[1][px[1] as usize];
        px[2] = lut[2][px[2] as usize];
    });
}

impl AstroTApp {
    /// A line typed in the console window of the application: it runs as a line of the console
    /// of the window does, on the active image.
    /// `help`, `help <command>`, `?` and `commands` of a command line: the list of the commands or
    /// the usage of one of them, written in the log. False for any other line.
    pub(crate) fn console_help(&mut self, line: &str) -> bool {
        if !is_console_help(line) {
            return false;
        }
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or("").to_ascii_lowercase();
        let name = if first == "commands" { None } else { words.next() };
        match name {
            Some(name) => {
                let found = self.session.engine.find(name).map(|c| (c.name, c.summary, c.usage, c.aliases.join(", ")));
                match found {
                    Some((cmd, summary, usage, aliases)) => {
                        self.session.log(LogLevel::Info, format!("{cmd}: {summary}"));
                        self.session.log(LogLevel::Info, format!("usage: {usage}"));
                        if !aliases.is_empty() {
                            self.session.log(LogLevel::Info, format!("aliases: {aliases}"));
                        }
                    }
                    None => self.session.log(LogLevel::Error, format!("Unknown command: {name}")),
                }
            }
            None => {
                let names: Vec<&'static str> = self.session.engine.commands().iter().map(|c| c.name).collect();
                self.session.log(LogLevel::Info, format!("{} commands:", names.len()));
                for chunk in names.chunks(12) {
                    self.session.log(LogLevel::Info, chunk.join(" "));
                }
                self.session.log(LogLevel::Info, "`help <command>` shows the usage of one command.".to_string());
            }
        }
        true
    }

    pub fn queue_console_line(&mut self, line: String) {
        self.pending.push(Pending::ExecLine(line));
    }

    /// Run a console/script line on the active document.
    pub fn exec_console_line(&mut self, line: &str) -> Result<(), String> {
        self.session.log(LogLevel::Action, format!("> {line}"));
        if self.console_help(line) {
            return Ok(());
        }
        let active = self.state.active_doc();
        let result = self.session.exec_line(active, line);
        self.line_outcome(line, result, None)
    }

    /// The end of a command line on the interface thread: the overlays, the log lines (also given
    /// to `left` when asked) and the window of a new image.
    pub(crate) fn line_outcome(
        &mut self,
        line: &str,
        result: astrot_core::Result<(Option<u64>, astrot_engine::Outcome)>,
        mut left: Option<&mut Vec<String>>,
    ) -> Result<(), String> {
        let mut words = line.split_whitespace();
        let command = words.next().unwrap_or("");
        let is_show = command.eq_ignore_ascii_case("show");
        let is_close = command.eq_ignore_ascii_case("close");
        // A tool with its own console keeps its log there.
        let in_console = !self.line_job.as_ref().is_some_and(|j| j.window.is_some());
        let is_tilt_clear =
            command.eq_ignore_ascii_case("tilt") && words.next().is_some_and(|argument| argument.eq_ignore_ascii_case("clear"));
        match result {
            Ok((doc, out)) => {
                if is_show {
                    self.annotation_doc = doc;
                }
                if command.eq_ignore_ascii_case("download_rar")
                    && let Some(model_path) = out.data.as_ref().and_then(|d| d.get("model")).and_then(Value::as_str)
                    && !model_path.is_empty()
                {
                    for w in &mut self.state.windows {
                        if let WindowKind::Tool { command, values, .. } = &mut w.kind
                            && command == "rar"
                        {
                            values["model"] = serde_json::json!(model_path);
                        }
                    }
                }
                if let Some(doc) = doc {
                    self.update_display_overlays(doc, command, is_tilt_clear, out.data.as_ref());
                }
                for m in out.messages {
                    if let Some(l) = left.as_deref_mut() {
                        l.push(m.clone());
                    }
                    let warning = m.starts_with("WARNING:") || m.starts_with("[Bridge] WARNING:");
                    if in_console || warning {
                        self.session.log(if warning { LogLevel::Warning } else { LogLevel::Info }, m);
                    }
                }
                // `close`: the image goes with its window.
                if is_close {
                    if let Some(window) = doc.and_then(|d| self.state.image_window_of(d)) {
                        self.pending.push(Pending::CloseWindow(window));
                    }
                    return Ok(());
                }
                if let Some(d) = doc {
                    if self.state.image_window_of(d).is_none() {
                        self.show_doc(d);
                    } else {
                        self.after_geometry_change(d);
                    }
                }
                Ok(())
            }
            Err(e) => {
                if in_console {
                    self.session.log(LogLevel::Error, e.to_string());
                }
                Err(e.to_string())
            }
        }
    }

    fn run_script_file(&mut self, path: &str) -> Result<(), String> {
        let text = astrot_core::textfile::read(path).map_err(|e| format!("{path}: {e}"))?;
        self.session.log(LogLevel::Action, format!("Running script: {path}"));
        if self.background_jobs {
            let lines = crate::linejobs::script_lines(&text).map_err(|e| e.to_string())?;
            self.start_script(None, lines);
            return Ok(());
        }
        let lines = astrot_engine::parse_script(&text).map_err(|e| e.to_string())?;
        for l in lines {
            let line = astrot_engine::words::join(&l.words);
            if let Err(e) = self.exec_console_line(&line) {
                self.session.log(LogLevel::Error, format!("Script stopped at line {}: {e}", l.number));
                return Err(e);
            }
        }
        self.session.log(LogLevel::Success, "Script finished.");
        Ok(())
    }

    /// Effective zoom of an image window (fit zoom when in fit mode).
    pub(crate) fn current_zoom(&self, id: u64) -> f32 {
        let Some(w) = self.state.window(id) else { return 1.0 };
        if !w.fit {
            return w.zoom;
        }
        let WindowKind::Image { doc } = w.kind else { return w.zoom };
        let Some(d) = self.session.doc(doc) else { return w.zoom };
        let area = crate::mdi::image_area_size(w);
        (area.x / d.image.width().max(1) as f32).min(area.y / d.image.height().max(1) as f32)
    }
}

fn sample_display_pixel(image: &crate::snapshot::Rgba, u: f32, v: f32) -> [u8; 4] {
    if image.width == 0 || image.height == 0 {
        return [0, 0, 0, 255];
    }
    let fx = (u * image.width as f32 - 0.5).clamp(0.0, image.width as f32 - 1.0);
    let fy = (v * image.height as f32 - 0.5).clamp(0.0, image.height as f32 - 1.0);
    let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(image.width - 1), (y0 + 1).min(image.height - 1));
    let (ax, ay) = (fx - x0 as f32, fy - y0 as f32);
    let p00 = image.pixel(x0, y0).unwrap_or([0, 0, 0, 255]);
    let p10 = image.pixel(x1, y0).unwrap_or([0, 0, 0, 255]);
    let p01 = image.pixel(x0, y1).unwrap_or([0, 0, 0, 255]);
    let p11 = image.pixel(x1, y1).unwrap_or([0, 0, 0, 255]);
    let mut out = [0_u8; 4];
    for c in 0..4 {
        let top = f32::from(p00[c]) + (f32::from(p10[c]) - f32::from(p00[c])) * ax;
        let bottom = f32::from(p01[c]) + (f32::from(p11[c]) - f32::from(p01[c])) * ax;
        out[c] = (top + (bottom - top) * ay).round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// The JS-Scripts folder of the Scripts combo, searched as the reference does (`ScriptConsoleWidget::
/// populateScriptsCombo`): the Settings scripts directory when it holds .js files, then
/// JS-Scripts beside the program, one and two levels up (development tree), and in the working
/// directory.
fn js_scripts_dir(cwd: &std::path::Path, settings_dir: &str) -> Option<std::path::PathBuf> {
    let has_js = |d: &std::path::Path| {
        std::fs::read_dir(d)
            .is_ok_and(|rd| rd.filter_map(|e| e.ok()).any(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("js"))))
    };
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if !settings_dir.trim().is_empty() {
        candidates.push(std::path::PathBuf::from(settings_dir.trim()));
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(std::path::Path::to_path_buf)) {
        candidates.push(exe_dir.join("JS-Scripts"));
        candidates.push(exe_dir.join("../JS-Scripts"));
        candidates.push(exe_dir.join("../../JS-Scripts"));
    }
    candidates.push(cwd.join("JS-Scripts"));
    candidates.into_iter().find(|d| d.is_dir() && has_js(d))
}

/// Directory scanned by the Script Browser. The user-configured extra scripts directory (the
/// Settings "Extra scripts directory", the engine user script folders) wins; then the reference script
/// folder list: `[cwd]/scripts`, `[cwd]/AstroT`, `[cwd]/JS-Scripts`, else the working directory.
pub(crate) fn choose_script_dir(cwd: &std::path::Path, extra: &str) -> std::path::PathBuf {
    let custom = std::path::PathBuf::from(extra);
    if !extra.trim().is_empty() && custom.is_dir() {
        return custom;
    }
    for name in ["scripts", "AstroT", "JS-Scripts"] {
        let cand = cwd.join(name);
        if cand.is_dir() {
            return cand;
        }
    }
    cwd.to_path_buf()
}

/// Whether a file can be created in `dir`: a probe file is written and removed.
fn dir_is_writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(format!(".astrot-write-probe-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// The working folder of a new session: the one chosen last, when it is still there and a file can
/// be written in it, else the one of [`writable_working_dir`].
fn starting_folder(chosen: &str, current: &std::path::Path) -> std::path::PathBuf {
    let chosen = std::path::Path::new(chosen);
    if chosen.is_absolute() && chosen.is_dir() && dir_is_writable(chosen) {
        return chosen.to_path_buf();
    }
    writable_working_dir(current)
}

/// The working folder without one chosen before: the folder it was started from when a file can be
/// written there, else the Documents folder of the user, the home folder or the temporary folder.
/// Started from the Start menu or a desktop shortcut the process runs in its installation folder
/// (`C:\Program Files\AstroT`), where nothing may be written: the files the commands write beside
/// the working folder (the stars of a star removal, the plots, the sequences) failed there with
/// "access denied".
fn writable_working_dir(current: &std::path::Path) -> std::path::PathBuf {
    if dir_is_writable(current) {
        return current.to_path_buf();
    }
    let home = astrot_core::dirs::home();
    let candidates = home.iter().map(|h| h.join("Documents")).chain(home.iter().cloned()).chain(std::iter::once(std::env::temp_dir()));
    for dir in candidates {
        if dir.is_dir() && dir_is_writable(&dir) {
            return dir;
        }
    }
    current.to_path_buf()
}

/// `help`, `help <command>`, `?` and `commands`: lines the command line answers itself.
fn is_console_help(line: &str) -> bool {
    line.split_whitespace().next().is_some_and(|w| ["help", "?", "commands"].iter().any(|h| w.eq_ignore_ascii_case(h)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::unreachable)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_long_work_in_the_background_asks_for_attention() {
        let mut app = AstroTApp::new().without_splash();
        let pass = |focused: bool| {
            let ctx = egui::Context::default();
            let mut raw = egui::RawInput::default();
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().focused = Some(focused);
            ctx.begin_pass(raw);
            ctx
        };
        // a long task ends in the background: one request
        app.busy_since = Some(0.0);
        app.time = ATTENTION_AFTER + 1.0;
        app.attention_after_work(&pass(false));
        assert_eq!(app.attention_requests, 1);
        // a short one, or one ending with the window in front: none
        app.busy_since = Some(app.time - 1.0);
        app.attention_after_work(&pass(false));
        app.busy_since = Some(0.0);
        app.attention_after_work(&pass(true));
        assert_eq!(app.attention_requests, 1);
        assert!(app.busy_since.is_none());
    }

    #[test]
    fn a_folder_dropped_goes_to_the_frame_window_on_top() {
        let mut app = AstroTApp::new().without_splash();
        let dir = std::env::temp_dir().join(format!("astrot_drop_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        app.ui_action(UiAction::Registration).unwrap();
        app.ui_action(UiAction::Stacking).unwrap();
        app.drop_paths(vec![dir.clone()]);
        let folder = |kind: &WindowKind| match kind {
            WindowKind::Stacking(f) => Some(f.folder.clone()),
            WindowKind::Registration(f) => Some(f.folder.clone()),
            _ => None,
        };
        let shown = dir.to_string_lossy().into_owned();
        let top = app.state.windows.last().unwrap();
        assert!(matches!(top.kind, WindowKind::Stacking(_)));
        assert_eq!(folder(&top.kind).as_deref(), Some(shown.as_str()));
        let reg = app.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Registration(_))).unwrap();
        assert_ne!(folder(&reg.kind).as_deref(), Some(shown.as_str()), "only the window on top takes the folder");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn blending_an_image_with_itself_asks_for_a_second_image() {
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("one.fit", astrot_core::Image::filled(8, 8, 3, 0.5).unwrap(), None);
        let win = app.show_doc(doc);
        app.state.activate(win);
        for (command, own) in [("blend", "base"), ("star_recomposition", "starless")] {
            let id = app.open_tool(command).unwrap();
            if let Some(WindowKind::Tool { values, .. }) = app.state.window_mut(id).map(|w| &mut w.kind) {
                values["file"] = serde_json::json!(doc);
                values[own] = serde_json::json!(doc);
            }
            let err = app.apply_tool(id).unwrap_err();
            assert!(err.contains(crate::l10n::t("The two images are the same: open a second image and choose it.")), "{command}: {err}");
            assert!(app.session.doc(doc).unwrap().history.is_empty());
            app.close_window(id);
        }
    }

    #[test]
    fn the_history_names_the_commands_typed_in_the_console() {
        for (entry, raw) in
            [("fmedian {\"amount\":1.0,\"ksize\":3}", "fmedian"), ("autostretch {\"linked\":false}", "autostretch"), ("neg", "neg")]
        {
            let (shown, tip) = history_label(entry);
            assert_ne!(shown, raw, "{entry}");
            assert!(tip.is_some_and(|t| t.starts_with(raw)), "{entry}");
        }
        assert_eq!(history_label("asinh {\"beta\":10.0}").0, crate::l10n::t("ArcSinh Stretch"));
    }

    #[test]
    fn the_history_becomes_a_script_of_the_script_console() {
        let entries = vec!["asinh {\"beta\":10.0}".to_string(), "invert_mask".to_string(), "crop not-json".to_string()];
        let text = history_script("m31.fit", &entries);
        assert!(text.contains("Tools.run(\"asinh\", {\"beta\":10.0}, view);"), "{text}");
        assert!(text.contains("Tools.run(\"invert_mask\", {}, view);"), "{text}");
        assert!(text.contains("  // crop not-json"), "{text}");
        assert!(text.contains("App.activeWindow()") && text.ends_with("}\n"), "{text}");
    }

    #[test]
    fn the_working_folder_falls_back_to_a_writable_one() {
        let writable = std::env::temp_dir();
        assert_eq!(writable_working_dir(&writable), writable);
        // the folder chosen in the last session comes first, unless it is gone
        let chosen_before = writable.join("chosen");
        std::fs::create_dir_all(&chosen_before).unwrap();
        assert_eq!(starting_folder(&chosen_before.display().to_string(), &writable), chosen_before);
        std::fs::remove_dir(&chosen_before).unwrap();
        for gone in [chosen_before.display().to_string(), String::new()] {
            assert_eq!(starting_folder(&gone, &writable), writable);
        }
        // A folder that does not exist cannot take a file, like a read-only installation folder.
        let missing = writable.join(format!("astrot-no-such-folder-{}", std::process::id())).join("deeper");
        let chosen = writable_working_dir(&missing);
        assert_ne!(chosen, missing);
        assert!(dir_is_writable(&chosen), "{}", chosen.display());
    }

    #[test]
    fn debayer_menu_opens_the_tstar_edge_aware_dialog_by_default() {
        let mut app = AstroTApp::new().without_splash();
        let image = astrot_core::Image::from_planar(8, 6, 1, vec![0.25; 48]).unwrap();
        let doc = app.session.add_image("debayer_menu_test.fit", image, None);
        app.show_doc(doc);
        let item = menus::find("Process/Channel Operations/Debayer").expect("Debayer is in the menu");
        app.invoke_menu(item).expect("the menu opens the Debayer tool");
        let values = app
            .state
            .windows
            .iter()
            .find_map(|window| match &window.kind {
                WindowKind::Tool { command, target: Some(target), values, .. } if command == "debayer" && *target == doc => Some(values),
                _ => None,
            })
            .expect("the tool is attached to the active image");
        assert_eq!(values["pattern"], "auto");
        assert_eq!(values["method"], "edge", "the first interpolation method is Edge-aware");
    }

    /// A menu entry whose command takes no options is an action: it runs on the active image and
    /// opens no window with an empty form. The ten parameterless tools of the menus are all like
    /// that, and the reference runs them at once.
    #[test]
    fn a_tool_without_parameters_runs_instead_of_opening_an_empty_form() {
        let mut app = AstroTApp::new().without_splash();
        let image = astrot_core::Image::from_planar(4, 3, 1, vec![0.1; 12]).unwrap();
        let doc = app.session.add_image("rotation_tool_test.fit", image, None);
        app.show_doc(doc);
        let before = app.state.windows.len();
        let opened = app.open_tool("info").expect("the parameterless tool runs");
        assert_eq!(opened, doc);
        assert_eq!(app.state.windows.len(), before, "no empty tool window is opened");
        let d = app.session.doc(doc).expect("the document");
        assert_eq!((d.image.width(), d.image.height()), (4, 3), "the frame is untouched");
    }

    #[test]
    fn debayer_menu_applies_the_selected_tstar_bilinear_kernel() {
        let (w, h) = (8usize, 6usize);
        let raw: Vec<f32> = (0..w * h).map(|i| ((i * 17 % 101) as f32) / 100.0).collect();
        let image = astrot_core::Image::from_planar(w, h, 1, raw.clone()).unwrap();
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("debayer_bilinear_test.fit", image, None);
        app.show_doc(doc);
        let item = menus::find("Process/Channel Operations/Debayer").expect("Debayer is in the menu");
        app.invoke_menu(item).expect("the menu opens the Debayer tool");
        let tool_id = app
            .state
            .windows
            .iter()
            .find_map(|window| match &window.kind {
                WindowKind::Tool { command, target: Some(target), .. } if command == "debayer" && *target == doc => Some(window.id),
                _ => None,
            })
            .expect("the tool is attached to the active image");
        if let WindowKind::Tool { values, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            values["method"] = serde_json::json!("bilinear");
            values["pattern"] = serde_json::json!("GRBG");
        }
        app.apply_tool(tool_id).expect("Apply runs the selected Bilinear method");
        let output = &app.session.doc(doc).unwrap().image;
        let mut expected_engine = astrot_engine::Engine::new();
        expected_engine.image = Some(astrot_core::Image::from_planar(w, h, 1, raw).unwrap());
        expected_engine.exec_json("debayer", &serde_json::json!({"sequence": null, "pattern": "GRBG", "method": "bilinear"})).unwrap();
        let expected = expected_engine.image.unwrap();
        assert_eq!(output.data(), expected.data());
        assert!(output.meta.plan_float, "the output remains float-backed");
        assert_eq!(app.session.doc(doc).unwrap().undo.len(), 1);
        assert!(app.state.window(tool_id).is_none(), "successful Apply closes the dialog");
    }

    #[test]
    fn tstar_debayer_integer_input_stays_float_through_default_save() {
        use astrot_core::{CardValue, SampleFormat};

        let dir = std::env::temp_dir().join(format!("astrot_debayer_float_save_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (8usize, 6usize);
        let scale = 1.0f32 / 65_535.0f32;
        let raw: Vec<f32> = (0..w * h).map(|i| ((i * 7919 % 65_536) as f32) * scale).collect();
        let mut source = astrot_core::Image::from_planar(w, h, 1, raw).unwrap();
        source.meta.source_format = Some(SampleFormat::U16);
        source.meta.set("BAYERPAT", CardValue::Str("GRBG".into()), "");
        astrot_io::save(dir.join("in.fit"), &source, &astrot_io::SaveOptions { sample: SampleFormat::U16, ..Default::default() }).unwrap();

        let mut app = AstroTApp::new().without_splash();
        app.session.engine.cwd = dir.clone();
        let doc = app.session.open(std::path::Path::new("in.fit")).unwrap();
        app.show_doc(doc);
        let item = menus::find("Process/Channel Operations/Debayer").expect("Debayer is in the menu");
        app.invoke_menu(item).expect("the menu opens the Debayer tool");
        let tool_id = app
            .state
            .windows
            .iter()
            .find_map(|window| match &window.kind {
                WindowKind::Tool { command, target: Some(target), .. } if command == "debayer" && *target == doc => Some(window.id),
                _ => None,
            })
            .expect("the tool is attached to the opened U16 image");
        if let WindowKind::Tool { values, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            values["pattern"] = serde_json::json!("GRBG");
            values["method"] = serde_json::json!("edge");
        }
        app.apply_tool(tool_id).expect("Apply runs Edge-aware on normalized input");
        let result = app.session.doc(doc).unwrap().image.clone();
        assert_eq!(result.meta.source_format, Some(SampleFormat::U16));
        assert!(result.meta.plan_float, "the in-memory demosaic result stays float-backed");
        app.session.save(doc, std::path::Path::new("out.fit")).unwrap();
        let saved = astrot_io::load(dir.join("out.fit")).unwrap();
        assert_eq!(saved.meta.source_format, Some(SampleFormat::F32), "the default save preserves the float output");
        assert_eq!(saved.data(), result.data(), "the default save round-trips every unquantized output sample");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ghs_apply_keeps_the_dialog_open_and_resets_only_iterative_intensity_controls() {
        let mut app = AstroTApp::new().without_splash();
        let image = astrot_core::Image::from_planar(2, 1, 3, vec![0.25, 0.35, 0.45, 0.55, 0.65, 0.75]).unwrap();
        let doc = app.session.add_image("ghs_iterative_apply.fit", image, None);
        let image_window = app.show_doc(doc);
        app.state.activate(image_window);
        let tool_id = app.open_tool("ghs").unwrap();
        if let WindowKind::Tool { values, preview, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            assert!(*preview, "the window opens GHS with Preview checked");
            values["d"] = serde_json::json!(3.0);
            values["b"] = serde_json::json!(2.0);
            values["sp"] = serde_json::json!(0.25);
            values["lp"] = serde_json::json!(0.02);
            values["hp"] = serde_json::json!(0.98);
            values["bp"] = serde_json::json!(0.1);
            values["colour"] = serde_json::json!("Saturation");
            values["channel_red"] = serde_json::json!(false);
        }

        let revision_before = app.session.doc(doc).unwrap().revision;
        app.apply_tool(tool_id).expect("GHS Apply commits the transform");
        let window = app.state.window(tool_id).expect("the GHS dialog stays open");
        match &window.kind {
            WindowKind::Tool { command, target, values, preview } => {
                assert_eq!(command, "ghs");
                assert_eq!(*target, Some(doc));
                assert!(*preview);
                assert_eq!(values["d"], 0.0);
                assert_eq!(values["b"], 0.0);
                assert_eq!(values["bp"], 0.0);
                assert_eq!(values["sp"], 0.25);
                assert_eq!(values["lp"], 0.02);
                assert_eq!(values["hp"], 0.98);
                assert_eq!(values["colour"], "Saturation");
                assert_eq!(values["channel_red"], false);
            }
            _ => unreachable!(),
        }
        let document = app.session.doc(doc).unwrap();
        assert_eq!(document.revision, revision_before + 1);
        assert_eq!(document.undo.len(), 1, "the committed GHS operation is undoable");
    }

    #[test]
    fn the_ghs_dialog_draws_the_histogram_curve_and_clipping_numbers() {
        let (w, h) = (48usize, 32usize);
        // A frame of three levels, so the clipping numbers are known before the test starts.
        let data: Vec<f32> = (0..w * h)
            .map(|i| match (i * 7) % 3 {
                0 => 0.0,
                1 => 0.5,
                _ => 1.0,
            })
            .collect();
        let source = astrot_core::Image::from_planar(w, h, 1, data).unwrap();
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("ghs_histogram.fit", source, None);
        app.show_doc(doc);
        let item = menus::find("Process/Stretch Tools/GHS (Generalized Hyperbolic)").expect("the GHS action is reachable from the menu");
        app.invoke_menu(item).expect("the menu opens the GHS tool");
        let tool_id = app
            .state
            .windows
            .iter()
            .find_map(|win| match &win.kind {
                WindowKind::Tool { command, target: Some(target), .. } if command == "ghs" && *target == doc => Some(win.id),
                _ => None,
            })
            .expect("the GHS window is attached to the active image");
        let mut host = crate::snapshot::Headless::new(1200.0, 900.0, 1.0);
        // the frame is measured on a background thread: wait for it however slow the machine is
        frames_until(&mut host, &mut app, |app| app.ghs_panels.get(&tool_id).is_some_and(|p| !p.data().per_channel.is_empty()));
        for name in ["histlog", "histgrid", "histcurve", "histstats"] {
            assert!(app.widget_rects.contains_key(&format!("window.{tool_id}.{name}")), "{name} is drawn");
        }
        let panel = app.ghs_panels.get(&tool_id).expect("the panel is cached for the window");
        assert_eq!(panel.data().per_channel.len(), 1, "a mono frame feeds one channel");
        assert_eq!(panel.data().per_channel[0].len(), crate::ghsdialog::BINS);
        assert_eq!(panel.data().curve.len(), crate::ghsdialog::BINS);
        assert!(!panel.data().ghost.is_empty(), "the ghost is captured when the dialog opens");
        let counts = panel.data().per_channel[0].clone();
        assert_eq!(counts[0] + counts[crate::ghsdialog::BINS - 1] + counts[crate::ghsdialog::BINS / 2], (w * h) as u32);
        assert_eq!(panel.data().below[0] + panel.data().above[0], 0, "the reset LP and HP clip nothing");

        // A new stretch factor redraws the curve without measuring the frame again.
        let curve_before = panel.data().curve.clone();
        if let WindowKind::Tool { values, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            values["d"] = serde_json::json!(2.0);
        }
        host.frame(&mut app);
        let curve_after = app.ghs_panels.get(&tool_id).unwrap().data().curve.clone();
        assert_ne!(curve_before, curve_after, "the curve follows the stretch factor");

        // Applying the stretch keeps the dialog open and turns the old histogram into the ghost.
        let ghost_before = app.ghs_panels.get(&tool_id).unwrap().data().ghost.clone();
        app.apply_tool(tool_id).expect("the stretch applies");
        frames_until(&mut host, &mut app, |app| app.ghs_panels.get(&tool_id).is_some_and(|p| p.data().per_channel != ghost_before));
        let panel = app.ghs_panels.get(&tool_id).expect("the window is still open");
        assert_eq!(panel.data().ghost, ghost_before, "the ghost stays the frame the dialog opened on");
        assert_ne!(panel.data().per_channel, ghost_before, "the live histogram is the stretched frame");
        assert!(app.widget_rects.contains_key(&format!("window.{tool_id}.apply")), "the dialog is still there");
    }

    /// Draws frames until `done` holds, for results that arrive from a background thread; a slow
    /// machine only waits longer. Gives up after 30 s, leaving the assertions to report.
    fn frames_until(host: &mut crate::snapshot::Headless, app: &mut AstroTApp, done: impl Fn(&AstroTApp) -> bool) {
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(30) {
            host.frame(app);
            if done(app) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn the_pcc_distribution_dialog_draws_the_two_panels_of_the_file() {
        let dir = std::env::temp_dir().join(format!("astrot_pcc_dialog_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        std::fs::write(
            dir.join("pcc.csv"),
            "panel,cat,img,slope,intercept\nRG,0.5,0.62,1.20,0.02\nRG,1.0,1.18,1.20,0.02\nBG,0.4,0.45,1.10,0.01\nBG,0.9,0.97,1.10,0.01\n",
        )
        .expect("the distribution file");
        let mut app = AstroTApp::new().without_splash();
        app.session.engine.cwd = dir.clone();
        let doc = app.session.add_image("pcc.fit", astrot_core::Image::new(16, 16, 1).unwrap(), None);
        app.show_doc(doc);
        app.open_tool("pcc_distribution").expect("the window of the chart");
        let tool_id = app
            .state
            .windows
            .iter()
            .find_map(|win| match &win.kind {
                WindowKind::Tool { command, .. } if command == "pcc_distribution" => Some(win.id),
                _ => None,
            })
            .expect("the distribution window is open");
        if let WindowKind::Tool { values, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            values["dist"] = serde_json::json!("pcc.csv");
        }
        let mut host = crate::snapshot::Headless::new(1200.0, 900.0, 1.0);
        for _ in 0..8 {
            host.frame(&mut app);
        }
        assert!(app.widget_rects.contains_key(&format!("window.{tool_id}.distplot")), "the plots are drawn");
        let distribution = app.dist_plots.get(&tool_id).and_then(|c| c.shown()).expect("the plot is read from the file");
        assert_eq!(distribution.rg.points.len(), 2);
        assert_eq!(distribution.bg.points.len(), 2);
        assert!((distribution.rg.slope - 1.20).abs() < 1e-9);
        // The window follows the file: rewriting it updates the two panels without reopening.
        std::fs::write(dir.join("pcc.csv"), "panel,cat,img,slope,intercept\nRG,0.5,0.6,1.0,0.0\nBG,0.5,0.6,1.0,0.0\n")
            .expect("the file again");
        host.frame(&mut app);
        let distribution = app.dist_plots.get(&tool_id).and_then(|c| c.shown()).expect("the plot again");
        assert_eq!(distribution.rg.points.len(), 1, "the new file has a single R/G point");
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    #[test]
    fn soft_proof_previews_the_print_without_touching_the_frame_until_apply() {
        let (w, h) = (48usize, 32usize);
        // The proof of a print needs a colour frame.
        let mut data = vec![0.0f32; w * h * 3];
        for i in 0..w * h {
            let t = i as f32 / (w * h) as f32;
            data[i] = 0.2 + 0.6 * t;
            data[w * h + i] = 0.3 + 0.4 * t;
            data[2 * w * h + i] = 0.5 + 0.3 * t;
        }
        let source = astrot_core::Image::from_planar(w, h, 3, data).unwrap();
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("soft_proof_test.fit", source.clone(), None);
        app.show_doc(doc);
        let tool_id = app.open_tool("soft_proof").expect("the soft proof tool opens");
        if let WindowKind::Tool { preview, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            *preview = true;
        }
        let mut host = crate::snapshot::Headless::new(1200.0, 900.0, 1.0);
        for _ in 0..8 {
            host.frame(&mut app);
        }
        // The print renders over the frame, but the document pixels stay as they were.
        assert!(app.preview_for(doc).is_some(), "the soft proof preview renders over the frame");
        assert_eq!(app.session.doc(doc).unwrap().image.data(), source.data(), "the preview does not write the frame");
        // Preview off shows the frame as it is, not the print.
        if let WindowKind::Tool { preview, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            *preview = false;
        }
        assert!(app.preview_for(doc).is_none(), "without Preview the frame shows as it is");
        // Apply is the only step that writes the proof into the frame.
        app.apply_tool_in(tool_id, false).expect("Apply runs the proof");
        assert_ne!(app.session.doc(doc).unwrap().image.data(), source.data(), "Apply writes the proof into the frame");
    }

    #[test]
    fn isophote_result_opens_the_profile_viewer_and_a_second_fit_refreshes_it() {
        let mut app = AstroTApp::new().without_splash();
        let data = serde_json::json!({"rows": [
            {"sma": 1.0, "intens": 100.0, "eps": 0.1, "pa_deg": 10.0},
            {"sma": 2.0, "intens": 80.0, "eps": 0.2, "pa_deg": 12.0},
            {"sma": 3.0, "intens": 50.0, "eps": 0.3, "pa_deg": 15.0},
        ]});
        app.update_display_overlays(1, "isophote", false, Some(&data));
        let id = app
            .state
            .windows
            .iter()
            .find_map(|w| match &w.kind {
                WindowKind::IsophoteViewer(st) => {
                    assert_eq!(st.rows.len(), 3);
                    assert!((st.rows[0].sma - 1.0).abs() < 1e-9);
                    assert!((st.rows[2].intens - 50.0).abs() < 1e-9);
                    Some(w.id)
                }
                _ => None,
            })
            .expect("the isophote fit opens its profile window");
        let mut host = crate::snapshot::Headless::new(1200.0, 900.0, 1.0);
        for _ in 0..6 {
            host.frame(&mut app);
        }
        // A second fit refreshes the same window instead of opening another one.
        let more = serde_json::json!({"rows": [{"sma": 5.0, "intens": 20.0, "eps": 0.4, "pa_deg": 20.0}]});
        app.update_display_overlays(1, "isophote", false, Some(&more));
        let count = app.state.windows.iter().filter(|w| matches!(w.kind, WindowKind::IsophoteViewer(_))).count();
        assert_eq!(count, 1, "a second fit refreshes the same window");
        if let Some(w) = app.state.window(id)
            && let WindowKind::IsophoteViewer(st) = &w.kind
        {
            assert_eq!(st.rows.len(), 1);
            assert!((st.rows[0].sma - 5.0).abs() < 1e-9);
        }
    }

    #[test]
    fn clahe_menu_uses_a_debounced_dialog_preview_then_applies_the_same_result() {
        let (w, h) = (64usize, 48usize);
        let data: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                ((x * 17.0 + y * 31.0 + (x * y) % 11.0) % 255.0) / 255.0
            })
            .collect();
        let source = astrot_core::Image::from_planar(w, h, 1, data).unwrap();
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("clahe_menu_test.fit", source.clone(), None);
        let mask: astrot_core::Samples = (0..w * h).map(|i| if i % w < w / 2 { 0.0 } else { 1.0 }).collect();
        app.session.docs.iter_mut().find(|d| d.id == doc).unwrap().mask = Some(mask);
        // A stale mask from another view must not override the target document's own mask.
        app.session.engine.mask = Some(vec![0.0; w * h].into());
        app.show_doc(doc);
        let item = menus::find("Process/Filters & Enhancement/CLAHE").expect("the CLAHE action is reachable from the menu");
        app.invoke_menu(item).expect("the menu opens the CLAHE tool");
        let tool_id = app
            .state
            .windows
            .iter()
            .find_map(|win| match &win.kind {
                WindowKind::Tool { command, target: Some(target), values, preview } if command == "clahe" && *target == doc => {
                    assert!(*preview, "the CLAHE dialog opens with Preview checked");
                    assert_eq!(values["clip"], 2.0);
                    assert_eq!(values["size"], 8);
                    assert_eq!(values["opacity"], 100.0);
                    Some(win.id)
                }
                _ => None,
            })
            .expect("the tool window is attached to the active image");
        if let WindowKind::Tool { values, preview, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            values["clip"] = serde_json::json!(20.0);
            values["size"] = serde_json::json!(4);
            values["opacity"] = serde_json::json!(25.0);
            *preview = false;
        }
        app.reset_tool(tool_id);
        let reset = match &app.state.window(tool_id).unwrap().kind {
            WindowKind::Tool { values, preview, .. } => {
                assert!(*preview, "Reset re-enables Preview as the dialog does");
                values.clone()
            }
            _ => unreachable!(),
        };
        assert_eq!(reset["clip"], 2.0);
        assert_eq!(reset["size"], 8);
        assert_eq!(reset["opacity"], 100.0);

        let mut host = crate::snapshot::Headless::new(1200.0, 900.0, 1.0);
        for _ in 0..12 {
            host.frame(&mut app);
        }
        assert!(
            app.textures.get(&tool_id).is_some_and(|tex| tex.key.starts_with("clahe-dialog:")),
            "the separate CLAHE preview canvas received a rendered texture"
        );
        assert!(app.widget_rects.contains_key(&format!("window.{tool_id}.preview")));
        assert!(app.widget_rects.contains_key(&format!("window.{tool_id}.apply")));
        assert!(app.preview_for(doc).is_none(), "CLAHE preview stays in its dialog instead of replacing the MDI image");
        if let WindowKind::Tool { preview, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            *preview = false;
        }
        host.frame(&mut app);
        assert!(
            app.textures.get(&tool_id).is_some_and(|tex| tex.key.contains(":source:")),
            "unchecked Preview shows the original in the dialog canvas"
        );
        if let WindowKind::Tool { preview, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            *preview = true;
        }
        host.frame(&mut app);

        let values = match &app.state.window(tool_id).unwrap().kind {
            WindowKind::Tool { values, .. } => values.clone(),
            _ => unreachable!(),
        };
        let (preview, pending) = app.tool_preview_for(tool_id, doc, "clahe", &values, true);
        assert!(!pending, "the settled dialog preview is cached");
        let preview = preview.expect("the full-resolution preview").1;
        assert_ne!(preview.data(), source.data(), "the preview shows the processed image");
        let mut expected = astrot_engine::Engine::new();
        expected.image = Some(source.clone());
        expected.mask = app.session.doc(doc).unwrap().mask.clone();
        expected.exec_json("clahe", &values).unwrap();
        assert_eq!(
            preview.data(),
            expected.image.as_ref().unwrap().data(),
            "the preview uses the target document's mask, not the stale engine mask"
        );
        assert_eq!(app.session.doc(doc).unwrap().image.data(), source.data(), "previewing does not mutate the source image");
        app.apply_tool(tool_id).expect("Apply commits the CLAHE result");
        assert!(app.state.window(tool_id).is_none(), "successful Apply closes the dialog");
        assert_eq!(app.session.doc(doc).unwrap().image.data(), preview.data(), "Apply commits exactly the previewed parameters");
        assert_eq!(app.session.doc(doc).unwrap().undo.len(), 1, "the operation is undoable");
    }

    #[test]
    fn snapshot_action_saves_the_active_display_as_png() {
        let dir = std::env::temp_dir().join(format!("astrot_display_snapshot_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = AstroTApp::new().without_splash();
        app.session.engine.cwd = dir.clone();
        let mut image = astrot_core::Image::new(8, 4, 1).unwrap();
        for y in 0..4 {
            for x in 0..8 {
                assert!(image.set(x, y, 0, (y * 8 + x) as f32 / 32.0));
            }
        }
        let expected =
            crate::viewcolor::render(&image, &DisplayOptions { max_width: MAX_VIEW_SIDE, max_height: MAX_VIEW_SIDE, ..app.state.display });
        let doc = app.session.add_image("snapshot_test.fit", image, None);
        let window = app.show_doc(doc);
        app.state.activate(window);
        let view = app.state.window_mut(window).unwrap();
        view.fit = false;
        view.zoom = 1.0;
        view.pan = [0.0, 0.0];

        let item = menus::find("View/Save Display Snapshot (PNG)").expect("the snapshot action is reachable in View");
        app.invoke_menu(item).expect("the active display is exported");
        let path = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().and_then(|e| e.to_str()) == Some("png"))
            .expect("the PNG is created in the working directory");
        let decoder = png::Decoder::new(std::fs::File::open(&path).unwrap());
        let mut reader = decoder.read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (8, 4));
        let mut pixels = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        pixels.truncate(frame.buffer_size());
        assert_eq!(pixels, expected.rgba);

        let view = app.state.window_mut(window).unwrap();
        view.fit = false;
        view.zoom = 100.0;
        view.pan = [0.0, 0.0];
        app.ui_action(UiAction::Snapshot).expect("the zoomed display is exported");
        let zoomed_path = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| candidate != &path && candidate.extension().and_then(|e| e.to_str()) == Some("png"))
            .expect("a second PNG is created for the zoomed view");
        let zoomed_decoder = png::Decoder::new(std::fs::File::open(&zoomed_path).unwrap());
        let mut zoomed_reader = zoomed_decoder.read_info().unwrap();
        let area = crate::mdi::image_area_size(app.state.window(window).unwrap());
        let expected_size = ((area.x - 2.0).ceil() as u32, (area.y - 2.0).ceil() as u32);
        assert_eq!((zoomed_reader.info().width, zoomed_reader.info().height), expected_size);
        let mut zoomed_pixels = vec![0; zoomed_reader.output_buffer_size()];
        let zoomed_frame = zoomed_reader.next_frame(&mut zoomed_pixels).unwrap();
        zoomed_pixels.truncate(zoomed_frame.buffer_size());

        app.state.window_mut(window).unwrap().pan = [1.0, 0.0];
        app.ui_action(UiAction::Snapshot).expect("the panned display is exported");
        let panned_path = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate != &path && candidate != &zoomed_path && candidate.extension().and_then(|e| e.to_str()) == Some("png")
            })
            .expect("a third PNG is created for the panned view");
        let panned_decoder = png::Decoder::new(std::fs::File::open(panned_path).unwrap());
        let mut panned_reader = panned_decoder.read_info().unwrap();
        assert_eq!((panned_reader.info().width, panned_reader.info().height), expected_size);
        let mut panned_pixels = vec![0; panned_reader.output_buffer_size()];
        let panned_frame = panned_reader.next_frame(&mut panned_pixels).unwrap();
        panned_pixels.truncate(panned_frame.buffer_size());
        assert_ne!(panned_pixels, zoomed_pixels, "pan moves the captured viewport across the image");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn show_annotations_are_bound_to_the_document_and_exported() {
        let mut image = astrot_core::Image::filled(200, 200, 1, 0.1).unwrap();
        for (key, value) in [
            ("CRVAL1", 10.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 100.0),
            ("CRPIX2", 100.0),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
        ] {
            image.meta.set(key, astrot_core::CardValue::Real(value), "test WCS");
        }
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("annotations_test.fit", image, None);
        let window = app.show_doc(doc);
        app.state.activate(window);
        app.exec_console_line("show M31 10.0 20.0").expect("the WCS annotation is shown");
        assert_eq!(app.annotation_doc, Some(doc));
        assert_eq!(app.session.engine.annotations.len(), 1);
        let snapshot = app.render_display_snapshot(doc).expect("the annotated snapshot renders");
        let green = snapshot
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| i16::from(pixel[1]) > i16::from(pixel[0]) + 20 && i16::from(pixel[1]) > i16::from(pixel[2]) + 20)
            .count();
        assert!(green > 0, "the saved view contains the annotation crosshair and label");

        let other = app.session.add_image("other_annotations_test.fit", astrot_core::Image::filled(200, 200, 1, 0.1).unwrap(), None);
        app.show_doc(other);
        let other_snapshot = app.render_display_snapshot(other).expect("the second view renders");
        let other_green = other_snapshot
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| i16::from(pixel[1]) > i16::from(pixel[0]) + 20 && i16::from(pixel[1]) > i16::from(pixel[2]) + 20)
            .count();
        assert_eq!(other_green, 0, "annotations from one open image do not leak onto another");
    }

    /// The burnt export of the Annotation Tool on the plate-solved Orion crop (local check).
    #[test]
    #[ignore]
    fn burnt_export_of_orion() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut app = AstroTApp::new().without_splash();
        let doc = app.open_path(&root.join("local/orion/orion_sip.fit").display().to_string()).expect("Orion");
        let window = app.show_doc(doc);
        app.state.activate(window);
        app.state.add_window(
            "Annotation Tool",
            WindowKind::Tool {
                command: "annotate".into(),
                target: Some(doc),
                values: serde_json::json!({"wcs_grid": true, "show_compass": true, "compass_pos": "Top Left"}),
                preview: false,
            },
            [400.0, 300.0],
        );
        app.save_burnt(doc, &root.join("local/shots/annot_burn.png").display().to_string()).expect("burnt");
    }

    #[test]
    fn wcs_grid_menu_action_toggles_the_same_layer_in_snapshot() {
        let mut image = astrot_core::Image::filled(64, 64, 1, 0.1).unwrap();
        for (key, value) in [
            ("CRVAL1", 10.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 32.0),
            ("CRPIX2", 32.0),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
        ] {
            image.meta.set(key, astrot_core::CardValue::Real(value), "WCS grid UI test");
        }
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("wcs_grid_overlay_test.fit", image, None);
        let window = app.show_doc(doc);
        app.state.activate(window);
        let baseline = app.render_display_snapshot(doc).expect("the unannotated image");
        let action = menus::find("View/Toggle WCS Grid & Compass").expect("the grid action is accessible in the View menu");
        app.invoke_menu(action).expect("a plate-solved image enables the grid");
        assert!(app.wcs_grid_visible);
        let visible = app.render_display_snapshot(doc).expect("the grid and compass are captured");
        assert_ne!(baseline.data, visible.data);
        let red_or_blue = visible
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| (pixel[0] > pixel[1] && pixel[0] > pixel[2]) || (pixel[2] > pixel[0] && pixel[2] > pixel[1]))
            .count();
        assert!(red_or_blue > 20, "the raster contains the WCS coordinate grid: {red_or_blue}");
        app.invoke_menu(action).expect("the same action hides the grid");
        assert!(!app.wcs_grid_visible);
        let hidden = app.render_display_snapshot(doc).expect("the grid is removed from the captured image");
        assert_eq!(baseline.data, hidden.data);

        let no_wcs = app.session.add_image("no_wcs.fit", astrot_core::Image::filled(32, 32, 1, 0.1).unwrap(), None);
        app.show_doc(no_wcs);
        assert!(app.invoke_menu(action).is_err(), "the menu does not create a fabricated sky grid");
    }

    #[test]
    fn findstar_outcome_is_routed_to_snapshot_and_clearstar_removes_the_overlay() {
        let mut image = astrot_core::Image::new(64, 64, 1).unwrap();
        for y in 0..64 {
            for x in 0..64 {
                let (dx, dy) = (x as f64 + 0.5 - 32.0, y as f64 + 0.5 - 32.0);
                let value = 0.05 + 0.5 * (-(dx * dx + dy * dy) / (2.0 * 1.6 * 1.6)).exp() as f32;
                assert!(image.set(x, y, 0, value));
            }
        }
        let mut app = AstroTApp::new().without_splash();
        app.session.engine.selection = Some(astrot_engine::Selection { x: 0, y: 0, w: 64, h: 64 });
        let doc = app.session.add_image("findstar_overlay_test.fit", image, None);
        let window = app.show_doc(doc);
        app.state.activate(window);
        app.control("engine.execute", &serde_json::json!({"doc": doc, "command": "findstar", "params": {}}))
            .expect("the explicit-document control path runs findstar and routes its Outcome.data");
        assert_eq!(app.star_overlay_doc, Some(doc));
        assert!(!app.star_overlays.is_empty(), "the command Outcome.data reached the UI state");
        let with_stars = app.render_display_snapshot(doc).expect("the star overlay is snapshotted");
        let violet = with_stars.data.as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 100 && pixel[2] > 180 && pixel[1] < 100).count();
        assert!(violet > 20, "the saved image contains the saturated fitted PSF outline: {violet}; measurements={:?}", app.star_overlays);

        app.control("engine.execute", &serde_json::json!({"doc": doc, "command": "clearstar", "params": {}}))
            .expect("the explicit-document control path routes clearstar to the image overlay");
        assert!(app.star_overlays.is_empty());
        let without_stars = app.render_display_snapshot(doc).expect("the cleared image is snapshotted");
        assert!(
            !without_stars.data.as_chunks::<4>().0.iter().any(|pixel| pixel[0] > 100 && pixel[2] > 180 && pixel[1] < 100),
            "clearstar removes the saturated-star layer from the saved image"
        );
    }

    #[test]
    fn tilt_command_outcome_is_routed_to_snapshot_and_tilt_clear_removes_it() {
        let mut image = astrot_core::Image::new(200, 200, 1).unwrap();
        let stars = [(100.0, 100.0), (10.0, 10.0), (190.0, 10.0), (10.0, 190.0), (190.0, 190.0)];
        for y in 0..200 {
            for x in 0..200 {
                let mut value = 0.05_f32;
                for (star_x, star_y) in stars {
                    let (dx, dy) = (x as f64 + 0.5 - star_x, y as f64 + 0.5 - star_y);
                    value += 0.5 * (-(dx * dx + dy * dy) / (2.0 * 1.6 * 1.6)).exp() as f32;
                }
                assert!(image.set(x, y, 0, value));
            }
        }
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("tilt_overlay_test.fit", image, None);
        let window = app.show_doc(doc);
        app.state.activate(window);
        app.run_on_active("tilt", &serde_json::json!({})).expect("the synthetic sensor tilt is measured");
        assert_eq!(app.tilt_overlay_doc, Some(doc));
        let metrics = app.tilt_overlay.expect("the command outcome's tilt values are kept");
        assert!(metrics.quadrants.iter().all(|value| *value > 0.0));
        let before = app.render_display_snapshot(doc).expect("the tilt overlay is snapshotted");
        let peach_count = |data: &[u8]| {
            data.as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| u16::from(pixel[0]) > u16::from(pixel[1]) + 20 && pixel[1] > pixel[2] && pixel[2] > 80)
                .count()
        };
        let before_peach = peach_count(&before.data);
        assert!(before_peach > 100, "the snapshot includes the tilt polygon and labels: {before_peach}");
        app.exec_console_line("tilt clear").expect("the tilt overlay is cleared through the real command path");
        assert!(app.tilt_overlay.is_none(), "`tilt clear` clears the displayed diagnostics");
        let after = app.render_display_snapshot(doc).expect("the cleared view is snapshotted");
        let after_peach = peach_count(&after.data);
        assert_eq!(after_peach, 0, "the cleared snapshot no longer contains the peach tilt layer");
    }

    #[test]
    fn saved_snapshot_includes_plan_wcs_distortion_when_enabled() {
        let mut image = astrot_core::Image::filled(96, 72, 1, 0.1).unwrap();
        for (key, value) in [
            ("CRVAL1", 10.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 48.0),
            ("CRPIX2", 36.0),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
            ("A_2_0", 1e-3),
            ("B_0_2", 1e-3),
        ] {
            image.meta.set(key, astrot_core::CardValue::Real(value), "snapshot WCS distortion");
        }
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("disto_snapshot_test.fit", image, None);
        let window = app.show_doc(doc);
        app.state.activate(window);
        let before = app.render_display_snapshot(doc).expect("the image snapshot renders without the overlay");
        app.exec_console_line("disto").expect("the real command enables the diagnostic overlay");
        assert!(app.session.engine.disto);
        let after = app.render_display_snapshot(doc).expect("the image snapshot renders with the overlay");
        assert_ne!(before.data, after.data, "the `disto` layer is composited into the saved image");
        let red = after
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[0] > 80 && pixel[0] > pixel[1] + 30 && pixel[0] > pixel[2] + 30)
            .count();
        assert!(red > 100, "the saved raster contains the Pipeline red distortion vectors");
        app.exec_console_line("disto clear").expect("the real command clears the diagnostic overlay");
        assert!(!app.session.engine.disto);
        let cleared = app.render_display_snapshot(doc).expect("the cleared image snapshot renders");
        assert_eq!(before.data, cleared.data, "the command clears only the WCS diagnostic overlay");
    }

    #[test]
    fn clipboard_snapshot_menu_emits_the_active_display_image() {
        let mut app = AstroTApp::new().without_splash();
        let mut image = astrot_core::Image::new(96, 64, 1).unwrap();
        for y in 0..64 {
            for x in 0..96 {
                assert!(image.set(x, y, 0, (y * 96 + x) as f32 / 6144.0));
            }
        }
        let base =
            crate::viewcolor::render(&image, &DisplayOptions { max_width: MAX_VIEW_SIDE, max_height: MAX_VIEW_SIDE, ..app.state.display });
        let doc = app.session.add_image("clipboard_snapshot_test.fit", image, None);
        let window = app.show_doc(doc);
        app.state.activate(window);
        let view = app.state.window_mut(window).unwrap();
        view.fit = false;
        view.zoom = 1.0;
        view.pan = [0.0, 0.0];
        app.annotation_doc = Some(doc);
        app.session.engine.annotations.push(astrot_engine::Annotation {
            name: "M31".into(),
            ra: 0.0,
            dec: 0.0,
            mag: None,
            kind: None,
            diameter_arcmin: None,
            world_end: None,
            end_position: None,
            position: Some((48.0, 32.0)),
        });
        let expected = app.render_display_snapshot(doc).expect("the displayed image and annotations are rendered");
        assert_ne!(expected.data, base.rgba, "the display snapshot includes the shown annotation");
        let item = menus::find("View/Copy Display Snapshot to Clipboard").expect("clipboard snapshot is reachable in View");
        app.pending.push(Pending::Menu(item));

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), ..Default::default() },
            |ui| app.ui(ui),
        );
        let copied = output
            .platform_output
            .commands
            .iter()
            .find_map(|command| match command {
                egui::OutputCommand::CopyImage(image) => Some(image.clone()),
                _ => None,
            })
            .expect("egui receives the system clipboard image command");
        output.textures_delta.clear();
        assert_eq!(copied.size, [96, 64]);
        let pixels: Vec<u8> = copied.pixels.iter().flat_map(|pixel| pixel.to_array()).collect();
        assert_eq!(pixels, expected.data);
        let marker = copied.pixels[18 * 96 + 48].to_array();
        assert!(marker[1] > 100 && marker[1] > marker[0], "the copied snapshot contains the annotation marker");
        assert!(app.session.log.iter().any(|line| line.text.contains("copy request queued for the clipboard backend")));
        assert!(
            !app.session.log.iter().any(|line| line.text.contains("copied to the system clipboard")),
            "the UI does not claim a backend acknowledgement it cannot observe"
        );
    }

    #[test]
    fn history_jump_restores_the_selected_state_like_tstar() {
        let mut app = AstroTApp::new().without_splash();
        let image = astrot_core::Image::from_planar(8, 8, 1, vec![0.2; 64]).unwrap();
        let doc = app.session.add_image("history_jump.fit", image, None);
        app.show_doc(doc);
        app.exec_console_line("asinh 20").expect("first command applies to the image");
        app.exec_console_line("asinh 40").expect("second command applies to the image");
        let after_two = app.session.doc(doc).expect("doc").image.data()[0];
        let undo_len = app.session.doc(doc).expect("doc").undo.len();
        assert_eq!(undo_len, 2, "two undoable commands are in history");
        app.run_one(Pending::JumpHistory { doc, steps: 2 }).expect("the History jump works");
        let back = app.session.doc(doc).expect("doc").image.data()[0];
        assert!((back - 0.2).abs() < 1e-6 && (after_two - back).abs() > 1e-9, "jumping to [0. Original] restores the untouched pixels");
        app.run_one(Pending::JumpHistory { doc, steps: 0 }).expect("a zero-step jump is a no-op");
    }

    #[test]
    fn a_long_working_folder_keeps_its_end() {
        assert_eq!(folder_line("Folder: %1", "/data/m31", |_| true), "Folder: /data/m31");
        let line = folder_line("Folder: %1", "/data/été/very/long/m31", |l| l.chars().count() <= 18);
        assert!(line.chars().count() <= 18 && line.ends_with("/m31"), "{line}");
    }

    #[test]
    fn the_history_panel_lists_one_row_per_undo_step() {
        let mut app = AstroTApp::new().without_splash();
        let image = astrot_core::Image::from_planar(8, 8, 1, vec![0.2; 64]).unwrap();
        let doc = app.session.add_image("history_rows.fit", image, None);
        app.show_doc(doc);
        let rows = |app: &AstroTApp| applied_steps(app.session.doc(doc).expect("doc"));
        // The line that created the view is not a step.
        app.session.docs.iter_mut().find(|d| d.id == doc).expect("doc").history.push("Crop from Selection (ROI)".into());
        assert!(rows(&app).is_empty());
        app.exec_console_line("asinh 20").expect("first command");
        app.exec_console_line("asinh 40").expect("second command");
        assert_eq!(rows(&app).len(), 2);
        assert!(rows(&app).iter().all(|r| r.starts_with("asinh ")), "the rows keep the settings: {:?}", rows(&app));
        app.run_one(Pending::JumpHistory { doc, steps: 1 }).expect("one step back");
        assert_eq!(rows(&app).len(), 1);
    }

    #[test]
    fn console_clear_empties_the_log_and_reports_the_action() {
        let mut app = AstroTApp::new().without_splash();
        let before = app.session.log.len();
        app.session.log(LogLevel::Info, "a first line");
        app.session.log(LogLevel::Error, "a second line");
        assert_eq!(app.session.log.len(), before + 2);
        app.run_one(Pending::ClearConsole).expect("the console clears");
        assert_eq!(app.session.log.len(), 1, "only the action notice remains after clearing");
        assert!(app.session.log[0].text.contains("cleared"), "the action is logged honestly");
    }

    #[test]
    fn the_close_command_closes_the_window_of_the_image() {
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("x.fit", astrot_core::Image::new(8, 8, 1).unwrap(), None);
        let window = app.show_doc(doc);
        app.exec_console_line("close").expect("close runs");
        assert!(app.pending.iter().any(|p| matches!(p, Pending::CloseWindow(w) if *w == window)), "the window goes with the image");
    }

    #[test]
    fn settings_window_applies_language_and_engine_options_immediately() {
        let mut app = AstroTApp::new().without_splash();
        app.settings_persist = false;
        let id = app.open_settings_window();
        let draft = match app.state.window(id).map(|w| &w.kind) {
            Some(WindowKind::Settings { draft }) => (**draft).clone(),
            other => panic!("expected the Settings window draft, got {other:?}"),
        };
        let mut edited = draft;
        edited.language = crate::l10n::Lang::It;
        edited.threads = 2;
        edited.fits_ext = "fts".into();
        edited.default_stretch = astrot_stretch::display::DisplayMode::AutoStretch;
        app.run_one(Pending::ApplySettings { id, draft: Box::new(edited) }).expect("the Settings OK applies the draft");
        assert_eq!(app.settings.language, crate::l10n::Lang::It);
        assert_eq!(app.session.engine.threads, Some(2), "the engine honors the setcpu preference");
        assert_eq!(app.session.engine.fits_ext, "fts");
        assert_eq!(app.tr("Settings"), "Impostazioni", "chrome labels translate immediately");
        assert_eq!(app.tr("Console"), "Console");
        assert!(app.state.window(id).is_none(), "OK closes the Settings window");
        assert!(app.session.log.iter().any(|l| l.text.contains("session only")), "the non-persisting mode is logged honestly");
        // Stale ids do not crash: closing twice and applying again is an honest no-op path.
        let id2 = app.open_settings_window();
        assert_ne!(id2, 0);
        assert!(matches!(app.state.window(id2).map(|w| &w.kind), Some(WindowKind::Settings { .. })));
    }

    #[test]
    fn script_dir_prefers_the_settings_directory() {
        let dir = std::env::temp_dir().join(format!("astrot_script_scan_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(choose_script_dir(&dir, ""), dir, "a plain directory falls back to itself");
        let user_dir = std::env::temp_dir().join(format!("astrot_script_user_{}", std::process::id()));
        std::fs::create_dir_all(&user_dir).unwrap();
        assert_eq!(choose_script_dir(&dir, user_dir.to_str().unwrap_or_default()), user_dir, "the settings extra scripts directory wins");
        std::fs::remove_dir_all(&user_dir).ok();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn apply_mask_dialog_lists_saved_and_view_masks_and_attaches_the_picked_one() {
        let mut app = AstroTApp::new().without_splash();
        let doc_a = app.session.add_image("first.fit", astrot_core::Image::filled(4, 4, 1, 0.5).unwrap(), None);
        let _doc_b = app.session.add_image("second.fit", astrot_core::Image::filled(2, 2, 3, 0.8).unwrap(), None);
        app.show_doc(doc_a);
        // The registry holds the mask created on the active image (the "Save Mask" flow).
        app.session.engine.masks.insert("stars".to_string(), (vec![1.0; 16].into(), 4, 4));
        let rows = app.apply_mask_entries(Some(doc_a));
        let (saved_display, _, _) = rows.iter().find(|(_, k, v)| k == "stars" && !*v).expect("[Saved] row of the registry mask").clone();
        assert!(saved_display.starts_with("[Saved]"), "{saved_display}");
        let (view_display, _, _) = rows.iter().find(|(_, k, v)| k == "second.fit" && *v).expect("[View] row of the other image").clone();
        assert!(view_display.starts_with("[View]"), "{view_display}");

        // [Saved]: applying attaches the registry mask through the mask_select command.
        let item = menus::find("Mask/Apply Mask...").expect("Apply Mask is in the AstroT menu");
        app.invoke_menu(item).expect("the menu opens the Apply Mask dialog");
        let tool_id = app
            .state
            .windows
            .iter()
            .find_map(|window| match &window.kind {
                WindowKind::Tool { command, target: Some(target), .. } if command == "apply_mask" && *target == doc_a => Some(window.id),
                _ => None,
            })
            .expect("the dialog is attached to the active image");
        if let WindowKind::Tool { values, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            values["sel"] = serde_json::json!(saved_display);
        }
        app.apply_tool(tool_id).expect("the saved mask attaches");
        let d = app.session.doc(doc_a).unwrap();
        assert_eq!(d.mask.as_ref().expect("a mask is attached").len(), 16);
        assert!(d.undo.iter().any(|s| s.label == "mask_select"), "the attachment is undoable");
        assert!(!app.state.windows.iter().any(|w| w.id == tool_id), "OK closes the dialog");

        // [View]: the 2x2 colour view becomes a BT.709 luminance mask resized to 4x4.
        app.invoke_menu(item).expect("the dialog opens again");
        let tool_id = app
            .state
            .windows
            .iter()
            .find_map(|window| match &window.kind {
                WindowKind::Tool { command, .. } if command == "apply_mask" => Some(window.id),
                _ => None,
            })
            .expect("the dialog reopened");
        if let WindowKind::Tool { values, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            values["sel"] = serde_json::json!(view_display);
        }
        app.apply_tool(tool_id).expect("the view mask attaches");
        let d = app.session.doc(doc_a).unwrap();
        let mask = d.mask.as_ref().unwrap();
        assert_eq!(mask.len(), 16);
        assert!(mask.iter().all(|v| (*v - 0.8).abs() < 0.02), "flat 0.8 planes -> 0.8 luminance");
        assert!(
            app.session.log.iter().any(|l| l.text.contains("Applied mask resized to match image.")),
            "the resize note of applyMaskAction is logged"
        );
        assert!(app.session.log.iter().any(|l| l.text.contains("Mask Applied: second.fit")), "the Mask Applied line names the picked view");
    }

    #[test]
    fn save_mask_name_pending_stores_the_document_mask_in_the_registry() {
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("m.fit", astrot_core::Image::filled(4, 4, 1, 0.5).unwrap(), None);
        app.session.attach_mask(doc, vec![0.5; 16], "create_mask").expect("attach works");
        app.pending.push(Pending::SaveMaskName { doc, name: "neb".to_string() });
        app.run_pending();
        let (data, w, h) = app.session.engine.masks.get("neb").expect("the mask joined the registry");
        assert_eq!((*w, *h), (4, 4));
        assert!(data.iter().all(|v| (*v - 0.5).abs() < 1e-6));
        assert!(app.session.log.iter().any(|l| l.text.contains("Mask saved as 'neb'")));
        // An empty name (the reference's empty QInputDialog answer) stores nothing.
        app.pending.push(Pending::SaveMaskName { doc, name: String::new() });
        app.run_pending();
        assert_eq!(app.session.engine.masks.len(), 1, "empty names are skipped");
    }

    #[test]
    fn create_mask_closes_on_ok_and_then_asks_for_the_name() {
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("m.fit", astrot_core::Image::filled(8, 8, 1, 0.5).unwrap(), None);
        app.show_doc(doc);
        let item = menus::find("Mask/Create Mask...").expect("Create Mask is in the AstroT menu");
        app.invoke_menu(item).expect("the menu opens the Create Mask dialog");
        let tool_id = app
            .state
            .windows
            .iter()
            .find_map(|window| match &window.kind {
                WindowKind::Tool { command, .. } if command == "create_mask" => Some(window.id),
                _ => None,
            })
            .expect("the dialog opened");
        // Binary with nothing drawn is no mask: the window says so and stays.
        assert!(app.apply_tool(tool_id).is_err());
        assert!(app.state.window(tool_id).is_some() && app.message_box.take().is_some());
        let d = app.session.doc(doc).unwrap();
        assert!(d.mask.is_none() && d.undo.is_empty() && d.redo.is_empty(), "nothing is left on the image");
        if let WindowKind::Tool { values, .. } = &mut app.state.window_mut(tool_id).unwrap().kind {
            values["mask_type"] = serde_json::json!("lightness");
        }
        app.apply_tool(tool_id).expect("OK creates the mask");
        let mask = app.session.doc(doc).unwrap().mask.clone().unwrap();
        assert!(mask.iter().all(|v| (*v - 0.5).abs() < 0.02), "the mask is the lightness of the image, not the whole image");
        assert!(app.state.window(tool_id).is_none(), "OK closes the dialog");
        assert!(app.session.doc(doc).unwrap().mask.is_some(), "the mask is on the image");
        assert_eq!(app.mask_name.as_ref().map(|(d, _)| *d), Some(doc), "the name of the mask is asked for");
    }

    /// The dark enhancement window draws the mask the run would apply, and the mask of a file
    /// replaces it.
    #[test]
    fn the_dark_enhancement_window_shows_the_mask_it_would_apply() {
        let mut app = AstroTApp::new().without_splash();
        let mut img = astrot_core::Image::filled(48, 32, 3, 0.5).expect("the frame");
        for y in 12..20 {
            for x in 18..30 {
                for c in 0..3 {
                    img.set(x, y, c, 0.05);
                }
            }
        }
        let doc = app.session.add_image("dark.fit", img, None);
        app.show_doc(doc);
        let values = serde_json::json!({ "scales": 6, "boost": 5.0, "mask_gamma": 1.0, "iterations": 2, "mask": "" });
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0))), ..Default::default() },
            |ui| app.dark_mask_ui(ui, egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 200.0)), 7, Some(doc), &values),
        );
        output.textures_delta.clear();
        let entry = app.dark_masks.inner.get(&7).expect("the preview is built");
        assert!(entry.tex.is_some(), "the darkness mask is drawn: {:?}", entry.error);
        assert!(entry.error.is_none(), "no mask of a file, no note");

        // A mask of the wrong size is reported instead of drawn.
        let dir = std::env::temp_dir().join(format!("astrot_darkmask_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("mask.fit");
        let mask = astrot_core::Image::filled(8, 8, 1, 1.0).expect("the mask");
        astrot_io::save(&path, &mask, &astrot_io::SaveOptions::default()).expect("the mask file");
        let values = serde_json::json!({ "scales": 6, "boost": 5.0, "mask_gamma": 1.0, "iterations": 2,
            "mask": path.display().to_string() });
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0))), ..Default::default() },
            |ui| app.dark_mask_ui(ui, egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 200.0)), 8, Some(doc), &values),
        );
        output.textures_delta.clear();
        let entry = app.dark_masks.inner.get(&8).expect("the entry");
        assert!(entry.tex.is_none());
        assert!(entry.error.as_deref().unwrap_or_default().contains("but the frame is 48x32"), "{:?}", entry.error);
    }

    /// A file row takes the path chosen in the pick browser.
    #[test]
    fn a_picked_file_lands_in_the_row_that_asked_for_it() {
        let mut app = AstroTApp::new().without_splash();
        let id = app.open_tool("pcc_distribution").expect("a window with a file row");
        app.pending.push(Pending::ToolFilePicked { browser: 999, window: id, key: "dist".into(), path: "/a/r.csv".into() });
        app.run_pending();
        let Some(WindowKind::Tool { values, .. }) = app.state.window(id).map(|w| w.kind.clone()) else { panic!("still a tool window") };
        assert_eq!(values.get("dist").and_then(Value::as_str), Some("/a/r.csv"));
    }

    #[test]
    fn the_shapes_of_the_annotation_tool_are_burnt_into_the_saved_file() {
        let mut app = AstroTApp::new();
        let img = astrot_core::Image::from_planar(100, 80, 3, vec![0.1; 100 * 80 * 3]).unwrap();
        let doc = app.session.add_image("shapes.fit", img, None);
        app.annot.entry(doc).or_default().shapes.push(AnnotShape {
            kind: 2,
            a: [20.0, 20.0],
            b: [80.0, 60.0],
            color: [255, 0, 0],
            text: String::new(),
        });
        let dir = std::env::temp_dir().join(format!("astrot_burn_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let burnt = dir.join("burnt.fit");
        let plain = dir.join("plain.fit");
        app.pending.push(Pending::SavePath(doc, burnt.display().to_string(), None, true));
        app.pending.push(Pending::SavePath(doc, plain.display().to_string(), None, false));
        app.run_pending();
        let (a, b) = (astrot_io::load(&burnt).unwrap(), astrot_io::load(&plain).unwrap());
        let diff: f32 = a.plane(0).unwrap().iter().zip(b.plane(0).unwrap()).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 5.0, "the rectangle is drawn: {diff}");
        assert_eq!(b.plane(0).unwrap()[10 * 100 + 10], 0.1);
    }

    #[test]
    fn with_the_annotator_open_the_viewer_frame_is_saved_with_the_overlay() {
        // The reference: Burn Annotations writes the displayed frame with the overlay painted over it.
        let mut app = AstroTApp::new();
        let (w, h) = (400usize, 300usize);
        let mut img = astrot_core::Image::from_planar(w, h, 3, vec![0.05; w * h * 3]).unwrap();
        for (k, v) in [
            ("CRVAL1", 83.82),
            ("CRVAL2", -5.39),
            ("CRPIX1", 200.5),
            ("CRPIX2", 150.5),
            ("CD1_1", -0.001),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 0.001),
        ] {
            img.meta.set(k, astrot_core::CardValue::Real(v), "");
        }
        let doc = app.session.add_image("annot.fit", img, None);
        app.show_doc(doc);
        app.open_tool("annotate").expect("the annotation tool");
        app.session.engine.catalog_objects = vec![astrot_engine::CatalogObject {
            name: "M42".into(),
            ra: 83.82,
            dec: -5.39,
            diameter: 4.0,
            kind: "Messier".into(),
            position: (200.5, 150.5),
            ..Default::default()
        }];
        app.annotation_doc = Some(doc);
        app.annot.entry(doc).or_default().shapes.push(AnnotShape {
            kind: 3,
            a: [20.0, 20.0],
            b: [120.0, 60.0],
            color: [255, 0, 0],
            text: String::new(),
        });
        let dir = std::env::temp_dir().join(format!("astrot_burn_view_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (burnt, plain) = (dir.join("burnt.png"), dir.join("plain.png"));
        app.pending.push(Pending::SavePath(doc, burnt.display().to_string(), None, true));
        app.pending.push(Pending::SavePath(doc, plain.display().to_string(), None, false));
        app.run_pending();
        let (a, b) = (astrot_io::load(&burnt).unwrap(), astrot_io::load(&plain).unwrap());
        assert_eq!((a.width(), a.height()), (w, h));
        // the gold circle of M42 (radius 4' * 30 / 3.6" = 33 px) crosses the row of the centre
        // a one pixel antialiased outline: look for its gold on the rows around the centre
        let gold = (147..154).any(|y| {
            (0..w).any(|x| {
                let i = y * w + x;
                a.plane(0).unwrap()[i] > 0.6 && a.plane(1).unwrap()[i] > 0.45 && a.plane(2).unwrap()[i] < 0.35
            })
        });
        assert!(gold, "the Messier circle is burnt in gold");
        let diff: f32 = a.plane(0).unwrap().iter().zip(b.plane(0).unwrap()).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 5.0, "{diff}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tool_applied_in_the_background_lands_in_a_later_frame() {
        let mut app = AstroTApp::new();
        let _one = crate::linejobs::one_operation();
        app.background_jobs = true;
        let (w, h) = (256usize, 192usize);
        let data: Vec<f32> = (0..w * h).map(|i| 0.02 + 0.2 * (i % w) as f32 / w as f32).collect();
        let img = astrot_core::Image::from_planar(w, h, 1, data).unwrap();
        let doc = app.session.add_image("bg.fit", img, None);
        app.show_doc(doc);
        let item = crate::menus::find("Process/Stretch Tools/ArcSinh Stretch").unwrap();
        app.invoke_menu(item).unwrap();
        let tool = app.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Tool { .. })).map(|w| w.id).unwrap();
        let mut host = crate::snapshot::Headless::new(1200.0, 900.0, 1.0);
        host.frame(&mut app);
        let before = app.session.doc(doc).unwrap().revision;
        app.pending.push(Pending::ApplyTool(tool));
        host.frame(&mut app);
        assert!(app.job.is_some(), "the command runs on the worker thread");
        // A step back is refused while the command runs, and never taken later on the result; a
        // view action runs at once.
        app.pending.push(Pending::Ui(UiAction::Undo));
        app.pending.push(Pending::Ui(UiAction::ZoomIn));
        host.frame(&mut app);
        assert!(!app.pending.contains(&Pending::Ui(UiAction::Undo)), "the undo does not wait");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.job.is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            host.frame(&mut app);
        }
        assert!(app.job.is_none(), "the result came back");
        host.frame(&mut app);
        let d = app.session.doc(doc).unwrap();
        // on a fast machine the result is back before that frame, and the undo runs on it
        if !d.redo.is_empty() {
            assert!(d.history.is_empty() && d.undo.is_empty() && d.redo.len() == 1, "the step was applied, then undone");
        } else {
            assert_eq!(d.history.len(), 1, "one step in the history: {:?}", d.history);
            assert!(d.undo.len() == 1, "the new image with its undo step");
        }
        assert!(d.revision > before, "the new image");
        assert!(app.session.log.iter().any(|l| l.text.starts_with("Processing ")));
        assert!(app.session.engine.find("asinh").is_some(), "the engine is back in the session");
    }

    /// The Rotate Right button turns the image clockwise on screen, whether its rows are stored
    /// top-down (PNG) or bottom-up (FITS); Rotate Left turns it the other way.
    #[test]
    fn the_rotate_buttons_turn_the_image_as_seen() {
        for top_down in [false, true] {
            for (action, right) in [("Rotate Right", true), ("Rotate Left", false)] {
                let mut app = AstroTApp::new();
                let (w, h) = (4usize, 3usize);
                // A mark in the corner shown at the top left.
                let mut data = vec![0.0f32; w * h];
                let top_row = if top_down { 0 } else { h - 1 };
                data[top_row * w] = 1.0;
                let mut img = astrot_core::Image::from_planar(w, h, 1, data).unwrap();
                img.meta.display_top_down = top_down;
                let doc = app.session.add_image("turn.fit", img, None);
                app.show_doc(doc);
                let (_, _, run) = crate::menus::TOOLBAR.iter().find(|(_, tip, _)| *tip == action).copied().unwrap();
                let crate::menus::Action::Run(command) = run else { panic!("{action} runs a command") };
                app.run_on_active(command, &Value::Object(Default::default())).unwrap();
                let d = app.session.doc(doc).unwrap();
                let (nw, nh) = (d.image.width(), d.image.height());
                let plane = d.image.plane(0).unwrap();
                // Where the mark is on screen now: clockwise takes the top left to the top right.
                let at = plane.iter().position(|v| *v == 1.0).unwrap();
                let (row, col) = (at / nw, at % nw);
                let screen_row = if top_down { row } else { nh - 1 - row };
                let expected = if right { (0, nw - 1) } else { (nh - 1, 0) };
                assert_eq!((screen_row, col), expected, "{action}, top_down {top_down}");
            }
        }
    }

    /// A tool whose result is a new view runs on the worker thread too: the interface stays live,
    /// the new image opens when the result lands, unsaved, and the tool window closes.
    #[test]
    fn a_new_view_tool_runs_in_the_background() {
        let mut app = AstroTApp::new();
        let _one = crate::linejobs::one_operation();
        app.background_jobs = true;
        let img = crate::session::synthetic_sky(240, 160, 3, 4).unwrap();
        let doc = app.session.add_image("sky.fit", img, Some(std::path::PathBuf::from("sky.fit")));
        app.show_doc(doc);
        let item = crate::menus::find("Process/Channel Operations/Star Recomposition").unwrap();
        app.invoke_menu(item).unwrap();
        let tool = app.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Tool { .. })).map(|w| w.id).unwrap();
        // the stars come from a second image
        let stars = app.session.add_image("stars.fit", crate::session::synthetic_sky(240, 160, 3, 5).unwrap(), None);
        if let Some(WindowKind::Tool { values, .. }) = app.state.window_mut(tool).map(|w| &mut w.kind) {
            values["starless"] = serde_json::json!(doc);
            values["file"] = serde_json::json!(stars);
        }
        let mut host = crate::snapshot::Headless::new(1200.0, 900.0, 1.0);
        host.frame(&mut app);
        app.pending.push(Pending::ApplyTool(tool));
        host.frame(&mut app);
        assert!(app.job.is_some(), "the new view is computed on the worker thread");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.job.is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            host.frame(&mut app);
        }
        host.frame(&mut app);
        let new = app.session.docs.iter().find(|d| d.title == "sky_recomposed").map(|d| d.id).expect("the new view opened");
        assert!(app.session.is_modified(new), "a new view without a file asks to be saved");
        assert!(!app.session.is_modified(doc), "the source image is untouched");
        assert!(app.state.window(tool).is_none(), "the tool window closed");
        assert!(app.session.log.iter().any(|l| l.text == "Star Recomposition completed"), "{:?}", app.session.log.last());
    }

    /// A tool made for colour images refuses a monochrome one when it opens, in the console.
    #[test]
    fn a_colour_tool_refuses_a_mono_image_when_it_opens() {
        let mut app = AstroTApp::new();
        let img = crate::session::synthetic_sky(64, 48, 1, 2).unwrap();
        let doc = app.session.add_image("mono.fit", img, None);
        app.show_doc(doc);
        let item = crate::menus::find("Process/Color Management/SCNR (Remove Green)").unwrap();
        let err = app.invoke_menu(item).unwrap_err();
        assert_eq!(err, "This tool needs a color (RGB) image.");
        assert!(!app.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Tool { .. })), "no tool window opened");
        assert!(app.session.log.last().is_some_and(|l| l.text == "SCNR: This tool needs a color (RGB) image."));
    }
}
