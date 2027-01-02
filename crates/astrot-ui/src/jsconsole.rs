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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use boa_engine::object::{FunctionObjectBuilder, ObjectInitializer, builtins::JsArray};
use boa_engine::property::{Attribute, PropertyDescriptor};
use boa_engine::{Context, JsError, JsNativeError, JsObject, JsResult, JsValue, NativeFunction, Source, js_string};

use crate::jsconsole_data::{PROCESSES, ProcSpec};

/// Kind of one row appended to the console output area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// `Console.log("...")`
    Std,
    /// `Console.warn("...")` (yellow row, like the reference's `[WARN]`)
    Warn,
    /// `Console.error("...")` or an uncaught engine error (red)
    Err,
    /// `Console.info("...")` (the reference renders this as `[INFO] ...`)
    Info,
    /// Status row: Running... / Completed / Failed / Cancelled echo.
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptState {
    Ready,
    Running,
    Completed,
    Failed,
    Cancelled,
}

/// One window as seen through the JS API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsViewInfo {
    pub id: i64,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    /// `view.filePath` (the reference JSView): absolute path of the loaded file, or
    /// empty for synthetic/unsaved buffers.
    pub file_path: String,
    /// `image.objectName` (the reference JSImage): value of the FITS `OBJECT` card.
    pub object_name: String,
}

/// A native method exposed on a wrapped JS object: its name and the trampoline that backs it.
type HostMethod = (&'static str, fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>);

/// Requests the JS thread sends to the UI thread. The UI answers every
/// message immediately (it owns `AstroTApp`/`Session` exclusively).
#[derive(Debug)]
#[allow(clippy::large_enum_variant)] // one message per dialog, boxed payloads would win nothing
pub enum HostCall {
    /// `App.open(path)`: open the file; reply `ViewId(id)` (0 on failure).
    Open { path: String },
    /// `view.refresh()`: invalidate and repaint the view.
    Refresh { id: i64 },
    /// `App.log(msg, ty)`: append to the reference log (also mirrored to
    /// the script console).
    Log { ty: i32, msg: String },
    /// `sleep(ms)`: block the worker for `ms`.
    /// Execute an AstroT engine command line against document `id`
    /// (0 = active). Reply is the console-style text outcome or an error.
    Exec { id: i64, cmd: String },
    /// `App.undo()` / `App.redo()` on document `id` (0 = active); the reply text
    /// is the undone/redone step label.
    Undo { id: i64 },
    /// See [`HostCall::Undo`].
    Redo { id: i64 },
    /// `image.getPixel(x, y, ch)` on document `id`; reply `Number`.
    PixelGet { id: i64, x: u32, y: u32, c: u32 },
    /// `image.setPixel(x, y, ch, v)` on document `id`.
    PixelSet { id: i64, x: u32, y: u32, c: u32, v: f64 },
    /// `image.medians()` / `image.getStatistics()` data for document `id`; reply
    /// `Json` of `{"medians":[] ,"stats":[{count,mean,median,sigma,avg_dev,mad,
    /// sqrt_bwmv,min,max,bgnoise}], "min":[], "max":[]}`.
    Stats { id: i64 },
    /// `image.computeHistogram(bins)` for document `id`; reply `Json`
    /// `[[bin0..],[...]]` (one row per channel).
    Histogram { id: i64, bins: u32 },
    /// `image.getHeaderValue(key)` for document `id`; reply `Text`.
    HeaderValue { id: i64, key: String },
    /// Full image dump of document `id` for `image.clone()`; reply `Pixels`.
    Pixels { id: i64 },
    /// Live image metadata of document `id`; reply `Json`. Also used by the
    /// `image.load`/detached facades to stay honest after undo.
    Meta { id: i64 },
    /// `image.setBuffer(w, h, c, data)` on document `id` (planar floats).
    SetBuffer { id: i64, w: u32, h: u32, c: u32, data: Vec<f32> },
    /// `image.save(filePath)` for document `id`.
    Save { id: i64, path: String },
    /// `image.load(filePath)` replacing the buffer of document `id` (undoable).
    Load { id: i64, path: String },
    /// `view.pushUndo(name)` / `image.pushUndo(name)`.
    PushUndo { id: i64, label: String },
    /// `view.setPreviewLUT(r, g, b)`: three 256-entry display LUTs.
    SetPreviewLut { id: i64, luts: [[u8; 256]; 3] },
    /// `view.clearPreviewLUT()`.
    ClearPreviewLut { id: i64 },
    /// `view.setPreviewLUT([r, g, b])`: float tables over the data levels.
    SetPreviewTables { id: i64, luts: Vec<Vec<f32>> },
    /// `App.menu(path)`: invoke one entry of the menus (`"Process/Stretch Tools/Curves
    /// Transformation"`, or its label alone) as a click does: a tool window opens, a command
    /// runs on the active image.
    Menu { path: String },
    /// `tool.executeOn(view)`: a command with the values of its window (`json`, an object keyed
    /// like the rows of the window), run the way the Apply button of the window runs it.
    ExecValues { id: i64, cmd: String, json: String },
    /// `Dialog.execute()`: hand the serialised widget tree to the UI and start
    /// the run (the worker then polls with [`HostCall::DialogPoll`]).
    DialogRun { json: String },
    /// Poll the open scripted dialog: replied with `Json` -
    /// `{"events":[{"id","t","v"}], "closed":null}`; `closed` is 1 (ok) / 0 (cancel).
    DialogPoll {},
    /// `Dialog.ok()` / `Dialog.cancel()` from inside a JS event handler.
    DialogClose { result: i32 },
    /// The widget tree again after the handlers of a batch of events ran: the labels, values,
    /// items and histograms they changed reach the open window (the reference's widgets are live).
    DialogUpdate { json: String },
}

/// What the UI sends back for one [`HostCall`].
#[derive(Debug, Clone)]
pub enum HostReply {
    Unit,
    ViewId(i64),
    Text(String),
    Error(String),
    /// Pixel sample readback.
    Number(f64),
    /// Structured payload (statistics, histograms, metadata).
    Json(String),
    /// Full planar buffer dump: (width, height, channels, data, metadata JSON).
    Pixels(u32, u32, u32, Vec<f32>, String),
}

type HostRequest = (HostCall, mpsc::Sender<HostReply>);

/// Shared snapshot of open views, published by the UI thread each frame.
type ViewCache = Arc<std::sync::Mutex<Vec<JsViewInfo>>>;
type ActiveId = Arc<std::sync::Mutex<i64>>;

/// Worker-side copy of the host bridges.
#[derive(Clone, Debug)]
struct JsHost {
    tx: mpsc::Sender<HostRequest>,
    views: ViewCache,
    active: ActiveId,
    cancel: Arc<AtomicBool>,
}

impl JsHost {
    /// Send one host call and wait for the reply, as long as the tool takes, or until the script
    /// is stopped.
    fn call(&self, call: HostCall) -> HostReply {
        let (rtx, rrx) = mpsc::channel::<HostReply>();
        if self.tx.send((call, rtx)).is_err() {
            return HostReply::Error("script host closed".to_string());
        }
        loop {
            match rrx.recv_timeout(Duration::from_millis(100)) {
                Ok(r) => return r,
                Err(mpsc::RecvTimeoutError::Timeout) if self.cancel.load(Ordering::SeqCst) => {
                    return HostReply::Error("script canceled".to_string());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return HostReply::Error("script host did not answer".to_string()),
            }
        }
    }

    fn active_view(&self) -> i64 {
        *self.active.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn list_views(&self) -> Vec<JsViewInfo> {
        let mut v = self.views.lock().unwrap_or_else(|e| e.into_inner()).clone();
        v.sort_by_key(|x| x.id);
        v
    }
}

type LogFn = Arc<dyn Fn(LineKind, String) + Send>;

/// The time of the clock of the computer, for the rows of the console.
pub fn hms_now() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

/// Everything native functions need, parked in a worker thread-local while a
/// script evaluates (see the module notes on the architecture).
struct ScriptHostShared {
    host: JsHost,
    cancel: Arc<AtomicBool>,
    log: LogFn,
}

impl std::fmt::Debug for ScriptHostShared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptHostShared").field("cancel", &self.cancel).finish_non_exhaustive()
    }
}

thread_local! {
    static SCRIPT_HOST: RefCell<Option<ScriptHostShared>> = const { RefCell::new(None) };
}

fn with_host<R>(f: impl FnOnce(&ScriptHostShared) -> R) -> JsResult<R> {
    SCRIPT_HOST.with(|s| match s.borrow().as_ref() {
        Some(sh) => Ok((f)(sh)),
        None => Err(native_err("script host unavailable")),
    })
}

/// UI-side bridge end: receives worker requests.
#[derive(Debug)]
pub struct JsHostUi {
    pub rx: mpsc::Receiver<HostRequest>,
    views: ViewCache,
    active: ActiveId,
}

impl JsHostUi {
    /// Publish the current views + active doc id (called every frame).
    pub fn publish_views(&mut self, views: Vec<JsViewInfo>, active: i64) {
        if let Ok(mut g) = self.views.lock() {
            *g = views;
        }
        if let Ok(mut g) = self.active.lock() {
            *g = active;
        }
    }
}

/// Script engine driver owned by the app: spawns the worker, mirrors its
/// output lines and state.
#[derive(Debug)]
pub struct ScriptRuntime {
    pub state: ScriptState,
    pub output: Arc<std::sync::Mutex<Vec<(LineKind, String)>>>,
    cancel: Arc<AtomicBool>,
    worker: Option<JoinHandle<ScriptState>>,
    pub ui: JsHostUi,
    tx: mpsc::Sender<HostRequest>,
}

impl ScriptRuntime {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<HostRequest>();
        let views: ViewCache = Arc::new(std::sync::Mutex::new(Vec::new()));
        let active: ActiveId = Arc::new(std::sync::Mutex::new(0i64));
        Self {
            state: ScriptState::Ready,
            output: Arc::new(std::sync::Mutex::new(Vec::new())),
            cancel: Arc::new(AtomicBool::new(false)),
            worker: None,
            ui: JsHostUi { rx, views, active },
            tx,
        }
    }

    pub fn is_running(&self) -> bool {
        self.worker.as_ref().map(|j| !j.is_finished()).unwrap_or(false)
    }

    /// Join finished workers (called each frame) and refresh `state`.
    pub fn poll_done(&mut self) {
        if self.worker.as_ref().map(|j| j.is_finished()) == Some(true)
            && let Some(j) = self.worker.take()
        {
            self.state = j.join().unwrap_or(ScriptState::Failed);
        }
    }

    pub fn clear_output(&mut self) {
        self.output.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// Run `src` on the worker thread. Output and status live on
    /// `self.state`/`self.output`.
    pub fn start(&mut self, src: String) {
        if self.is_running() {
            return;
        }
        self.poll_done();
        self.output.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = cancel.clone();
        let out = Arc::clone(&self.output);
        let host =
            JsHost { tx: self.tx.clone(), views: Arc::clone(&self.ui.views), active: Arc::clone(&self.ui.active), cancel: cancel.clone() };
        self.state = ScriptState::Running;
        let spawned = std::thread::Builder::new().name("astro-script-console".into()).spawn(move || {
            let push: LogFn = Arc::new(move |k: LineKind, t: String| {
                let level = match k {
                    LineKind::Err => astrot_core::logger::Level::Error,
                    LineKind::Warn => astrot_core::logger::Level::Warning,
                    _ => astrot_core::logger::Level::Info,
                };
                astrot_core::logger::log(level, "Script", &t);
                out.lock().unwrap_or_else(|e| e.into_inner()).push((k, t));
            });
            eval_script(&src, host, cancel, push)
        });
        match spawned {
            Ok(handle) => self.worker = Some(handle),
            Err(e) => {
                if let Ok(mut o) = self.output.lock() {
                    o.push((LineKind::Err, format!("Could not start the script worker: {e}")));
                }
                self.state = ScriptState::Failed;
            }
        }
    }

    /// Ask the worker to stop.  Boa has no `setInterrupted`, so cancellation
    /// is cooperative: the flag is checked at every engine-call boundary
    /// (`executeOn`, `App.sleep`, ...) like `processes.cancel()` in other
    /// ports; the worker then unwinds with a JS exception.
    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        // a script that never calls the engine cannot be interrupted: the window does not wait for it
        let asked = std::time::Instant::now();
        while self.is_running() && asked.elapsed() < Duration::from_millis(300) {
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Some(j) = self.worker.take().filter(JoinHandle::is_finished) {
            let _ = j.join();
        }
        if matches!(self.state, ScriptState::Running) {
            self.state = ScriptState::Cancelled;
        }
    }
}

impl Default for ScriptRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScriptRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The reference's widgets (`JSUI.h`) offer every property also as a `set...` method (`label.setText(t)`,
/// `slider.setOnValueChanged(f)`, `dialog.setDialogWidth(w)`): the constructors and the factory
/// are wrapped so each widget carries those methods, which write the property the window reads.
const WIDGET_SETTERS: &str = r#"
(function () {
  var common = ['enabled', 'visible', 'minWidth', 'minHeight', 'maxWidth', 'maxHeight', 'toolTip'];
  var own = {
    Dialog: ['windowTitle'],
    VerticalSizer: ['spacing', 'margin'],
    HorizontalSizer: ['spacing', 'margin'],
    Label: ['text', 'wordWrap', 'alignment'],
    PushButton: ['text', 'checkable', 'checked', 'onClick'],
    Slider: ['min', 'max', 'value', 'step', 'onValueChanged', 'onSliderPressed', 'onSliderReleased'],
    SpinBox: ['min', 'max', 'value', 'step', 'precision', 'suffix', 'onValueChanged'],
    CheckBox: ['text', 'checked', 'onToggled'],
    ComboBox: ['selectedIndex', 'onIndexChanged'],
    ScriptHistogram: ['logScale', 'showGrid', 'showCurve']
  };
  // Methods whose name is not set + the property.
  var renamed = {
    Dialog: { setDialogWidth: 'width', setDialogHeight: 'height' },
    ScriptHistogram: { setMinHeightHint: 'minHeight' }
  };
  function cap(n) { return n.charAt(0).toUpperCase() + n.slice(1); }
  function setter(prop) { return function (v) { this[prop] = v; }; }
  function equip(cls, o) {
    var names = common.concat(own[cls] || []);
    for (var i = 0; i < names.length; i++) {
      var m = 'set' + cap(names[i]);
      if (typeof o[m] !== 'function') { o[m] = setter(names[i]); }
    }
    var r = renamed[cls] || {};
    for (var k in r) { if (typeof o[k] !== 'function') { o[k] = setter(r[k]); } }
    return o;
  }
  Object.keys(own).forEach(function (cls) {
    var C = globalThis[cls];
    if (typeof C !== 'function') { return; }
    var W = function () { return equip(cls, Reflect.construct(C, Array.prototype.slice.call(arguments))); };
    globalThis[cls] = W;
    var f = __factory['create' + cls];
    if (typeof f === 'function') {
      __factory['create' + cls] = function () { return equip(cls, f.apply(__factory, arguments)); };
    }
  });
})();
"#;

/// Evaluate a script synchronously on the calling (worker) thread; all of the
/// JS-visible API is registered immediately before `eval`.
fn eval_script(code: &str, host: JsHost, cancel: Arc<AtomicBool>, push: LogFn) -> ScriptState {
    let mut ctx = Context::default();
    for step in [register_console, register_app, register_sleep_fn, register_process_classes, register_widgets, register_factory] {
        if let Err(e) = step(&mut ctx) {
            push(LineKind::Err, format!("Error: engine setup failed: {e}"));
            return ScriptState::Failed;
        }
    }
    // Lowercase alias, mirroring the `console.*` helpers QJSEngine scripts use.
    let _ = ctx.eval(Source::from_bytes(b"var console = Console;"));
    if let Err(e) = ctx.eval(Source::from_bytes(TOOLS_PRELUDE.as_bytes())) {
        push(LineKind::Err, format!("Error: engine setup failed: {e}"));
        return ScriptState::Failed;
    }
    if let Err(e) = ctx.eval(Source::from_bytes(WIDGET_SETTERS.as_bytes())) {
        push(LineKind::Err, format!("Error: engine setup failed: {e}"));
        return ScriptState::Failed;
    }
    SCRIPT_HOST.with(|s| *s.borrow_mut() = Some(ScriptHostShared { host, log: push.clone(), cancel: cancel.clone() }));
    let result = ctx.eval(Source::from_bytes(code.as_bytes()));
    SCRIPT_HOST.with(|s| *s.borrow_mut() = None);
    match result {
        Ok(_v) => {
            let _ = ctx.run_jobs();
            if cancel.load(Ordering::SeqCst) {
                push(LineKind::Status, "Canceled by user.".to_string());
                ScriptState::Cancelled
            } else {
                push(LineKind::Status, "Completed.".to_string());
                ScriptState::Completed
            }
        }
        Err(e) => {
            push(LineKind::Err, format!("Error: {}", e));
            ScriptState::Failed
        }
    }
}

// =============================================================================
// Value helpers
// =============================================================================

fn js_number(v: &JsValue) -> Option<f64> {
    if v.is_number() { Some(v.as_number().unwrap_or(0.0)) } else { None }
}

fn js_to_string(v: &JsValue) -> String {
    if let Some(s) = v.as_string() {
        s.to_std_string_escaped()
    } else if v.is_null() {
        "null".into()
    } else if v.is_undefined() {
        "undefined".into()
    } else {
        v.display().to_string()
    }
}

fn native_err(msg: &str) -> JsError {
    JsNativeError::error().with_message(msg.to_string()).into()
}

fn js_undefined() -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

fn js_args_string(args: &[JsValue]) -> String {
    args.iter().map(js_to_string).collect::<Vec<_>>().join(" ")
}

fn push_line(kind: LineKind, text: String) {
    SCRIPT_HOST.with(|s| {
        if let Some(sh) = s.borrow().as_ref() {
            (sh.log)(kind, text);
        }
    });
}

// =============================================================================
// Global API: Console (log / warn / error / info on the script output pane)
// =============================================================================

fn console_log(_t: &JsValue, a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    let s = js_args_string(a);
    push_line(LineKind::Std, s);
    js_undefined()
}

fn console_warn(_t: &JsValue, a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    let s = js_args_string(a);
    push_line(LineKind::Warn, format!("[WARN] {}", s));
    js_undefined()
}

fn console_error(_t: &JsValue, a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    let s = js_args_string(a);
    push_line(LineKind::Err, s);
    js_undefined()
}

fn console_info(_t: &JsValue, a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    let s = js_args_string(a);
    push_line(LineKind::Info, format!("[INFO] {}", s));
    js_undefined()
}

type SetupResult = Result<(), JsError>;

fn register_console(ctx: &mut Context) -> SetupResult {
    let console = ObjectInitializer::new(ctx)
        .function(NativeFunction::from_fn_ptr(console_log), js_string!("log"), 0)
        .function(NativeFunction::from_fn_ptr(console_warn), js_string!("warn"), 0)
        .function(NativeFunction::from_fn_ptr(console_error), js_string!("error"), 0)
        .function(NativeFunction::from_fn_ptr(console_info), js_string!("info"), 0)
        .build();
    ctx.register_global_property(js_string!("Console"), console, Attribute::all())?;
    Ok(())
}

// =============================================================================
// Global API: App + view/image objects
// =============================================================================

/// Build the JS facade for one open view. Mirrors `JSView`: title, width/height,
/// `filePath`, the full `image` facade, plus `refresh()`, `pushUndo(name)`,
/// `setPreviewLUT(r, g, b)` and `clearPreviewLUT()`.
fn make_view(cx: &mut Context, v: &JsViewInfo) -> JsResult<JsValue> {
    let id32 = i32::try_from(v.id).unwrap_or(i32::MAX);
    let img = make_image(cx, ImageBinding::View(v.clone()))?;
    Ok(ObjectInitializer::new(cx)
        .property(js_string!("id"), id32, Attribute::READONLY)
        .property(js_string!("title"), js_string!(v.title.as_str()), Attribute::READONLY)
        .property(js_string!("width"), v.width, Attribute::READONLY)
        .property(js_string!("height"), v.height, Attribute::READONLY)
        .property(js_string!("filePath"), js_string!(v.file_path.as_str()), Attribute::READONLY)
        .property(js_string!("image"), img, Attribute::READONLY)
        .function(NativeFunction::from_fn_ptr(view_refresh), js_string!("refresh"), 0)
        .function(NativeFunction::from_fn_ptr(view_push_undo), js_string!("pushUndo"), 1)
        .function(NativeFunction::from_fn_ptr(view_set_preview_lut), js_string!("setPreviewLUT"), 3)
        .function(NativeFunction::from_fn_ptr(view_clear_preview_lut), js_string!("clearPreviewLUT"), 0)
        .build()
        .into())
}

/// Read the target view id off a `this`/`args[0]` object (`__viewId`, else `id`,
/// else active view). Shared by every view/image member function.
fn receiver_view_id(this: &JsValue, cx: &mut Context) -> JsResult<i64> {
    let mut id = 0i64;
    if let Some(o) = this.as_object() {
        for key in ["__viewId", "id"] {
            if let Some(n) = js_number(&o.get(js_string!(key), cx)?) {
                id = n as i64;
                break;
            }
        }
    }
    let id = if id > 0 { id } else { with_host(|h| h.host.active_view())? };
    if id > 0 { Ok(id) } else { Err(native_err("no image window available")) }
}

fn view_push_undo(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let id = receiver_view_id(this, cx)?;
    let label = a.first().map(js_to_string).unwrap_or_else(|| "script".to_string());
    match with_host(|h| h.host.call(HostCall::PushUndo { id, label }))? {
        HostReply::Error(e) => Err(native_err(&e)),
        _ => js_undefined(),
    }
}

/// Quantise one JS array of floats [0..1] into a 256-entry u8 LUT, exactly the
/// quantisation the reference applies in `ImageViewer::setPreviewLUT` (round to nearest,
/// clamp to [0,255]). Shorter arrays are linearly stretched to 256 entries;
/// longer arrays are truncated - like the reference's fixed-size table.
fn js_lut_array(v: Option<&JsValue>, cx: &mut Context) -> JsResult<[u8; 256]> {
    let v = v.ok_or_else(|| native_err("setPreviewLUT: missing LUT argument"))?;
    let arr = v.as_object().ok_or_else(|| native_err("setPreviewLUT: LUT must be an array"))?;
    let len_v = arr.get(js_string!("length"), cx)?;
    let len = js_number(&len_v).unwrap_or(0.0) as usize;
    if len == 0 {
        return Err(native_err("setPreviewLUT: empty LUT array"));
    }
    let mut out = [0u8; 256];
    for (i, slot) in out.iter_mut().enumerate() {
        // Map i in [0,255] to source index (linear stretch for partial tables).
        let src = if len > 1 { (i as f64 * (len - 1) as f64 / 255.0).round() as usize } else { 0 };
        let iv = arr.get(u32::try_from(src).unwrap_or(u32::MAX), cx)?;
        let f = js_number(&iv).unwrap_or(0.0).clamp(0.0, 1.0);
        *slot = (f * 255.0 + 0.5) as u8;
    }
    Ok(out)
}

/// The numbers of one JS array.
fn js_f32_array(o: &JsObject, cx: &mut Context) -> JsResult<Vec<f32>> {
    let n = o.get(js_string!("length"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let v = o.get(u32::try_from(i).unwrap_or(u32::MAX), cx)?;
        out.push(js_number(&v).unwrap_or(0.0) as f32);
    }
    Ok(out)
}

/// `view.setPreviewLUT(luts)`: the reference's form, one argument holding a table per channel
/// (`[lutR, lutG, lutB]`, values in [0, 1], 65536 entries over the data levels), in place of the
/// display stretch; or three 256-entry tables applied after the stretch (the earlier form).
fn view_set_preview_lut(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let id = receiver_view_id(this, cx)?;
    let nested = a.first().and_then(|v| v.as_object()).and_then(|o| o.get(0u32, cx).ok()).is_some_and(|f| f.as_object().is_some());
    if nested {
        let outer = a.first().and_then(|v| v.as_object()).ok_or_else(|| native_err("setPreviewLUT: expected an array of tables"))?;
        let n = outer.get(js_string!("length"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0) as usize;
        let mut luts = Vec::with_capacity(n);
        for i in 0..n {
            let t = outer.get(u32::try_from(i).unwrap_or(u32::MAX), cx)?;
            let t = t.as_object().ok_or_else(|| native_err("setPreviewLUT: every table must be an array"))?;
            luts.push(js_f32_array(&t, cx)?);
        }
        if luts.is_empty() || luts.iter().any(Vec::is_empty) {
            return Err(native_err("setPreviewLUT: empty table"));
        }
        return match with_host(|h| h.host.call(HostCall::SetPreviewTables { id, luts }))? {
            HostReply::Error(e) => Err(native_err(&e)),
            _ => js_undefined(),
        };
    }
    let luts = [js_lut_array(a.first(), cx)?, js_lut_array(a.get(1), cx)?, js_lut_array(a.get(2), cx)?];
    match with_host(|h| h.host.call(HostCall::SetPreviewLut { id, luts }))? {
        HostReply::Error(e) => Err(native_err(&e)),
        _ => js_undefined(),
    }
}

fn view_clear_preview_lut(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let id = receiver_view_id(this, cx)?;
    match with_host(|h| h.host.call(HostCall::ClearPreviewLut { id }))? {
        HostReply::Error(e) => Err(native_err(&e)),
        _ => js_undefined(),
    }
}

// =============================================================================
// Image facades (the reference JSImage): view-bound via HostCall, detached worker-local
// =============================================================================

/// Detached `new Image()` buffers (`JSImage` with no viewer): the script
/// owns them outright, so they live on the worker thread without host round-trips.
struct DetachedImage {
    image: astrot_core::Image,
    path: Option<String>,
    /// `isValid`: false for a fresh `new Image()`, true after load/setBuffer
    /// (`JSImage::isValid` on a detached buffer).
    valid: bool,
}

/// First id handed to detached images, well above any document id.
const DETACHED_BASE: i64 = 1_000_000_000;

thread_local! {
    static DETACHED_IMAGES: RefCell<std::collections::HashMap<i64, DetachedImage>> = RefCell::new(std::collections::HashMap::new());
    static DETACHED_NEXT: std::cell::Cell<i64> = const { std::cell::Cell::new(DETACHED_BASE) };
}

/// The image of a `Pixels` reply, with the header and the profile of its document.
fn image_of_reply(w: u32, h: u32, c: u32, data: Vec<f32>, meta: &str) -> JsResult<astrot_core::Image> {
    let mut img = astrot_core::Image::from_planar(w as usize, h as usize, c as usize, data).map_err(|e| native_err(&e.to_string()))?;
    let header = serde_json::from_str::<serde_json::Value>(meta).ok().and_then(|mut m| m.get_mut("header").map(serde_json::Value::take));
    if let Some(header) = header.and_then(|h| serde_json::from_value(h).ok()) {
        img.meta = header;
    }
    Ok(img)
}

fn detached_insert(image: astrot_core::Image, path: Option<String>, valid: bool) -> i64 {
    let id = DETACHED_NEXT.with(|n| {
        let cur = n.get();
        n.set(cur + 1);
        cur
    });
    DETACHED_IMAGES.with(|m| {
        m.borrow_mut().insert(id, DetachedImage { image, path, valid });
    });
    id
}

/// Run one engine command on a standalone image (`new Image()`), on the worker: the buffer goes
/// into an engine of its own and comes back processed, as the reference's processes do on a `JSImage`
/// with no window. Returns the text of the command.
fn exec_detached(id: i64, run: impl FnOnce(&mut astrot_engine::Engine) -> astrot_core::Result<astrot_engine::Outcome>) -> JsResult<String> {
    let image = detached_read(id, |d| (d.valid, d.image.clone()))?;
    if !image.0 {
        return Err(native_err("the image is empty: load() or setBuffer() it first"));
    }
    let mut engine = astrot_engine::Engine::new();
    engine.image = Some(image.1);
    let out = astrot_core::catch_panic("script", || run(&mut engine)).map_err(|e| native_err(&e.to_string()))?;
    if let Some(img) = engine.image.take() {
        detached_write(id, |d| d.image = img)?;
    }
    Ok(out.messages.join(
        "
",
    ))
}

fn detached_read<R>(id: i64, f: impl FnOnce(&DetachedImage) -> R) -> JsResult<R> {
    DETACHED_IMAGES.with(|m| {
        let m = m.borrow();
        let d = m.get(&id).ok_or_else(|| native_err("image handle closed"))?;
        Ok(f(d))
    })
}

fn detached_write<R>(id: i64, f: impl FnOnce(&mut DetachedImage) -> R) -> JsResult<R> {
    DETACHED_IMAGES.with(|m| {
        let mut m = m.borrow_mut();
        let d = m.get_mut(&id).ok_or_else(|| native_err("image handle closed"))?;
        Ok(f(d))
    })
}

/// Which buffer an image facade talks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImgTarget {
    View(i64),
    Detached(i64),
}

/// Resolve the image backing of an image facade (`__imgId` wins, `__viewId`
/// else); plain numbers mean a document id (an internal shorthand).
fn img_target(this: &JsValue, cx: &mut Context) -> JsResult<ImgTarget> {
    if let Some(o) = this.as_object() {
        if let Some(n) = js_number(&o.get(js_string!("__imgId"), cx)?) {
            return Ok(ImgTarget::Detached(n as i64));
        }
        if let Some(n) = js_number(&o.get(js_string!("__viewId"), cx)?) {
            return Ok(ImgTarget::View(n as i64));
        }
    }
    if let Some(n) = js_number(this) {
        return Ok(if n as i64 >= DETACHED_BASE { ImgTarget::Detached(n as i64) } else { ImgTarget::View(n as i64) });
    }
    Err(native_err("image method called on an object without an image"))
}

/// Dimensions/validity of one target, for live property getters.
fn img_shape(t: ImgTarget) -> JsResult<(u32, u32, u32, bool)> {
    match t {
        ImgTarget::Detached(id) => {
            detached_read(id, |d| (d.image.width() as u32, d.image.height() as u32, d.image.channels() as u32, d.valid))
        }
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::Meta { id }))? {
            HostReply::Error(_) => Ok((0, 0, 0, false)),
            HostReply::Json(j) => {
                let v: serde_json::Value = serde_json::from_str(&j).map_err(|_| native_err("bad metadata"))?;
                let f = |k: &str| v.get(k).and_then(serde_json::Value::as_u64).unwrap_or(0) as u32;
                Ok((f("width"), f("height"), f("channels"), v.get("isValid").and_then(serde_json::Value::as_bool).unwrap_or(false)))
            }
            _ => Ok((0, 0, 0, false)),
        },
    }
}

fn img_width(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let (w, _, _, _) = img_shape(img_target(this, cx)?)?;
    Ok(JsValue::from(w))
}

fn img_height(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let (_, h, _, _) = img_shape(img_target(this, cx)?)?;
    Ok(JsValue::from(h))
}

fn img_channels(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let (_, _, c, _) = img_shape(img_target(this, cx)?)?;
    Ok(JsValue::from(c))
}

fn img_is_valid(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let (w, h, c, ok) = img_shape(img_target(this, cx)?)?;
    Ok(JsValue::from(ok && w > 0 && h > 0 && c > 0))
}

fn img_file_path(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    match img_target(this, cx)? {
        ImgTarget::Detached(id) => {
            let p = detached_read(id, |d| d.path.clone().unwrap_or_default())?;
            Ok(JsValue::from(js_string!(p.as_str())))
        }
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::Meta { id }))? {
            HostReply::Json(j) => {
                let v: serde_json::Value = serde_json::from_str(&j).map_err(|_| native_err("bad metadata"))?;
                let s = v.get("filePath").and_then(serde_json::Value::as_str).unwrap_or("");
                Ok(JsValue::from(js_string!(s)))
            }
            HostReply::Error(e) => Err(native_err(&e)),
            _ => Ok(JsValue::from(js_string!(""))),
        },
    }
}

fn img_object_name(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    match img_target(this, cx)? {
        ImgTarget::Detached(id) => {
            let s = detached_read(id, |d| d.image.meta.get_str("OBJECT").unwrap_or("").to_string())?;
            Ok(JsValue::from(js_string!(s.as_str())))
        }
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::Meta { id }))? {
            HostReply::Json(j) => {
                let v: serde_json::Value = serde_json::from_str(&j).map_err(|_| native_err("bad metadata"))?;
                let s = v.get("objectName").and_then(serde_json::Value::as_str).unwrap_or("");
                Ok(JsValue::from(js_string!(s)))
            }
            HostReply::Error(e) => Err(native_err(&e)),
            _ => Ok(JsValue::from(js_string!(""))),
        },
    }
}

fn img_get_pixel(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let t = img_target(this, cx)?;
    let n = |i: usize| a.get(i).and_then(js_number).unwrap_or(0.0);
    let (x, y, c) = (n(0).max(0.0) as u32, n(1).max(0.0) as u32, n(2).max(0.0) as u32);
    match t {
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::PixelGet { id, x, y, c }))? {
            HostReply::Number(v) => Ok(JsValue::from(v)),
            HostReply::Error(e) => Err(native_err(&e)),
            _ => Ok(JsValue::from(0.0)),
        },
        ImgTarget::Detached(id) => {
            let v = detached_read(id, |d| d.image.get(x as usize, y as usize, c as usize).unwrap_or(0.0))?;
            Ok(JsValue::from(f64::from(v)))
        }
    }
}

fn img_set_pixel(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    if with_host(|h| h.cancel.load(Ordering::SeqCst))? {
        return Err(native_err("script canceled"));
    }
    let t = img_target(this, cx)?;
    let n = |i: usize| a.get(i).and_then(js_number).unwrap_or(0.0);
    let (x, y, c, v) = (n(0).max(0.0) as u32, n(1).max(0.0) as u32, n(2).max(0.0) as u32, n(3));
    match t {
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::PixelSet { id, x, y, c, v }))? {
            HostReply::Error(e) => Err(native_err(&e)),
            _ => js_undefined(),
        },
        ImgTarget::Detached(id) => {
            let _ = detached_write(id, |d| d.image.set(x as usize, y as usize, c as usize, v as f32))?;
            js_undefined()
        }
    }
}

/// Render per-channel statistics of an image as JSON (`min/max/mean/median/
/// sigma/mad/avg_dev/sqrt_bwmv/bgnoise/count` arrays plus `medians`), the
/// payload behind both `image.medians()` and `image.getStatistics()`.
/// Also used by the UI side of the bridge for view-bound images.
pub(crate) fn image_stats_json(img: &astrot_core::Image) -> String {
    let mut med = Vec::new();
    let mut mn = Vec::new();
    let mut mx = Vec::new();
    let mut mean = Vec::new();
    let mut med2 = Vec::new();
    let mut sigma = Vec::new();
    let mut mad = Vec::new();
    for c in 0..img.channels() {
        let plane = img.data().get(c * img.pixel_count()..(c + 1) * img.pixel_count()).unwrap_or(&[]);
        let st = astrot_stats::channel_stats(plane, img.width(), img.height(), false);
        match st {
            Some(s) => {
                med.push(s.median);
                mn.push(s.min);
                mx.push(s.max);
                mean.push(s.mean);
                med2.push(s.median);
                sigma.push(s.sigma);
                mad.push(s.mad);
            }
            None => {
                med.push(f64::NAN);
                mn.push(f64::NAN);
                mx.push(f64::NAN);
                mean.push(f64::NAN);
                med2.push(f64::NAN);
                sigma.push(f64::NAN);
                mad.push(f64::NAN);
            }
        }
    }
    let fmt = |v: &[f64]| {
        let parts: Vec<String> = crate::parx::map_collect(v, |x| if x.is_finite() { format!("{x}") } else { "0".to_string() });
        format!("[{}]", parts.join(","))
    };
    format!(
        "{{\"min\":{},\"max\":{},\"mean\":{},\"median\":{},\"sigma\":{},\"mad\":{},\"medians\":{}}}",
        fmt(&mn),
        fmt(&mx),
        fmt(&mean),
        fmt(&med2),
        fmt(&sigma),
        fmt(&mad),
        fmt(&med)
    )
}

/// Serialise per-channel histograms (`bins` buckets over [0,1], samples clamped)
/// as JSON `[[c0...],[c1...]]`. Also used by the UI side of the bridge.
pub(crate) fn image_histogram_json(img: &astrot_core::Image, bins: usize) -> String {
    let bins = bins.max(1);
    let mut rows = Vec::new();
    for c in 0..img.channels() {
        let plane = img.data().get(c * img.pixel_count()..(c + 1) * img.pixel_count()).unwrap_or(&[]);
        let h = astrot_stats::Histogram::new(plane, bins, 0.0, 1.0);
        let bins_v: Vec<String> = h.map(|h| h.bins.iter().map(u64::to_string).collect()).unwrap_or_else(|| vec!["0".to_string(); bins]);
        rows.push(format!("[{}]", bins_v.join(",")));
    }
    format!("[{}]", rows.join(","))
}

fn json_str(json: &str, key: &str) -> Option<Vec<f64>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let arr = v.get(key)?.as_array()?;
    Some(crate::parx::map_collect(&arr[..], |x| x.as_f64().unwrap_or(0.0)))
}

fn img_medians(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let medians = match img_target(this, cx)? {
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::Stats { id }))? {
            HostReply::Json(j) => json_str(&j, "medians").ok_or_else(|| native_err("no statistics"))?,
            HostReply::Error(e) => return Err(native_err(&e)),
            _ => return Err(native_err("no statistics")),
        },
        ImgTarget::Detached(id) => {
            let j = detached_read(id, |d| image_stats_json(&d.image))?;
            json_str(&j, "medians").ok_or_else(|| native_err("no statistics"))?
        }
    };
    let arr = JsArray::new(cx)?;
    for m in medians {
        arr.push(JsValue::from(m), cx)?;
    }
    Ok(JsValue::from(arr))
}

fn img_get_statistics(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let j = match img_target(this, cx)? {
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::Stats { id }))? {
            HostReply::Json(j) => j,
            HostReply::Error(e) => return Err(native_err(&e)),
            _ => return Err(native_err("no statistics")),
        },
        ImgTarget::Detached(id) => detached_read(id, |d| image_stats_json(&d.image))?,
    };
    let out = ObjectInitializer::new(cx).build();
    // `JSImage::getStatistics()` shape: exactly min/max/mean/median arrays.
    for key in ["min", "max", "mean", "median"] {
        if let Some(vals) = json_str(&j, key) {
            let arr = JsArray::new(cx)?;
            for v in vals {
                arr.push(JsValue::from(v), cx)?;
            }
            out.create_data_property(js_string!(key), JsValue::from(arr), cx)?;
        }
    }
    Ok(JsValue::from(out))
}

fn img_compute_histogram(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let bins = a.first().and_then(js_number).unwrap_or(256.0).max(1.0) as u32;
    let j = match img_target(this, cx)? {
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::Histogram { id, bins }))? {
            HostReply::Json(j) => j,
            HostReply::Error(e) => return Err(native_err(&e)),
            _ => return Err(native_err("no histogram")),
        },
        ImgTarget::Detached(id) => detached_read(id, |d| image_histogram_json(&d.image, bins as usize))?,
    };
    let v: serde_json::Value = serde_json::from_str(&j).map_err(|_| native_err("bad histogram"))?;
    let rows = v.as_array().cloned().unwrap_or_default();
    let outer = JsArray::new(cx)?;
    for row in rows {
        let inner = JsArray::new(cx)?;
        for b in row.as_array().cloned().unwrap_or_default() {
            inner.push(JsValue::from(b.as_u64().unwrap_or(0) as f64), cx)?;
        }
        outer.push(JsValue::from(inner), cx)?;
    }
    Ok(JsValue::from(outer))
}

fn img_get_header_value(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let key = a.first().map(js_to_string).unwrap_or_default();
    if key.is_empty() || key == "undefined" {
        return Err(native_err("getHeaderValue: missing keyword"));
    }
    match img_target(this, cx)? {
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::HeaderValue { id, key }))? {
            HostReply::Text(s) => Ok(JsValue::from(js_string!(s.as_str()))),
            HostReply::Error(e) => Err(native_err(&e)),
            _ => Ok(JsValue::from(js_string!(""))),
        },
        ImgTarget::Detached(id) => {
            let s = detached_read(id, |d| {
                let card = d.image.meta.card(&key);
                card.map(|c| match &c.value {
                    v if v.as_f64().is_some() => {
                        v.as_f64().map(|x| if x.fract() == 0.0 { format!("{x:.0}") } else { format!("{x}") }).unwrap_or_default()
                    }
                    v if v.as_i64().is_some() => v.as_i64().map(|x| x.to_string()).unwrap_or_default(),
                    v => v.as_str().unwrap_or("").to_string(),
                })
                .unwrap_or_default()
            })?;
            Ok(JsValue::from(js_string!(s.as_str())))
        }
    }
}

fn img_push_undo(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    match img_target(this, cx)? {
        ImgTarget::View(id) => {
            let label = a.first().map(js_to_string).unwrap_or_else(|| "script".to_string());
            match with_host(|h| h.host.call(HostCall::PushUndo { id, label }))? {
                HostReply::Error(e) => Err(native_err(&e)),
                _ => js_undefined(),
            }
        }
        ImgTarget::Detached(_) => js_undefined(),
    }
}

fn img_clone(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    match img_target(this, cx)? {
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::Pixels { id }))? {
            HostReply::Pixels(w, h, c, data, meta) => {
                let path_meta: serde_json::Value = serde_json::from_str(&meta).unwrap_or(serde_json::Value::Null);
                let path = path_meta.get("filePath").and_then(serde_json::Value::as_str).map(String::from);
                let img = image_of_reply(w, h, c, data, &meta)?;
                let id = detached_insert(img, path, true);
                Ok(make_image(cx, ImageBinding::Detached(id))?.into())
            }
            HostReply::Error(e) => Err(native_err(&e)),
            _ => Err(native_err("clone: no image data")),
        },
        ImgTarget::Detached(id) => {
            let (img, path, valid) = detached_read(id, |d| (d.image.clone(), d.path.clone(), d.valid))?;
            let nid = detached_insert(img, path, valid);
            Ok(make_image(cx, ImageBinding::Detached(nid))?.into())
        }
    }
}

fn img_load(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let path = a.first().map(js_to_string).unwrap_or_default();
    if path.is_empty() || path == "undefined" {
        return Err(native_err("load: missing file path"));
    }
    match img_target(this, cx)? {
        // Buffer-level load: the window keeps its title and path (the reference JSImage).
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::Load { id, path }))? {
            HostReply::Error(e) => Err(native_err(&e)),
            _ => js_undefined(),
        },
        ImgTarget::Detached(id) => {
            let img = astrot_core::catch_panic("load", || astrot_io::load(std::path::Path::new(&path)))
                .map_err(|e| native_err(&e.to_string()))?;
            detached_write(id, |d| {
                d.image = img;
                d.path = Some(path.clone());
                d.valid = true;
            })?;
            js_undefined()
        }
    }
}

fn img_save(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let path = a.first().map(js_to_string).unwrap_or_default();
    if path.is_empty() || path == "undefined" {
        return Err(native_err("save: missing file path"));
    }
    match img_target(this, cx)? {
        // The window's file is written; the open document is not dirtied.
        ImgTarget::View(id) => match with_host(|h| h.host.call(HostCall::Save { id, path }))? {
            HostReply::Error(e) => Err(native_err(&e)),
            _ => js_undefined(),
        },
        ImgTarget::Detached(id) => {
            // `JSImage::save(filePath, format, bits)` - bits: 0=8, 1=16,
            // 2=32int, 3=32float (defaults to 32float when absent).
            let bits = a.get(2).and_then(js_number).unwrap_or(3.0) as i64;
            let sample = match bits {
                0 => astrot_core::SampleFormat::U8,
                1 => astrot_core::SampleFormat::U16,
                2 => astrot_core::SampleFormat::U32,
                _ => astrot_core::SampleFormat::F32,
            };
            let img = detached_read(id, |d| d.image.clone())?;
            let opts = astrot_io::SaveOptions { sample, ..astrot_io::SaveOptions::default() };
            astrot_core::catch_panic("save", || astrot_io::save_as_shown(std::path::Path::new(&path), &img, &opts))
                .map_err(|e| native_err(&e.to_string()))?;
            js_undefined()
        }
    }
}

fn img_set_buffer(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let t = img_target(this, cx)?;
    let n = |i: usize| a.get(i).and_then(js_number).unwrap_or(0.0);
    let (w, h, c) = (n(0).max(0.0) as u32, n(1).max(0.0) as u32, n(2).max(0.0) as u32);
    if w == 0 || h == 0 || c == 0 {
        return Err(native_err("setBuffer: zero dimension"));
    }
    let arr = a.get(3).and_then(|v| v.as_object()).ok_or_else(|| native_err("setBuffer: data must be an array"))?;
    let len = arr.get(js_string!("length"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0) as usize;
    let need = w as usize * h as usize * c as usize;
    if len != need {
        return Err(native_err(&format!("setBuffer: expected {need} samples, got {len}")));
    }
    let mut data = Vec::with_capacity(need);
    for i in 0..len {
        data.push(arr.get(u32::try_from(i).unwrap_or(u32::MAX), cx).ok().map(|v| js_number(&v).unwrap_or(0.0) as f32).unwrap_or(0.0));
    }
    match t {
        ImgTarget::View(id) => match with_host(|host| host.host.call(HostCall::SetBuffer { id, w, h, c, data }))? {
            HostReply::Error(e) => Err(native_err(&e)),
            _ => js_undefined(),
        },
        ImgTarget::Detached(id) => {
            detached_write(id, |d| {
                d.valid = true;
                let _ = d.image.replace_data(w as usize, h as usize, c as usize, data);
            })?;
            js_undefined()
        }
    }
}

fn img_refresh(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    if let ImgTarget::View(id) = img_target(this, cx)? {
        let _ = with_host(|h| h.host.call(HostCall::Refresh { id }))?;
    }
    js_undefined()
}

/// Live accessor for one image property (`width`/`height`/`channels`/`isValid`/
/// `filePath`/`objectName`): installed as a getter so values always reflect the
/// current buffer, as on the reference's Q_PROPERTY members.
fn install_live(
    obj: &boa_engine::JsObject,
    name: &str,
    getter: fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>,
    cx: &mut Context,
) -> JsResult<()> {
    let get = FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(getter))
        .name(js_string!(format!("get {name}").as_str()))
        .length(0)
        .build();
    obj.define_property_or_throw(
        js_string!(name),
        PropertyDescriptor::builder().get(get).set(JsValue::undefined()).enumerable(true).configurable(true),
        cx,
    )?;
    Ok(())
}

/// How one image facade is backed: a document (with its latest published
/// snapshot for the geometry/properties, like the reference's Q_PROPERTY reads) or a
/// detached-buffer id (live getters on the worker-side store).
#[derive(Debug, Clone)]
enum ImageBinding {
    View(JsViewInfo),
    Detached(i64),
}

/// Build the full `JSImage` facade: live geometry accessors, pixel access,
/// statistics, histograms, header reads, clone/save/load/setBuffer. The exact
/// member set of the reference's `JSImage`.
fn make_image(cx: &mut Context, binding: ImageBinding) -> JsResult<JsObject> {
    let obj = ObjectInitializer::new(cx)
        .function(NativeFunction::from_fn_ptr(img_get_pixel), js_string!("getPixel"), 3)
        .function(NativeFunction::from_fn_ptr(img_set_pixel), js_string!("setPixel"), 4)
        .function(NativeFunction::from_fn_ptr(img_medians), js_string!("medians"), 0)
        .function(NativeFunction::from_fn_ptr(img_get_statistics), js_string!("getStatistics"), 0)
        .function(NativeFunction::from_fn_ptr(img_compute_histogram), js_string!("computeHistogram"), 1)
        .function(NativeFunction::from_fn_ptr(img_get_header_value), js_string!("getHeaderValue"), 1)
        .function(NativeFunction::from_fn_ptr(img_push_undo), js_string!("pushUndo"), 1)
        .function(NativeFunction::from_fn_ptr(img_clone), js_string!("clone"), 0)
        .function(NativeFunction::from_fn_ptr(img_load), js_string!("load"), 1)
        .function(NativeFunction::from_fn_ptr(img_save), js_string!("save"), 3)
        .function(NativeFunction::from_fn_ptr(img_set_buffer), js_string!("setBuffer"), 4)
        .function(NativeFunction::from_fn_ptr(img_refresh), js_string!("refresh"), 0)
        .build();
    match binding {
        ImageBinding::View(v) => {
            // View-bound facade: properties are the latest frame snapshot (republished
            // every frame, so scripts observe post-command values fresh), methods
            // round-trip to the host for live data.
            let id32 = i32::try_from(v.id).unwrap_or(i32::MAX);
            obj.define_property_or_throw(
                js_string!("__viewId"),
                PropertyDescriptor::builder().value(JsValue::from(id32)).writable(false).enumerable(false).configurable(false),
                cx,
            )?;
            obj.create_data_property(js_string!("width"), JsValue::from(v.width), cx)?;
            obj.create_data_property(js_string!("height"), JsValue::from(v.height), cx)?;
            obj.create_data_property(js_string!("channels"), JsValue::from(v.channels), cx)?;
            obj.create_data_property(js_string!("isValid"), JsValue::from(true), cx)?;
            obj.create_data_property(js_string!("filePath"), JsValue::from(js_string!(v.file_path.as_str())), cx)?;
            obj.create_data_property(js_string!("objectName"), JsValue::from(js_string!(v.object_name.as_str())), cx)?;
        }
        ImageBinding::Detached(id) => {
            // Detached facade: live getters, exactly the reference's dynamic Q_PROPERTYs.
            obj.define_property_or_throw(
                js_string!("__imgId"),
                PropertyDescriptor::builder().value(JsValue::from(id)).writable(false).enumerable(false).configurable(false),
                cx,
            )?;
            install_live(&obj, "width", img_width, cx)?;
            install_live(&obj, "height", img_height, cx)?;
            install_live(&obj, "channels", img_channels, cx)?;
            install_live(&obj, "isValid", img_is_valid, cx)?;
            install_live(&obj, "filePath", img_file_path, cx)?;
            install_live(&obj, "objectName", img_object_name, cx)?;
        }
    }
    Ok(obj)
}

fn view_refresh(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let mut id = 0i64;
    if let Some(o) = this.as_object()
        && let Some(n) = js_number(&o.get(js_string!("__viewId"), cx)?)
    {
        id = n as i64;
    }
    let id = if id > 0 { id } else { with_host(|h| h.host.active_view())? };
    let _ = with_host(|h| h.host.call(HostCall::Refresh { id }))?;
    js_undefined()
}

fn app_active_window(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let id = with_host(|h| h.host.active_view())?;
    if id <= 0 {
        return Ok(JsValue::null());
    }
    match with_host(|h| h.host.list_views())?.into_iter().find(|x| x.id == id) {
        Some(v) => make_view(cx, &v),
        None => Ok(JsValue::null()),
    }
}

fn app_windows(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let views = with_host(|h| h.host.list_views())?;
    let arr = JsArray::new(cx)?;
    for v in views {
        arr.push(make_view(cx, &v)?, cx)?;
    }
    Ok(JsValue::from(arr))
}

fn app_open(_t: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let path = a.first().map(js_to_string).unwrap_or_default();
    if path.is_empty() || path == "undefined" {
        return Err(native_err("App.open: missing path"));
    }
    match with_host(|h| h.host.call(HostCall::Open { path }))? {
        HostReply::ViewId(id) if id > 0 => match with_host(|h| h.host.list_views())?.into_iter().find(|x| x.id == id) {
            Some(v) => make_view(cx, &v),
            None => Ok(JsValue::null()),
        },
        HostReply::Error(e) => Err(native_err(&e)),
        _ => Ok(JsValue::null()),
    }
}

fn app_log(_t: &JsValue, a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    let msg = a.first().map(js_to_string).unwrap_or_default();
    let ty = a.get(1).and_then(js_number).map(|x| x as i32).unwrap_or(0);
    let _ = with_host(|h| h.host.call(HostCall::Log { ty, msg }))?;
    js_undefined()
}

fn app_version(_t: &JsValue, _a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(js_string!(env!("CARGO_PKG_VERSION"))))
}

fn app_app_name(_t: &JsValue, _a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(js_string!("AstroT")))
}

fn app_sleep(_t: &JsValue, a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    let ms = a.first().and_then(js_number).map(|x| x.max(0.0) as u64).unwrap_or(0);
    let until = std::time::Instant::now() + Duration::from_millis(ms.min(60_000));
    while let Some(left) = until.checked_duration_since(std::time::Instant::now()).filter(|d| !d.is_zero()) {
        if with_host(|h| h.cancel.load(Ordering::SeqCst))? {
            return Err(native_err("script canceled"));
        }
        std::thread::sleep(left.min(Duration::from_millis(50)));
    }
    js_undefined()
}

/// `App.undo()` / `App.redo()` - the reference's Q_INVOKABLE pair on the reference
/// object; they undo/redo the top step of the active window.
fn app_undo(_t: &JsValue, _a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    match with_host(|h| h.host.call(HostCall::Undo { id: 0 }))? {
        HostReply::Text(label) => Ok(JsValue::from(js_string!(label.as_str()))),
        HostReply::Error(e) => Err(native_err(&e)),
        _ => js_undefined(),
    }
}

fn app_redo(_t: &JsValue, _a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    match with_host(|h| h.host.call(HostCall::Redo { id: 0 }))? {
        HostReply::Text(label) => Ok(JsValue::from(js_string!(label.as_str()))),
        HostReply::Error(e) => Err(native_err(&e)),
        _ => js_undefined(),
    }
}

/// `App.run(line, [view])`: any command of the engine, typed as in the console or a script
/// (`"planet_wavelets -hf=20"`, `"stack r_light rej w 3 3 -norm=addscale"`), on the given view or
/// on the active one. It returns the text the command wrote and throws its error; the step goes
/// to the history of the image like the same line typed in the console.
fn app_run(_t: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    if with_host(|h| h.cancel.load(Ordering::SeqCst))? {
        return Err(native_err("script canceled"));
    }
    let line = a.first().map(js_to_string).unwrap_or_default();
    if line.trim().is_empty() || line == "undefined" {
        return Err(native_err("App.run: missing command line"));
    }
    let view_id = resolve_view_id(a.get(1), cx)?;
    if view_id >= DETACHED_BASE {
        let text = exec_detached(view_id, |e| e.exec_line(&line))?;
        return Ok(JsValue::from(js_string!(text.as_str())));
    }
    match with_host(|h| h.host.call(HostCall::Exec { id: view_id, cmd: line }))? {
        HostReply::Text(t) => Ok(JsValue::from(js_string!(t.as_str()))),
        HostReply::Error(e) => Err(native_err(&e)),
        _ => js_undefined(),
    }
}

/// One parameter of a tool as scripts see it (`Tools.params(name)`).
fn param_meta(p: &astrot_engine::Param) -> serde_json::Value {
    use astrot_engine::ParamKind as K;
    use serde_json::json;
    let label = p.label.trim().trim_end_matches(':');
    let mut o = serde_json::Map::new();
    o.insert("key".into(), json!(p.key));
    o.insert("label".into(), json!(label));
    o.insert("tooltip".into(), json!(p.tooltip));
    match p.kind {
        K::Float { min, max, default, step, decimals } => {
            o.insert("type".into(), json!("number"));
            o.insert("min".into(), json!(min));
            o.insert("max".into(), json!(max));
            o.insert("default".into(), json!(default));
            o.insert("step".into(), json!(step));
            o.insert("decimals".into(), json!(decimals));
        }
        K::Int { min, max, default } => {
            o.insert("type".into(), json!("integer"));
            o.insert("min".into(), json!(min));
            o.insert("max".into(), json!(max));
            o.insert("default".into(), json!(default));
        }
        K::Bool { default } => {
            o.insert("type".into(), json!("boolean"));
            o.insert("default".into(), json!(default));
        }
        K::Choice { options, default } => {
            o.insert("type".into(), json!("choice"));
            o.insert("default".into(), json!(default));
            o.insert("options".into(), json!(options.iter().map(|(v, l)| json!({ "value": v, "label": l })).collect::<Vec<_>>()));
        }
        K::IntChoice { options, default } => {
            o.insert("type".into(), json!("choice"));
            o.insert("default".into(), json!(default));
            o.insert("options".into(), json!(options.iter().map(|(v, l)| json!({ "value": v, "label": l })).collect::<Vec<_>>()));
        }
        K::Text { default, multiline } => {
            o.insert("type".into(), json!(if multiline { "text (multi-line)" } else { "text" }));
            o.insert("default".into(), json!(default));
        }
        K::View { optional } => {
            o.insert("type".into(), json!("image"));
            o.insert("optional".into(), json!(optional));
        }
        K::Path { optional } => {
            o.insert("type".into(), json!("file"));
            o.insert("optional".into(), json!(optional));
        }
        K::Info { .. } => {
            o.insert("type".into(), json!("info"));
        }
    }
    serde_json::Value::Object(o)
}

/// Every tool of the engine for `Tool` / `Tools`: its summary, its usage line, the values its
/// window opens on (the defaults of the command with every row at its own default) and its rows.
fn tool_catalogue() -> &'static std::collections::BTreeMap<String, String> {
    static CAT: std::sync::OnceLock<std::collections::BTreeMap<String, String>> = std::sync::OnceLock::new();
    CAT.get_or_init(|| {
        use astrot_engine::ParamKind as K;
        let e = astrot_engine::Engine::new();
        let mut out = std::collections::BTreeMap::new();
        for spec in e.commands() {
            let mut defaults = e.dialog_defaults(spec.name).unwrap_or_else(|| serde_json::json!({}));
            if let serde_json::Value::Object(map) = &mut defaults {
                for p in spec.params {
                    let v = match p.kind {
                        K::Float { default, .. } => serde_json::json!(crate::jsconsole_data::clean_f64(default)),
                        K::Int { default, .. } => serde_json::json!(default),
                        K::Bool { default } => serde_json::json!(default),
                        K::Choice { default, .. } => serde_json::json!(default),
                        K::IntChoice { default, .. } => serde_json::json!(default),
                        K::Text { default, .. } => serde_json::json!(default),
                        K::View { .. } => serde_json::Value::Null,
                        K::Path { .. } => serde_json::json!(""),
                        K::Info { .. } => continue,
                    };
                    map.insert(p.key.to_string(), v);
                }
            }
            let mut meta = serde_json::json!({
                "name": spec.name,
                "summary": spec.summary,
                "usage": spec.usage,
                "needsImage": spec.needs_image,
                "defaults": defaults,
                "params": spec.params.iter().filter(|p| !matches!(p.kind, K::Info { .. })).map(param_meta).collect::<Vec<_>>(),
            });
            crate::jsconsole_data::clean_json_numbers(&mut meta);
            out.insert(spec.name.to_string(), meta.to_string());
            for a in spec.aliases {
                out.entry((*a).to_string()).or_insert_with(|| meta.to_string());
            }
        }
        out
    })
}

/// `__tools_list()`: the JSON array of the tool names.
fn tools_list(_t: &JsValue, _a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    let names: Vec<&String> = tool_catalogue().keys().collect();
    Ok(JsValue::from(js_string!(serde_json::to_string(&names).unwrap_or_default().as_str())))
}

/// `__tools_meta(name)`: the JSON of one tool, or an error naming the unknown tool.
fn tools_meta(_t: &JsValue, a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    let name = a.first().map(js_to_string).unwrap_or_default();
    match tool_catalogue().get(name.trim()) {
        Some(m) => Ok(JsValue::from(js_string!(m.as_str()))),
        None => Err(native_err(&format!("Tool: unknown tool `{name}` (Tools.list() names them)"))),
    }
}

/// `__tools_exec(name, json, viewId)`: run the tool with those values on the view (0: active).
fn tools_exec(_t: &JsValue, a: &[JsValue], _c: &mut Context) -> JsResult<JsValue> {
    if with_host(|h| h.cancel.load(Ordering::SeqCst))? {
        return Err(native_err("script canceled"));
    }
    let cmd = a.first().map(js_to_string).unwrap_or_default();
    let json = a.get(1).map(js_to_string).unwrap_or_else(|| "{}".into());
    let id = a.get(2).and_then(js_number).unwrap_or(0.0) as i64;
    if id >= DETACHED_BASE {
        let values: serde_json::Value = serde_json::from_str(&json).map_err(|e| native_err(&format!("{cmd}: invalid values: {e}")))?;
        let text = exec_detached(id, |e| e.exec_json(&cmd, &values))?;
        return Ok(JsValue::from(js_string!(text.as_str())));
    }
    match with_host(|h| h.host.call(HostCall::ExecValues { id, cmd, json }))? {
        HostReply::Text(t) => Ok(JsValue::from(js_string!(t.as_str()))),
        HostReply::Error(e) => Err(native_err(&e)),
        _ => js_undefined(),
    }
}

/// `Tool` and `Tools`: every tool of the engine as an object whose properties are the rows of
/// its window (`tool.hf = 20`), `executeOn(view)` running it as the Apply button does.
const TOOLS_PRELUDE: &str = r#"
(function () {
  function viewId(v) {
    if (v === undefined || v === null) { return 0; }
    if (typeof v === 'number') { return v; }
    if (typeof v.__imgId === 'number') { return v.__imgId; }
    if (typeof v.__viewId === 'number') { return v.__viewId; }
    if (typeof v.id === 'number') { return v.id; }
    return 0;
  }
  function Tool(name) {
    var meta = JSON.parse(__tools_meta(name));
    var self = (this instanceof Tool) ? this : Object.create(Tool.prototype);
    Object.defineProperty(self, '__tool', { value: meta.name, enumerable: false });
    Object.defineProperty(self, '__meta', { value: meta, enumerable: false });
    for (var k in meta.defaults) { self[k] = meta.defaults[k]; }
    return self;
  }
  Tool.prototype.name = function () { return this.__tool; };
  Tool.prototype.info = function () { return this.__meta; };
  Tool.prototype.parameters = function () {
    var out = {};
    for (var k in this) {
      if (Object.prototype.hasOwnProperty.call(this, k) && typeof this[k] !== 'function') { out[k] = this[k]; }
    }
    return out;
  };
  Tool.prototype.executeOn = function (view) {
    var values = this.parameters();
    var params = this.__meta.params;
    // A row that takes an image accepts a view, an image of a view, or its id.
    for (var i = 0; i < params.length; i++) {
      var p = params[i];
      if (p.type === 'image' && values[p.key] !== null && typeof values[p.key] === 'object') {
        values[p.key] = viewId(values[p.key]);
      }
    }
    return __tools_exec(this.__tool, JSON.stringify(values), viewId(view));
  };
  globalThis.Tool = Tool;
  globalThis.Tools = {
    list: function () { return JSON.parse(__tools_list()); },
    info: function (name) { return JSON.parse(__tools_meta(name)); },
    params: function (name) { return JSON.parse(__tools_meta(name)).params; },
    defaults: function (name) { return JSON.parse(__tools_meta(name)).defaults; },
    create: function (name) { return new Tool(name); },
    run: function (name, values, view) {
      var t = new Tool(name);
      if (values) { for (var k in values) { t[k] = values[k]; } }
      return t.executeOn(view);
    }
  };
})();
"#;

/// The names of every command `App.run` accepts, sorted.
fn command_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut v: Vec<String> = astrot_engine::Engine::new().commands().iter().map(|c| c.name.to_string()).collect();
        v.sort();
        v.dedup();
        v
    })
}

/// The file a composition reports (`Saving image: <path>`).
fn composed_file(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .find_map(|l| l.split_once("saving image: ").or_else(|| l.split_once("Saving image: ")).map(|(_, p)| p.trim().to_string()))
}

/// `App.menu(path)`: one entry of the menus, as a click on it. Reply `Text` (the full path).
fn app_menu(_t: &JsValue, a: &[JsValue], _cx: &mut Context) -> JsResult<JsValue> {
    let path = a.first().map(js_to_string).unwrap_or_default();
    if path.trim().is_empty() || path == "undefined" {
        return Err(native_err("App.menu: missing menu path"));
    }
    match with_host(|h| h.host.call(HostCall::Menu { path }))? {
        HostReply::Text(t) => Ok(JsValue::from(js_string!(t.as_str()))),
        HostReply::Error(e) => Err(native_err(&e)),
        _ => js_undefined(),
    }
}

/// `App.menus()`: the full paths of every menu entry `App.menu` accepts.
fn app_menus(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let arr = JsArray::new(cx)?;
    for m in crate::menus::MENU {
        arr.push(JsValue::from(js_string!(m.path)), cx)?;
    }
    Ok(JsValue::from(arr))
}

/// `App.commands()`: the array of the command names `App.run` accepts.
fn app_commands(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let arr = JsArray::new(cx)?;
    for n in command_names() {
        arr.push(JsValue::from(js_string!(n.as_str())), cx)?;
    }
    Ok(JsValue::from(arr))
}

fn register_app(ctx: &mut Context) -> SetupResult {
    let app = ObjectInitializer::new(ctx)
        .function(NativeFunction::from_fn_ptr(app_active_window), js_string!("activeWindow"), 0)
        .function(NativeFunction::from_fn_ptr(app_windows), js_string!("windows"), 0)
        .function(NativeFunction::from_fn_ptr(app_open), js_string!("open"), 1)
        .function(NativeFunction::from_fn_ptr(app_log), js_string!("log"), 2)
        .function(NativeFunction::from_fn_ptr(app_version), js_string!("version"), 0)
        .function(NativeFunction::from_fn_ptr(app_app_name), js_string!("appName"), 0)
        .function(NativeFunction::from_fn_ptr(app_sleep), js_string!("sleep"), 1)
        .function(NativeFunction::from_fn_ptr(app_undo), js_string!("undo"), 0)
        .function(NativeFunction::from_fn_ptr(app_redo), js_string!("redo"), 0)
        .function(NativeFunction::from_fn_ptr(app_run), js_string!("run"), 2)
        .function(NativeFunction::from_fn_ptr(app_commands), js_string!("commands"), 0)
        .function(NativeFunction::from_fn_ptr(app_menu), js_string!("menu"), 1)
        .function(NativeFunction::from_fn_ptr(app_menus), js_string!("menus"), 0)
        .build();
    ctx.register_global_property(js_string!("App"), app, Attribute::all())?;
    for (name, f) in [
        ("__tools_list", tools_list as fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>),
        ("__tools_meta", tools_meta),
        ("__tools_exec", tools_exec),
    ] {
        let func = NativeFunction::from_fn_ptr(f).to_js_function(ctx.realm());
        ctx.register_global_property(js_string!(name), func, Attribute::all())?;
    }
    Ok(())
}

fn register_sleep_fn(ctx: &mut Context) -> SetupResult {
    // The reference exposes `sleep(ms)` as a global helper that forwards to App.sleep.
    let f = NativeFunction::from_fn_ptr(app_sleep).to_js_function(ctx.realm());
    ctx.register_global_property(js_string!("sleep"), f, Attribute::all())?;
    Ok(())
}

// =============================================================================
// Scripted UI widgets (the reference JSUI): Dialog + controls + sizers
// =============================================================================
//
// Architecture, matching how the reference's JSDialog works on Qt: the widget objects
// live on the JS worker as plain objects with a hidden `__widget` kind tag and
// a unique `__wid`; `Dialog.execute()` serialises the whole widget tree to JSON
// and hands it to the UI thread (`HostCall::DialogRun`), which renders it every
// frame with egui as a modal window. UI interactions are queued as events; the
// blocked worker polls (`HostCall::DialogPoll`), applies the values back onto
// the JS objects and invokes their handlers (onClick/onValueChanged/onToggled/
// onIndexChanged) - the same signal/slot shape as the reference's QJSEngine callbacks,
// just over the channel instead of Qt connections. `Dialog.ok()/cancel()`
// (`HostCall::DialogClose`) and the window close button end the run.

// Live-script widget registry: unique id -> JS object (kept for event dispatch).
thread_local! {
    static WIDGETS: RefCell<std::collections::HashMap<i64, JsObject>> = RefCell::new(std::collections::HashMap::new());
    static NEXT_WIDGET_ID: std::cell::Cell<i64> = const { std::cell::Cell::new(1) };
}

fn next_widget_id() -> i64 {
    NEXT_WIDGET_ID.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    })
}

/// Append to a JS array held as a plain object (`children.push` equivalent).
fn js_push(arr: &JsObject, v: JsValue, cx: &mut Context) -> JsResult<()> {
    let lenv = arr.get(js_string!("length"), cx)?;
    let n = js_number(&lenv).unwrap_or(0.0) as u32;
    arr.create_data_property(n, v, cx)?;
    arr.set(js_string!("length"), JsValue::from(n + 1), false, cx)?;
    Ok(())
}

/// Base object for one widget: hidden kind tag + id, registered for events.
fn widget_base(kind: &str, cx: &mut Context) -> JsResult<JsObject> {
    let o = ObjectInitializer::new(cx).build();
    let id = next_widget_id();
    o.define_property_or_throw(
        js_string!("__widget"),
        PropertyDescriptor::builder().value(JsValue::from(js_string!(kind))).writable(false).enumerable(false).configurable(false),
        cx,
    )?;
    o.define_property_or_throw(
        js_string!("__wid"),
        PropertyDescriptor::builder().value(JsValue::from(id)).writable(false).enumerable(false).configurable(false),
        cx,
    )?;
    WIDGETS.with(|w| {
        w.borrow_mut().insert(id, o.clone());
    });
    Ok(o)
}

fn wset_num(o: &JsObject, name: &str, v: f64, cx: &mut Context) -> JsResult<()> {
    o.create_data_property(js_string!(name), JsValue::from(v), cx)?;
    Ok(())
}

fn wset_str(o: &JsObject, name: &str, v: &str, cx: &mut Context) -> JsResult<()> {
    o.create_data_property(js_string!(name), JsValue::from(js_string!(v)), cx)?;
    Ok(())
}

fn wset_bool(o: &JsObject, name: &str, v: bool, cx: &mut Context) -> JsResult<()> {
    o.create_data_property(js_string!(name), JsValue::from(v), cx)?;
    Ok(())
}

/// `JSDialog`: `windowTitle`, `width`, `height`, `setSizer`, `execute`,
/// `ok`, `cancel`.
fn ctor_dialog(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = widget_base("dialog", cx)?;
    wset_str(&o, "windowTitle", "Script Dialog", cx)?;
    wset_num(&o, "width", 380.0, cx)?;
    wset_num(&o, "height", 240.0, cx)?;
    o.create_data_property(
        js_string!("setSizer"),
        JsValue::from(NativeFunction::from_fn_ptr(dialog_set_sizer).to_js_function(cx.realm())),
        cx,
    )?;
    o.create_data_property(
        js_string!("execute"),
        JsValue::from(NativeFunction::from_fn_ptr(dialog_execute).to_js_function(cx.realm())),
        cx,
    )?;
    o.create_data_property(js_string!("ok"), JsValue::from(NativeFunction::from_fn_ptr(dialog_ok).to_js_function(cx.realm())), cx)?;
    o.create_data_property(js_string!("cancel"), JsValue::from(NativeFunction::from_fn_ptr(dialog_cancel).to_js_function(cx.realm())), cx)?;
    Ok(o.into())
}

fn sizer_ctor(kind: &'static str, _t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = widget_base(kind, cx)?;
    wset_num(&o, "spacing", 6.0, cx)?;
    wset_num(&o, "margin", 0.0, cx)?;
    let children = JsArray::new(cx)?;
    o.define_property_or_throw(
        js_string!("__children"),
        PropertyDescriptor::builder().value(JsValue::from(children)).writable(true).enumerable(false).configurable(true),
        cx,
    )?;
    o.create_data_property(js_string!("add"), JsValue::from(NativeFunction::from_fn_ptr(sizer_add).to_js_function(cx.realm())), cx)?;
    o.create_data_property(
        js_string!("addStretch"),
        JsValue::from(NativeFunction::from_fn_ptr(sizer_add_stretch).to_js_function(cx.realm())),
        cx,
    )?;
    o.create_data_property(
        js_string!("addSpacing"),
        JsValue::from(NativeFunction::from_fn_ptr(sizer_add_spacing).to_js_function(cx.realm())),
        cx,
    )?;
    Ok(o.into())
}

fn ctor_vsizer(t: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    sizer_ctor("vsizer", t, a, cx)
}

fn ctor_hsizer(t: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    sizer_ctor("hsizer", t, a, cx)
}

/// One wrapped sizer child entry `{node, stretch}`.
fn child_entry(node: &JsValue, stretch: f64, cx: &mut Context) -> JsResult<JsValue> {
    let e = ObjectInitializer::new(cx).build();
    e.define_property_or_throw(
        js_string!("node"),
        PropertyDescriptor::builder().value(node.clone()).writable(true).enumerable(true).configurable(true),
        cx,
    )?;
    e.define_property_or_throw(
        js_string!("stretch"),
        PropertyDescriptor::builder().value(JsValue::from(stretch)).writable(true).enumerable(true).configurable(true),
        cx,
    )?;
    Ok(e.into())
}

fn sizer_child_len(this: &JsValue, cx: &mut Context) -> JsResult<(JsObject, u32)> {
    let o = this.as_object().ok_or_else(|| native_err("sizer method on non-object"))?;
    let children = o.get(js_string!("__children"), cx)?.as_object().ok_or_else(|| native_err("not a sizer"))?;
    let len = children.get(js_string!("length"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0) as u32;
    Ok((children, len))
}

fn sizer_add(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let node = a.first().cloned().unwrap_or(JsValue::null());
    let stretch = a.get(1).and_then(js_number).unwrap_or(0.0);
    let (children, len) = sizer_child_len(this, cx)?;
    js_push(&children, child_entry(&node, stretch, cx)?, cx)?;
    debug_assert!({
        let (_, after) = sizer_child_len(this, cx)?;
        after == len + 1
    });
    js_undefined()
}

fn sizer_add_stretch(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let factor = a.first().and_then(js_number).unwrap_or(1.0);
    let spacer = ObjectInitializer::new(cx)
        .property(js_string!("__spacer"), true, Attribute::READONLY | Attribute::NON_ENUMERABLE)
        .property(js_string!("factor"), factor, Attribute::READONLY)
        .build();
    let (children, _) = sizer_child_len(this, cx)?;
    js_push(&children, child_entry(&spacer.into(), factor, cx)?, cx)?;
    js_undefined()
}

fn sizer_add_spacing(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let px = a.first().and_then(js_number).unwrap_or(0.0);
    let spacer = ObjectInitializer::new(cx)
        .property(js_string!("__spacing"), true, Attribute::READONLY | Attribute::NON_ENUMERABLE)
        .property(js_string!("pixels"), px, Attribute::READONLY)
        .build();
    let (children, _) = sizer_child_len(this, cx)?;
    js_push(&children, child_entry(&spacer.into(), 0.0, cx)?, cx)?;
    js_undefined()
}

/// `JSLabel`: `text` (constructor arg), `wordWrap`, `alignment`.
fn ctor_label(_t: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = widget_base("label", cx)?;
    let text = a.first().map(js_to_string).unwrap_or_default();
    let text = if text == "undefined" { String::new() } else { text };
    wset_str(&o, "text", &text, cx)?;
    wset_bool(&o, "wordWrap", false, cx)?;
    wset_num(&o, "alignment", 33.0, cx)?; // Qt::AlignLeft | Qt::AlignVCenter
    Ok(o.into())
}

/// `JSPushButton`: `text`, `checkable`, `checked`, `onClick`.
fn ctor_button(_t: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = widget_base("button", cx)?;
    let text = a.first().map(js_to_string).unwrap_or_default();
    let text = if text == "undefined" { String::new() } else { text };
    wset_str(&o, "text", &text, cx)?;
    wset_bool(&o, "checkable", false, cx)?;
    wset_bool(&o, "checked", false, cx)?;
    o.create_data_property(js_string!("onClick"), JsValue::null(), cx)?;
    Ok(o.into())
}

/// `JSSlider`: integer `min/max/value/step`, `onValueChanged`.
fn ctor_slider(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = widget_base("slider", cx)?;
    wset_num(&o, "min", 0.0, cx)?;
    wset_num(&o, "max", 100.0, cx)?;
    wset_num(&o, "value", 0.0, cx)?;
    wset_num(&o, "step", 1.0, cx)?;
    o.create_data_property(js_string!("onValueChanged"), JsValue::null(), cx)?;
    Ok(o.into())
}

/// `JSSpinBox`: float `min/max/value/step`, `precision`, `suffix`,
/// `onValueChanged`.
fn ctor_spinbox(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = widget_base("spinbox", cx)?;
    wset_num(&o, "min", 0.0, cx)?;
    wset_num(&o, "max", 1.0, cx)?;
    wset_num(&o, "value", 0.0, cx)?;
    wset_num(&o, "step", 0.01, cx)?;
    wset_num(&o, "precision", 2.0, cx)?;
    wset_str(&o, "suffix", "", cx)?;
    o.create_data_property(js_string!("onValueChanged"), JsValue::null(), cx)?;
    Ok(o.into())
}

/// `JSCheckBox`: `text`, `checked`, `onToggled`.
fn ctor_checkbox(_t: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = widget_base("checkbox", cx)?;
    let text = a.first().map(js_to_string).unwrap_or_default();
    let text = if text == "undefined" { String::new() } else { text };
    wset_str(&o, "text", &text, cx)?;
    wset_bool(&o, "checked", false, cx)?;
    o.create_data_property(js_string!("onToggled"), JsValue::null(), cx)?;
    Ok(o.into())
}

/// `JSComboBox`: `items` (methods add), `selectedIndex`, `currentText`,
/// `onIndexChanged`.
fn ctor_combobox(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = widget_base("combo", cx)?;
    let items = JsArray::new(cx)?;
    o.define_property_or_throw(
        js_string!("__items"),
        PropertyDescriptor::builder().value(JsValue::from(items)).writable(true).enumerable(false).configurable(true),
        cx,
    )?;
    wset_num(&o, "selectedIndex", 0.0, cx)?;
    wset_str(&o, "currentText", "", cx)?;
    o.create_data_property(js_string!("items"), JsArray::new(cx)?, cx)?;
    o.create_data_property(js_string!("onIndexChanged"), JsValue::null(), cx)?;
    o.create_data_property(
        js_string!("addItem"),
        JsValue::from(NativeFunction::from_fn_ptr(combo_add_item).to_js_function(cx.realm())),
        cx,
    )?;
    o.create_data_property(
        js_string!("clearItems"),
        JsValue::from(NativeFunction::from_fn_ptr(combo_clear_items).to_js_function(cx.realm())),
        cx,
    )?;
    Ok(o.into())
}

fn combo_add_item(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = this.as_object().ok_or_else(|| native_err("addItem on non-object"))?;
    let text = a.first().map(js_to_string).unwrap_or_default();
    let items = o.get(js_string!("__items"), cx)?.as_object().ok_or_else(|| native_err("not a combo"))?;
    js_push(&items, JsValue::from(js_string!(text.as_str())), cx)?;
    // Mirror the public read-only `items` view.
    let n = items.get(js_string!("length"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0) as usize;
    let public = JsArray::new(cx)?;
    for i in 0..n {
        public.push(items.get(i as u32, cx)?, cx)?;
    }
    o.create_data_property(js_string!("items"), public, cx)?;
    if n == 1 {
        o.create_data_property(js_string!("currentText"), JsValue::from(js_string!(text.as_str())), cx)?;
        o.create_data_property(js_string!("selectedIndex"), JsValue::from(0.0), cx)?;
    }
    js_undefined()
}

fn combo_clear_items(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = this.as_object().ok_or_else(|| native_err("clearItems on non-object"))?;
    let empty = JsArray::new(cx)?;
    o.define_property_or_throw(
        js_string!("__items"),
        PropertyDescriptor::builder().value(JsValue::from(empty)).writable(true).enumerable(false).configurable(true),
        cx,
    )?;
    o.create_data_property(js_string!("items"), JsArray::new(cx)?, cx)?;
    o.create_data_property(js_string!("selectedIndex"), JsValue::from(0.0), cx)?;
    o.create_data_property(js_string!("currentText"), JsValue::from(js_string!("")), cx)?;
    js_undefined()
}

/// `JSScriptHistogram`: `logScale/showGrid/showCurve/minHeight` +
/// `setData/setGhostData/setCurve/clear`. Data held hidden as JSON strings for
/// the serialiser.
fn ctor_histogram(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = widget_base("histogram", cx)?;
    wset_bool(&o, "logScale", false, cx)?;
    wset_bool(&o, "showGrid", true, cx)?;
    wset_bool(&o, "showCurve", true, cx)?;
    wset_num(&o, "minHeight", 120.0, cx)?;
    let methods: [HostMethod; 4] =
        [("setData", hist_set_data), ("setGhostData", hist_set_ghost), ("setCurve", hist_set_curve), ("clear", hist_clear)];
    for (k, m) in methods {
        o.create_data_property(js_string!(k), JsValue::from(NativeFunction::from_fn_ptr(m).to_js_function(cx.realm())), cx)?;
    }
    o.define_property_or_throw(
        js_string!("__hist"),
        PropertyDescriptor::builder().value(JsValue::from(js_string!("{}"))).writable(true).enumerable(false).configurable(true),
        cx,
    )?;
    Ok(o.into())
}

/// Flatten one JS array-of-arrays-or-numbers argument into a JSON string for
/// the hidden histogram store. Numbers row-per-channel.
fn js_matrix_json(v: Option<&JsValue>, cx: &mut Context) -> JsResult<String> {
    let Some(v) = v else { return Ok("[]".to_string()) };
    let Some(arr) = v.as_object() else { return Ok("[]".to_string()) };
    let n = arr.get(js_string!("length"), cx).ok().and_then(|x| js_number(&x)).unwrap_or(0.0) as usize;
    let mut rows: Vec<Vec<f64>> = Vec::new();
    for i in 0..n {
        let row_v = arr.get(u32::try_from(i).unwrap_or(u32::MAX), cx)?;
        if let Some(row) = row_v.as_object() {
            let m = row.get(js_string!("length"), cx).ok().and_then(|x| js_number(&x)).unwrap_or(0.0) as usize;
            let mut out = Vec::with_capacity(m);
            for j in 0..m {
                out.push(row.get(u32::try_from(j).unwrap_or(u32::MAX), cx).ok().and_then(|x| js_number(&x)).unwrap_or(0.0));
            }
            rows.push(out);
        } else if let Some(num) = js_number(&row_v) {
            rows.push(vec![num]);
        }
    }
    serde_json::to_string(&rows).map_err(|_| native_err("histogram data"))
}

fn hist_set_data(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = this.as_object().ok_or_else(|| native_err("setData on non-object"))?;
    let data = js_matrix_json(a.first(), cx)?;
    let cur = o.get(js_string!("__hist"), cx)?.as_string().map(|s| s.to_std_string_escaped()).unwrap_or_else(|| "{}".to_string());
    let mut cur: serde_json::Value = serde_json::from_str(&cur).unwrap_or(serde_json::json!({}));
    cur["data"] = serde_json::from_str(&data).unwrap_or(serde_json::json!([]));
    cur["channels"] = serde_json::json!(a.get(1).and_then(js_number).unwrap_or(1.0));
    o.create_data_property(js_string!("__hist"), JsValue::from(js_string!(cur.to_string().as_str())), cx)?;
    js_undefined()
}

fn hist_set_ghost(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = this.as_object().ok_or_else(|| native_err("setGhostData on non-object"))?;
    let data = js_matrix_json(a.first(), cx)?;
    let cur = o.get(js_string!("__hist"), cx)?.as_string().map(|s| s.to_std_string_escaped()).unwrap_or_else(|| "{}".to_string());
    let mut cur: serde_json::Value = serde_json::from_str(&cur).unwrap_or(serde_json::json!({}));
    cur["ghost"] = serde_json::from_str(&data).unwrap_or(serde_json::json!([]));
    o.create_data_property(js_string!("__hist"), JsValue::from(js_string!(cur.to_string().as_str())), cx)?;
    js_undefined()
}

fn hist_set_curve(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = this.as_object().ok_or_else(|| native_err("setCurve on non-object"))?;
    // `lut`: one flat array of floats [0..1].
    let mut lut: Vec<f64> = Vec::new();
    if let Some(arr) = a.first().and_then(|v| v.as_object()) {
        let n = arr.get(js_string!("length"), cx).ok().and_then(|x| js_number(&x)).unwrap_or(0.0) as usize;
        for i in 0..n {
            lut.push(arr.get(u32::try_from(i).unwrap_or(u32::MAX), cx).ok().and_then(|x| js_number(&x)).unwrap_or(0.0));
        }
    }
    let cur = o.get(js_string!("__hist"), cx)?.as_string().map(|s| s.to_std_string_escaped()).unwrap_or_else(|| "{}".to_string());
    let mut cur: serde_json::Value = serde_json::from_str(&cur).unwrap_or(serde_json::json!({}));
    cur["curve"] = serde_json::json!(lut);
    o.create_data_property(js_string!("__hist"), JsValue::from(js_string!(cur.to_string().as_str())), cx)?;
    js_undefined()
}

fn hist_clear(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = this.as_object().ok_or_else(|| native_err("clear on non-object"))?;
    o.create_data_property(js_string!("__hist"), JsValue::from(js_string!("{}")), cx)?;
    js_undefined()
}

/// `Dialog.setSizer(root)`.
fn dialog_set_sizer(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = this.as_object().ok_or_else(|| native_err("setSizer on non-object"))?;
    let root = a.first().cloned().unwrap_or(JsValue::null());
    o.define_property_or_throw(
        js_string!("__root"),
        PropertyDescriptor::builder().value(root).writable(true).enumerable(false).configurable(true),
        cx,
    )?;
    js_undefined()
}

/// `Dialog.ok()` / `Dialog.cancel()` - valid while `execute()` runs.
fn dialog_ok(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let _ = cx;
    let _ = with_host(|h| h.host.call(HostCall::DialogClose { result: 1 }))?;
    js_undefined()
}

fn dialog_cancel(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let _ = cx;
    let _ = with_host(|h| h.host.call(HostCall::DialogClose { result: 0 }))?;
    js_undefined()
}

/// Serialise one widget (or sizer entry) into the dialog-tree JSON.
fn serialize_widget(node: &JsValue, cx: &mut Context) -> JsResult<serde_json::Value> {
    use serde_json::json;
    let Some(o) = node.as_object() else { return Ok(json!(null)) };
    if o.get(js_string!("__spacer"), cx).is_ok_and(|v| v.as_boolean() == Some(true)) {
        return Ok(json!({"k": "stretch", "factor": o.get(js_string!("factor"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(1.0)}));
    }
    if o.get(js_string!("__spacing"), cx).is_ok_and(|v| v.as_boolean() == Some(true)) {
        return Ok(json!({"k": "spacing", "pixels": o.get(js_string!("pixels"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0)}));
    }
    let kind_v = o.get(js_string!("__widget"), cx).unwrap_or(JsValue::null());
    let kind = kind_v.as_string().map(|s| s.to_std_string_escaped()).unwrap_or_default();
    let wid = o.get(js_string!("__wid"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0) as i64;
    WIDGETS.with(|w| {
        w.borrow_mut().insert(wid, o.clone());
    });
    // Property readers (free fns, not closures, so `cx` stays movable).
    fn getn(o: &JsObject, name: &str, cx: &mut Context) -> f64 {
        o.get(js_string!(name), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0)
    }
    fn gets(o: &JsObject, name: &str, cx: &mut Context) -> String {
        o.get(js_string!(name), cx).ok().and_then(|v| v.as_string().map(|s| s.to_std_string_escaped())).unwrap_or_default()
    }
    fn getb(o: &JsObject, name: &str, cx: &mut Context) -> bool {
        o.get(js_string!(name), cx).ok().and_then(|v| v.as_boolean()).unwrap_or(false)
    }
    let j = match kind.as_str() {
        "vsizer" | "hsizer" => {
            let mut children = Vec::new();
            if let Ok(ch_v) = o.get(js_string!("__children"), cx)
                && let Some(ch) = ch_v.as_object()
            {
                let n = ch.get(js_string!("length"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0) as usize;
                for i in 0..n {
                    let entry = ch.get(u32::try_from(i).unwrap_or(u32::MAX), cx)?;
                    if let Some(e) = entry.as_object() {
                        let node_v = e.get(js_string!("node"), cx).unwrap_or(JsValue::null());
                        let stretch = e.get(js_string!("stretch"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0);
                        let mut cw = serialize_widget(&node_v, cx)?;
                        cw["stretch"] = json!(stretch);
                        children.push(cw);
                    }
                }
            }
            json!({"k": kind, "wid": wid, "spacing": getn(&o, "spacing", cx), "margin": getn(&o, "margin", cx), "children": children})
        }
        "label" => json!({"k": "label", "wid": wid, "text": gets(&o, "text", cx), "wordWrap": getb(&o, "wordWrap", cx)}),
        "button" => {
            json!({"k": "button", "wid": wid, "text": gets(&o, "text", cx), "checkable": getb(&o, "checkable", cx), "checked": getb(&o, "checked", cx)})
        }
        "slider" => {
            json!({"k": "slider", "wid": wid, "min": getn(&o, "min", cx), "max": getn(&o, "max", cx), "value": getn(&o, "value", cx), "step": getn(&o, "step", cx)})
        }
        "spinbox" => {
            json!({"k": "spinbox", "wid": wid, "min": getn(&o, "min", cx), "max": getn(&o, "max", cx), "value": getn(&o, "value", cx), "step": getn(&o, "step", cx), "precision": getn(&o, "precision", cx), "suffix": gets(&o, "suffix", cx)})
        }
        "checkbox" => json!({"k": "checkbox", "wid": wid, "text": gets(&o, "text", cx), "checked": getb(&o, "checked", cx)}),
        "combo" => {
            let mut items = Vec::new();
            if let Ok(it) = o.get(js_string!("__items"), cx)
                && let Some(arr) = it.as_object()
            {
                let n = arr.get(js_string!("length"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(0.0) as usize;
                for i in 0..n {
                    items.push(arr.get(u32::try_from(i).unwrap_or(u32::MAX), cx).ok().map(|v| js_to_string(&v)).unwrap_or_default());
                }
            }
            json!({"k": "combo", "wid": wid, "items": items, "selectedIndex": getn(&o, "selectedIndex", cx)})
        }
        "histogram" => {
            let hist = gets(&o, "__hist", cx);
            let hist_v: serde_json::Value = serde_json::from_str(&hist).unwrap_or_else(|_| json!({}));
            json!({"k": "histogram", "wid": wid, "logScale": getb(&o, "logScale", cx), "showGrid": getb(&o, "showGrid", cx), "showCurve": getb(&o, "showCurve", cx), "minHeight": getn(&o, "minHeight", cx), "hist": hist_v})
        }
        _ => json!({"k": "label", "wid": wid, "text": "[widget]"}),
    };
    // The properties every reference control has (`JSUIControl`): sent when the script set them.
    let mut j = j;
    if let Some(m) = j.as_object_mut() {
        for key in ["enabled", "visible"] {
            if let Some(b) = o.get(js_string!(key), cx).ok().and_then(|v| v.as_boolean()) {
                m.insert(key.into(), json!(b));
            }
        }
        for key in ["minWidth", "maxWidth", "maxHeight", "alignment"] {
            if let Some(n) = o.get(js_string!(key), cx).ok().and_then(|v| js_number(&v)) {
                m.insert(key.into(), json!(n));
            }
        }
        if !m.contains_key("minHeight")
            && let Some(n) = o.get(js_string!("minHeight"), cx).ok().and_then(|v| js_number(&v))
        {
            m.insert("minHeight".into(), json!(n));
        }
        if let Some(t) = o.get(js_string!("toolTip"), cx).ok().and_then(|v| v.as_string().map(|s| s.to_std_string_escaped())) {
            m.insert("toolTip".into(), json!(t));
        }
    }
    Ok(j)
}

/// Fire one UI interaction event on the registered JS widget: value applied
/// back onto the object, then the reference signal handler invoked.
fn dispatch_widget_event(id: i64, ty: &str, v: f64, cx: &mut Context) -> JsResult<()> {
    let obj = WIDGETS.with(|w| w.borrow().get(&id).cloned());
    let Some(obj) = obj else { return Ok(()) };
    let (prop, handler) = match ty {
        "clicked" => (None, "onClick"),
        "valueChanged" => {
            let _ = obj.create_data_property(js_string!("value"), JsValue::from(v), cx);
            (Some("value"), "onValueChanged")
        }
        "toggled" => {
            let _ = obj.create_data_property(js_string!("checked"), JsValue::from(v != 0.0), cx);
            (Some("checked"), "onToggled")
        }
        "indexChanged" => {
            let _ = obj.create_data_property(js_string!("selectedIndex"), JsValue::from(v), cx);
            (Some("selectedIndex"), "onIndexChanged")
        }
        "sliderPressed" => (None, "onSliderPressed"),
        "sliderReleased" => (None, "onSliderReleased"),
        _ => (None, ""),
    };
    let _ = prop;
    let cb = obj.get(js_string!(handler), cx)?;
    if let Some(f) = cb.as_object()
        && f.is_callable()
    {
        let recv = JsValue::from(obj.clone());
        match ty {
            "clicked" | "sliderPressed" | "sliderReleased" => f.call(&recv, &[], cx)?,
            _ => f.call(&recv, &[JsValue::from(v)], cx)?,
        };
    }
    Ok(())
}

/// `Dialog.execute()` - the reference's blocking scripted dialog: serialize the tree,
/// hand it to the UI, poll for interaction events and invoke handlers until the
/// window closes; returns 1 (OK) or 0 (cancelled/closed), exactly like the reference.
fn dialog_execute(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = this.as_object().ok_or_else(|| native_err("execute on non-object"))?;
    let root = o.get(js_string!("__root"), cx).unwrap_or(JsValue::null());
    let title = o.get(js_string!("windowTitle"), cx).ok().map(|v| js_to_string(&v)).unwrap_or_else(|| "Script Dialog".into());
    let width = o.get(js_string!("width"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(380.0);
    let height = o.get(js_string!("height"), cx).ok().and_then(|v| js_number(&v)).unwrap_or(240.0);
    let root_j = if root.as_object().is_some() { serialize_widget(&root, cx)? } else { serde_json::json!({"k": "vsizer", "children": []}) };
    let payload = serde_json::json!({"title": title, "width": width, "height": height, "root": root_j}).to_string();
    if let HostReply::Error(e) = with_host(|h| h.host.call(HostCall::DialogRun { json: payload }))? {
        return Err(native_err(&e));
    }
    // Poll until closed (exactly like blocking on the modal Qt dialog, while
    // still servicing JS signal callbacks).
    loop {
        if with_host(|h| h.cancel.load(Ordering::SeqCst))? {
            let _ = with_host(|h| h.host.call(HostCall::DialogClose { result: 0 }));
            return Err(native_err("script canceled"));
        }
        std::thread::sleep(std::time::Duration::from_millis(12));
        let reply = with_host(|h| h.host.call(HostCall::DialogPoll {}))?;
        let json = match reply {
            HostReply::Json(j) => j,
            HostReply::Error(e) => return Err(native_err(&e)),
            _ => continue,
        };
        let v: serde_json::Value = serde_json::from_str(&json).map_err(|_| native_err("dialog protocol"))?;
        let mut handled = false;
        if let Some(events) = v.get("events").and_then(|e| e.as_array()) {
            for e in events {
                let id = e.get("id").and_then(serde_json::Value::as_i64).unwrap_or(0);
                let t = e.get("t").and_then(serde_json::Value::as_str).unwrap_or("");
                let val = e.get("v").and_then(serde_json::Value::as_f64).unwrap_or(0.0);
                dispatch_widget_event(id, t, val, cx)?;
                handled = true;
            }
        }
        if let Some(closed) = v.get("closed").and_then(serde_json::Value::as_i64) {
            return Ok(JsValue::from(closed as f64));
        }
        if handled {
            let root = o.get(js_string!("__root"), cx).unwrap_or(JsValue::null());
            if root.as_object().is_some() {
                let tree = serialize_widget(&root, cx)?;
                let title = o.get(js_string!("windowTitle"), cx).ok().map(|v| js_to_string(&v)).unwrap_or_default();
                let json = serde_json::json!({"title": title, "root": tree}).to_string();
                let _ = with_host(|h| h.host.call(HostCall::DialogUpdate { json }));
            }
        }
    }
}

// =============================================================================
// Scripted-dialog UI side (egui renderer + state)
// =============================================================================

/// UI-side state of one open scripted dialog.
#[derive(Debug, Default)]
pub struct JsDialogState {
    /// Root widget JSON, set by [`HostCall::DialogRun`].
    pub root: Option<serde_json::Value>,
    pub title: String,
    pub width: f32,
    pub height: f32,
    /// Queued events `(widget id, event type, numeric payload)`.
    pub events: Vec<(i64, String, f64)>,
    /// Current interactive values per widget id (sliders/spinboxes/combos/checks).
    pub values: std::collections::HashMap<i64, f64>,
    /// Set when the run ends (1 = ok / 0 = cancel); the next [`HostCall::DialogPoll`]
    /// reports it and the dialog is dropped by the app.
    pub closed: Option<i32>,
}

impl JsDialogState {
    pub fn from_run(json: &str) -> Self {
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or(serde_json::Value::Null);
        let mut st = JsDialogState {
            root: v.get("root").cloned(),
            title: v.get("title").and_then(serde_json::Value::as_str).unwrap_or("Script Dialog").to_string(),
            width: v.get("width").and_then(serde_json::Value::as_f64).unwrap_or(380.0) as f32,
            height: v.get("height").and_then(serde_json::Value::as_f64).unwrap_or(240.0) as f32,
            ..JsDialogState::default()
        };
        seed_widget_values(st.root.as_ref(), &mut st.values);
        st
    }

    /// [`HostCall::DialogUpdate`]: the tree the handlers left; the values the script set win.
    pub fn update(&mut self, json: &str) {
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or(serde_json::Value::Null);
        if let Some(root) = v.get("root") {
            self.root = Some(root.clone());
            seed_widget_values(self.root.as_ref(), &mut self.values);
        }
        if let Some(t) = v.get("title").and_then(serde_json::Value::as_str).filter(|t| !t.is_empty()) {
            self.title = t.to_string();
        }
    }

    /// Poll reply: drain events + closed marker.
    pub fn poll_json(&mut self) -> String {
        let events: Vec<serde_json::Value> =
            self.events.drain(..).map(|(id, t, v)| serde_json::json!({"id": id, "t": t, "v": v})).collect();
        match self.closed {
            Some(r) => serde_json::json!({"events": events, "closed": r}).to_string(),
            None => serde_json::json!({"events": events, "closed": null}).to_string(),
        }
    }
}

fn seed_widget_values(w: Option<&serde_json::Value>, values: &mut std::collections::HashMap<i64, f64>) {
    let Some(w) = w else { return };
    let wid = w.get("wid").and_then(serde_json::Value::as_i64).unwrap_or(0);
    if let Some(v) = w.get("value").and_then(serde_json::Value::as_f64) {
        values.insert(wid, v);
    }
    if let Some(sel) = w.get("selectedIndex").and_then(serde_json::Value::as_i64) {
        values.insert(wid, sel as f64);
    }
    if let Some(b) = w.get("checked").and_then(serde_json::Value::as_bool) {
        values.insert(wid, usize::from(b) as f64);
    }
    if let Some(ch) = w.get("children").and_then(|c| c.as_array()) {
        for ct in ch {
            seed_widget_values(Some(ct), values);
        }
    }
}

/// egui renderer for an open scripted dialog (call once per frame).
pub fn draw_js_dialog(ctx: &egui::Context, d: &mut JsDialogState) {
    let mut open = true;
    let root = d.root.clone();
    let title = d.title.clone();
    let size = [d.width.max(220.0), d.height.max(120.0)];
    egui::Window::new(title).default_size(size).open(&mut open).collapsible(false).show(ctx, |ui| {
        if let Some(r) = &root {
            draw_widget_node(ui, r, &mut d.events, &mut d.values);
        }
    });
    if !open && d.closed.is_none() {
        d.closed = Some(0);
    }
}

fn draw_widget_node(
    ui: &mut egui::Ui,
    w: &serde_json::Value,
    events: &mut Vec<(i64, String, f64)>,
    values: &mut std::collections::HashMap<i64, f64>,
) {
    // `JSUIControl`: a hidden control takes no room, a disabled one is drawn greyed, the size
    // limits and the tool tip apply to whatever the control draws.
    if w.get("visible").and_then(serde_json::Value::as_bool) == Some(false) {
        return;
    }
    let enabled = w.get("enabled").and_then(serde_json::Value::as_bool).unwrap_or(true);
    let tip = w.get("toolTip").and_then(serde_json::Value::as_str).filter(|t| !t.is_empty()).map(str::to_string);
    let num = |k: &str| w.get(k).and_then(serde_json::Value::as_f64).filter(|v| *v > 0.0).map(|v| v as f32);
    let (min_w, max_w, max_h) = (num("minWidth"), num("maxWidth"), num("maxHeight"));
    let r = ui
        .add_enabled_ui(enabled, |ui| {
            ui.scope(|ui| {
                if let Some(x) = min_w {
                    ui.set_min_width(x);
                }
                if let Some(x) = max_w {
                    ui.set_max_width(x);
                }
                if let Some(x) = max_h {
                    ui.set_max_height(x);
                }
                draw_widget_inner(ui, w, events, values);
            })
            .response
        })
        .inner;
    if let Some(t) = tip {
        r.on_hover_text(t);
    }
}

fn draw_widget_inner(
    ui: &mut egui::Ui,
    w: &serde_json::Value,
    events: &mut Vec<(i64, String, f64)>,
    values: &mut std::collections::HashMap<i64, f64>,
) {
    let getn = |key: &str, d: &serde_json::Value, def: f64| d.get(key).and_then(serde_json::Value::as_f64).unwrap_or(def);
    let wid = getn("wid", w, 0.0) as i64;
    let margin = getn("margin", w, 0.0) as f32;
    match w.get("k").and_then(serde_json::Value::as_str).unwrap_or("") {
        "vsizer" => {
            egui::Frame::new().inner_margin(egui::Margin::same(margin.max(0.0).clamp(0.0, 64.0) as i8)).show(ui, |ui| {
                let spacing = getn("spacing", w, 6.0) as f32;
                ui.spacing_mut().item_spacing.y = spacing;
                if let Some(ch) = w.get("children").and_then(|c| c.as_array()) {
                    for ct in ch {
                        draw_widget_node(ui, ct, events, values);
                    }
                }
            });
        }
        "hsizer" => {
            egui::Frame::new().inner_margin(egui::Margin::same(margin.max(0.0).clamp(0.0, 64.0) as i8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let spacing = getn("spacing", w, 6.0) as f32;
                    ui.spacing_mut().item_spacing.x = spacing;
                    if let Some(ch) = w.get("children").and_then(|c| c.as_array()) {
                        for ct in ch {
                            draw_widget_node(ui, ct, events, values);
                        }
                    }
                });
            });
        }
        "stretch" => {
            let f = getn("factor", w, 1.0) as f32;
            ui.add_space(f * 6.0);
        }
        "spacing" => {
            ui.add_space(getn("pixels", w, 4.0) as f32);
        }
        "label" => {
            let text = w.get("text").and_then(serde_json::Value::as_str).unwrap_or_default();
            // The reference labels accept a small HTML subset (<b>, <i>); strip tags for egui.
            let clean = text
                .replace("<b>", "")
                .replace("</b>", "")
                .replace("<i>", "")
                .replace("</i>", "")
                .replace("<br>", "\n")
                .replace("<br/>", "\n");
            let wrap = w.get("wordWrap").and_then(serde_json::Value::as_bool).unwrap_or(false);
            let label = if wrap { egui::Label::new(clean).wrap() } else { egui::Label::new(clean).extend() };
            // Qt::Alignment flags: AlignRight 0x2, AlignHCenter 0x4.
            let align = w.get("alignment").and_then(serde_json::Value::as_f64).unwrap_or(0.0) as i64;
            if align & 0x4 != 0 {
                ui.vertical_centered(|ui| ui.add(label));
            } else if align & 0x2 != 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.add(label));
            } else {
                ui.add(label);
            }
        }
        "button" => {
            let text = w.get("text").and_then(serde_json::Value::as_str).unwrap_or("Button");
            let checkable = w.get("checkable").and_then(serde_json::Value::as_bool).unwrap_or(false);
            if checkable {
                let mut st = values.get(&wid).copied().unwrap_or(0.0) != 0.0;
                if ui.toggle_value(&mut st, text).clicked() {
                    values.insert(wid, usize::from(st) as f64);
                    events.push((wid, "clicked".into(), usize::from(st) as f64));
                }
            } else if ui.button(text).clicked() {
                events.push((wid, "clicked".into(), 1.0));
            }
        }
        "slider" => {
            let (mut v, min, max, step) = (
                values.get(&wid).copied().unwrap_or_else(|| getn("value", w, 0.0)),
                getn("min", w, 0.0),
                getn("max", w, 100.0),
                getn("step", w, 1.0).max(1.0),
            );
            let (r, changed) = crate::widgets::step_slider(ui, &mut v, min..=max, step, true);
            if r.drag_started() {
                events.push((wid, "sliderPressed".into(), v));
            }
            if changed {
                values.insert(wid, v);
                events.push((wid, "valueChanged".into(), v));
            }
            if r.drag_stopped() {
                events.push((wid, "sliderReleased".into(), v));
            }
        }
        "spinbox" => {
            let (mut v, min, max, step, prec, suffix) = (
                values.get(&wid).copied().unwrap_or_else(|| getn("value", w, 0.0)),
                getn("min", w, 0.0),
                getn("max", w, 1.0),
                getn("step", w, 0.01),
                getn("precision", w, 2.0).clamp(0.0, 6.0) as usize,
                w.get("suffix").and_then(serde_json::Value::as_str).unwrap_or(""),
            );
            let r = ui.add(egui::DragValue::new(&mut v).range(min..=max).speed(step).max_decimals(prec).suffix(suffix));
            if r.changed() {
                values.insert(wid, v);
                events.push((wid, "valueChanged".into(), v));
            }
        }
        "checkbox" => {
            let text = w.get("text").and_then(serde_json::Value::as_str).unwrap_or("");
            let mut st = values.get(&wid).copied().unwrap_or(0.0) != 0.0;
            if ui.checkbox(&mut st, text).changed() {
                values.insert(wid, usize::from(st) as f64);
                events.push((wid, "toggled".into(), usize::from(st) as f64));
            }
        }
        "combo" => {
            let items: Vec<String> = w
                .get("items")
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            if items.is_empty() {
                ui.label(crate::l10n::t("(no items)"));
            } else {
                let cur_i = values.get(&wid).copied().unwrap_or_else(|| getn("selectedIndex", w, 0.0)).clamp(0.0, (items.len() - 1) as f64)
                    as usize;
                let label = crate::qt::elide(ui, &items[cur_i], (ui.available_width() - 40.0).max(80.0));
                let mut picked = cur_i;
                egui::ComboBox::from_id_salt(format!("jscombo:{wid}")).selected_text(label).show_ui(ui, |ui| {
                    for (i, it) in items.iter().enumerate() {
                        if crate::qt::menu_item(ui, picked == i, it).clicked() {
                            picked = i;
                        }
                    }
                });
                if picked != cur_i {
                    values.insert(wid, picked as f64);
                    events.push((wid, "indexChanged".into(), picked as f64));
                }
            }
        }
        "histogram" => {
            let minh = getn("minHeight", w, 120.0).max(40.0) as f32;
            let (id, rect) = ui.allocate_space(egui::Vec2::new(ui.available_width(), minh));
            let _ = id;
            draw_histogram_widget(ui, rect, w, events, values);
            let _ = wid;
        }
        _ => {}
    }
}

/// Canvas painter for `JSScriptHistogram` - grid, per-channel polylines (log or
/// linear Y), ghost overlay, transform-curve overlay.
fn draw_histogram_widget(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    w: &serde_json::Value,
    events: &mut Vec<(i64, String, f64)>,
    values: &mut std::collections::HashMap<i64, f64>,
) {
    let _ = events;
    let _ = values;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, egui::Color32::from_gray(0x18));
    let hist = w.get("hist").cloned().unwrap_or(serde_json::json!({}));
    let channels = ["data", "ghost"];
    let colors_data =
        [egui::Color32::from_rgb(0xe3, 0x6a, 0x6a), egui::Color32::from_rgb(0x62, 0xd4, 0x62), egui::Color32::from_rgb(0x5c, 0x8f, 0xff)];
    let log = w.get("logScale").and_then(serde_json::Value::as_bool).unwrap_or(false);
    let show_grid = w.get("showGrid").and_then(serde_json::Value::as_bool).unwrap_or(true);
    let show_curve = w.get("showCurve").and_then(serde_json::Value::as_bool).unwrap_or(true);
    let map_y = |norm01: f64| {
        let y = if log { (1.0 + norm01 * 4.0).ln() / 5.0f64.ln() } else { norm01 };
        rect.bottom() - (y as f32).clamp(0.0, 1.0) * rect.height() * 0.92 - rect.height() * 0.04
    };
    if show_grid {
        for gy in 1..4 {
            let y = rect.top() + rect.height() * (gy as f32 / 4.0);
            painter.line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                egui::Stroke::new(0.5, egui::Color32::from_gray(0x44)),
            );
        }
    }
    let place_rows = |key: &str, colors: &[egui::Color32; 3], thickness: f32| {
        let Some(rows) = hist.get(key).and_then(|d| d.as_array()) else { return };
        let max_of = |flat: &[f64]| flat.iter().copied().fold(0.0f64, |a, b| a.max(b)).max(1.0);
        for (ci, row) in rows.iter().enumerate().take(3) {
            let bins: Vec<f64> = row.as_array().map(|a| a.iter().filter_map(serde_json::Value::as_f64).collect()).unwrap_or_default();
            if bins.len() < 2 {
                continue;
            }
            let peak = max_of(&bins);
            let mut pts = Vec::with_capacity(bins.len());
            for (bi, v) in bins.iter().enumerate() {
                let x = rect.left() + rect.width() * (bi as f32 + 0.5) / bins.len() as f32;
                pts.push(egui::pos2(x, map_y(v / peak)));
            }
            let mono = rows.len() == 1;
            let col = if mono && key == channels[0] { egui::Color32::from_gray(0xcc) } else { colors[ci % 3] };
            painter.add(egui::Shape::line(pts, egui::Stroke::new(thickness, col)));
        }
    };
    // Ghost behind the data.
    place_rows("ghost", &[egui::Color32::from_gray(0x66), egui::Color32::from_gray(0x5a), egui::Color32::from_gray(0x4e)], 1.0);
    place_rows("data", &colors_data, 1.5);
    if show_curve && let Some(curve) = hist.get("curve").and_then(|c| c.as_array()) {
        let pts: Vec<egui::Pos2> = curve
            .iter()
            .filter_map(serde_json::Value::as_f64)
            .enumerate()
            .map(|(i, v)| {
                egui::pos2(
                    rect.left() + rect.width() * (i as f32 + 0.5) / curve.len().max(1) as f32,
                    rect.bottom() - rect.height() * (v as f32).clamp(0.0, 1.0) * 0.92 - rect.height() * 0.04,
                )
            })
            .collect();
        if pts.len() >= 2 {
            painter.add(egui::Shape::line(pts, egui::Stroke::new(1.5, egui::Color32::from_gray(0xee))));
        }
    }
}

/// Register the 10 scripted-UI widget classes (the reference JSUI) as global ctors.
fn register_widgets(ctx: &mut Context) -> SetupResult {
    let reg = |name: &str, ctor: fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>, cx: &mut Context| -> JsResult<()> {
        let f = FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(ctor))
            .name(js_string!(name))
            .length(1)
            .constructor(true)
            .build();
        cx.register_global_property(js_string!(name), f, Attribute::all())?;
        Ok(())
    };
    reg("Dialog", ctor_dialog, ctx)?;
    reg("VerticalSizer", ctor_vsizer, ctx)?;
    reg("HorizontalSizer", ctor_hsizer, ctx)?;
    reg("Label", ctor_label, ctx)?;
    reg("PushButton", ctor_button, ctx)?;
    reg("Slider", ctor_slider, ctx)?;
    reg("SpinBox", ctor_spinbox, ctx)?;
    reg("CheckBox", ctor_checkbox, ctx)?;
    reg("ComboBox", ctor_combobox, ctx)?;
    reg("ScriptHistogram", ctor_histogram, ctx)?;
    Ok(())
}

/// The reference's `JSRuntime` shim: a global `__factory` whose 58 create* methods back
/// all class wrappers (46 process classes + Image + GHT + the 10 UI widgets).
fn register_factory(ctx: &mut Context) -> SetupResult {
    let factory = ObjectInitializer::new(ctx)
        .function(NativeFunction::from_fn_ptr(ctor_image), js_string!("createImage"), 0)
        .function(NativeFunction::from_fn_ptr(ctor_GHS), js_string!("createGHT"), 0)
        .function(NativeFunction::from_fn_ptr(ctor_dialog), js_string!("createDialog"), 0)
        .function(NativeFunction::from_fn_ptr(ctor_vsizer), js_string!("createVerticalSizer"), 0)
        .function(NativeFunction::from_fn_ptr(ctor_hsizer), js_string!("createHorizontalSizer"), 0)
        .function(NativeFunction::from_fn_ptr(ctor_label), js_string!("createLabel"), 1)
        .function(NativeFunction::from_fn_ptr(ctor_button), js_string!("createPushButton"), 1)
        .function(NativeFunction::from_fn_ptr(ctor_slider), js_string!("createSlider"), 0)
        .function(NativeFunction::from_fn_ptr(ctor_spinbox), js_string!("createSpinBox"), 0)
        .function(NativeFunction::from_fn_ptr(ctor_checkbox), js_string!("createCheckBox"), 1)
        .function(NativeFunction::from_fn_ptr(ctor_combobox), js_string!("createComboBox"), 0)
        .function(NativeFunction::from_fn_ptr(ctor_histogram), js_string!("createScriptHistogram"), 0)
        .build();
    for spec in PROCESSES {
        let name = format!("create{}", spec.id);
        let func = FunctionObjectBuilder::new(ctx.realm(), NativeFunction::from_fn_ptr(ctor_fn_for(spec.id)))
            .name(js_string!(name.as_str()))
            .length(0)
            .constructor(true)
            .build();
        factory.create_data_property(js_string!(name.as_str()), JsValue::from(func), ctx)?;
    }
    ctx.register_global_property(js_string!("__factory"), factory, Attribute::all())?;
    Ok(())
}

// =============================================================================
// JS process classes (46 objects with default properties + executeOn)
// =============================================================================

/// Default value parsing: `ty` is the 1-letter `Q_PROPERTY` code
/// (`D`ouble, `I`nt, `B`ool; strings and lists carry their text form).
fn default_value(p: &crate::jsconsole_data::Prop) -> JsValue {
    match p.ty {
        "D" | "I" => JsValue::from(p.dflt.parse::<f64>().unwrap_or(0.0)),
        "B" => JsValue::from(p.dflt == "true"),
        _ => JsValue::from(js_string!(p.dflt)),
    }
}

fn register_process_classes(ctx: &mut Context) -> SetupResult {
    for spec in PROCESSES {
        // `new Curves()` / `Curves()` - the ctor is a named constructor
        // function mirroring the QJSEngine global-object shims in JSRuntime
        // (`function Curves() { return __factory.createCurves(); }`).
        // Every class gets its own explicit fn pointer so the per-class spec
        // lookup is a static constant, like the C++ factory method.
        let ctor = ctor_fn_for(spec.id);
        let f = FunctionObjectBuilder::new(ctx.realm(), NativeFunction::from_fn_ptr(ctor))
            .name(js_string!(spec.id))
            .length(0)
            .constructor(true)
            .build();
        ctx.register_global_property(js_string!(spec.id), f, Attribute::all())?;
    }
    // Public aliases exactly as in JSRuntime: `GHT` is a synonym of `GHS`,
    // and `new Image()` produces an empty image facade (not a process).
    let ght = FunctionObjectBuilder::new(ctx.realm(), NativeFunction::from_fn_ptr(ctor_GHS))
        .name(js_string!("GHT"))
        .length(0)
        .constructor(true)
        .build();
    ctx.register_global_property(js_string!("GHT"), ght, Attribute::all())?;
    let image = FunctionObjectBuilder::new(ctx.realm(), NativeFunction::from_fn_ptr(ctor_image))
        .name(js_string!("Image"))
        .length(0)
        .constructor(true)
        .build();
    ctx.register_global_property(js_string!("Image"), image, Attribute::all())?;
    Ok(())
}

fn find_spec(name: &str) -> JsResult<&'static ProcSpec> {
    PROCESSES.iter().find(|p| p.id == name).ok_or_else(|| native_err("unknown process ctor"))
}

fn build_process(cx: &mut Context, spec: &'static ProcSpec) -> JsResult<JsValue> {
    let obj = ObjectInitializer::new(cx).build();
    obj.define_property_or_throw(
        js_string!("__proc"),
        PropertyDescriptor::builder().value(JsValue::from(js_string!(spec.id))).writable(false).enumerable(false).configurable(false),
        cx,
    )?;
    for p in spec.props {
        obj.create_data_property(js_string!(p.name), default_value(p), cx)?;
    }
    install_process_methods(&obj, cx)?;
    if spec.id == "PixelMath" {
        let refs = ObjectInitializer::new(cx).build();
        let hidden = |v: JsValue| PropertyDescriptor::builder().value(v).writable(false).enumerable(false).configurable(false);
        obj.define_property_or_throw(js_string!(REFERENCES), hidden(refs.into()), cx)?;
        let set = NativeFunction::from_fn_ptr(proc_set_reference).to_js_function(cx.realm());
        obj.define_property_or_throw(js_string!("setReference"), hidden(set.into()), cx)?;
    }
    Ok(JsValue::from(obj))
}

/// One explicit ctor per class, mirroring the 47 named factory shims the C++
/// `JSRuntime` installs on the global object.
macro_rules! process_ctors {
    ($( $fname:ident => $id:literal ),+ $(,)?) => {
        $(
            #[allow(non_snake_case)]
            fn $fname(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
                build_process(cx, find_spec($id)?)
            }
        )+
        fn ctor_fn_for(id: &str) -> fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue> {
            match id {
                $( $id => $fname, )+
                _ => unreachable!("missing ctor for {}", id),
            }
        }
    };
}

process_ctors! {
    ctor_Curves => "Curves",
    ctor_Saturation => "Saturation",
    ctor_SCNR => "SCNR",
    ctor_GHS => "GHS",
    ctor_Stretch => "Stretch",
    ctor_PixelMath => "PixelMath",
    ctor_ArcsinhStretch => "ArcsinhStretch",
    ctor_HistogramStretch => "HistogramStretch",
    ctor_StarStretch => "StarStretch",
    ctor_MagentaCorrection => "MagentaCorrection",
    ctor_TemperatureTint => "TemperatureTint",
    ctor_GraXpert => "GraXpert",
    ctor_StarNet => "StarNet",
    ctor_CosmicClarity => "CosmicClarity",
    ctor_RAR => "RAR",
    ctor_ChannelCombination => "ChannelCombination",
    ctor_PerfectPalette => "PerfectPalette",
    ctor_ABE => "ABE",
    ctor_CBE => "CBE",
    ctor_PCC => "PCC",
    ctor_SPCC => "SPCC",
    ctor_BackgroundNeutralization => "BackgroundNeutralization",
    ctor_SelectiveColor => "SelectiveColor",
    ctor_AberrationInspector => "AberrationInspector",
    ctor_AlignChannels => "AlignChannels",
    ctor_ExtractLuminance => "ExtractLuminance",
    ctor_RecombineLuminance => "RecombineLuminance",
    ctor_StarRecomposition => "StarRecomposition",
    ctor_ImageBlending => "ImageBlending",
    ctor_Debayer => "Debayer",
    ctor_ContinuumSubtraction => "ContinuumSubtraction",
    ctor_NarrowbandNormalization => "NarrowbandNormalization",
    ctor_NBtoRGBStars => "NBtoRGBStars",
    ctor_PlateSolving => "PlateSolving",
    ctor_Binning => "Binning",
    ctor_Upscale => "Upscale",
    ctor_StarAnalysis => "StarAnalysis",
    ctor_WavescaleHDR => "WavescaleHDR",
    ctor_Clahe => "Clahe",
    ctor_StarHaloRemoval => "StarHaloRemoval",
    ctor_Morphology => "Morphology",
    ctor_MultiscaleDecomp => "MultiscaleDecomp",
    ctor_BlinkComparator => "BlinkComparator",
    ctor_WCSMosaic => "WCSMosaic",
    ctor_AstroSpike => "AstroSpike",
    ctor_CropRotate => "CropRotate",
}

/// `new Image()` - the reference creates a detached `JSImage` facade: an empty,
/// worker-owned buffer, usable with `load()`, `setBuffer()`, processes, etc.
fn ctor_image(_t: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let img = astrot_core::Image::new(1, 1, 1).map_err(|e| native_err(&e.to_string()))?;
    let id = detached_insert(img, None, false);
    Ok(make_image(cx, ImageBinding::Detached(id))?.into())
}

fn find_spec_from(this: &JsValue, cx: &mut Context) -> JsResult<&'static ProcSpec> {
    let tag = this.as_object().ok_or_else(|| native_err("process method called on non-object"))?.get(js_string!("__proc"), cx)?;
    let name = tag.as_string().map(|s| s.to_std_string_escaped()).unwrap_or_default();
    PROCESSES.iter().find(|p| p.id == name).ok_or_else(|| native_err("not a process object"))
}

/// The property of a `PixelMath` that keeps its reference images.
const REFERENCES: &str = "__references";

/// `pm.setReference("I1", image)`: an image or a view the expression reads as `I1` (to `I10`).
fn proc_set_reference(this: &JsValue, a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let obj = this.as_object().ok_or_else(|| native_err("setReference called on non-object"))?;
    let name = a.first().map(js_to_string).unwrap_or_default();
    let n = name.trim().to_ascii_uppercase().strip_prefix('I').and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=10).contains(n));
    let n = n.ok_or_else(|| native_err("setReference: the name is one of I1 to I10"))?;
    let image =
        a.get(1).filter(|v| v.is_object()).cloned().ok_or_else(|| native_err("setReference: the second value is an image or a view"))?;
    let refs = obj.get(js_string!(REFERENCES), cx)?;
    let refs = refs.as_object().ok_or_else(|| native_err("setReference: not a PixelMath"))?;
    refs.set(js_string!(format!("I{n}").as_str()), image, true, cx)?;
    js_undefined()
}

/// The images given with `setReference`, each in a file, in the order of their names.
fn reference_files(obj: &JsObject, cx: &mut Context) -> JsResult<Vec<String>> {
    let refs = obj.get(js_string!(REFERENCES), cx)?;
    let Some(refs) = refs.as_object() else { return Ok(Vec::new()) };
    let mut images = Vec::new();
    for n in 1..=10 {
        images.push(refs.get(js_string!(format!("I{n}").as_str()), cx)?);
    }
    let count = images.iter().rposition(JsValue::is_object).map_or(0, |i| i + 1);
    let mut files = Vec::new();
    for (i, image) in images[..count].iter().enumerate() {
        if !image.is_object() {
            return Err(native_err(&format!("PixelMath: I{} has no image (setReference)", i + 1)));
        }
        files.push(image_arg_to_file(image, "", cx)?);
    }
    Ok(files)
}

/// `proc.name()` - Q_INVOKABLE on JSProcessBase.
fn proc_name(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let spec = find_spec_from(this, cx)?;
    Ok(JsValue::from(js_string!(spec.id)))
}

/// `proc.parameters()` - returns a plain object with the current property
/// values (Q_INVOKABLE on JSProcessBase).
fn proc_parameters(this: &JsValue, _a: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let spec = find_spec_from(this, cx)?;
    let out = ObjectInitializer::new(cx).build();
    if let Some(o) = this.as_object() {
        for p in spec.props {
            let v = o.get(js_string!(p.name), cx)?;
            out.create_data_property(js_string!(p.name), v, cx)?;
        }
    }
    Ok(JsValue::from(out))
}

/// `proc.executeOn(target)` - serialise the property sheet into an AstroT
/// engine command line and ship it to the UI thread, mirroring the
/// Q_INVOKABLE on every JS*Process class (which would call
/// `ImageBuffer` directly).
fn proc_execute_on(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    if with_host(|h| h.cancel.load(Ordering::SeqCst))? {
        return Err(native_err("script canceled"));
    }
    let obj = this.as_object().ok_or_else(|| native_err("executeOn called on non-object"))?;
    let view_id = resolve_view_id(args.first(), cx)?;
    let mut line = build_command_line(&obj, cx)?;
    if line.starts_with("rgbcomp ") {
        // The composition is written to a temporary file that opens as a new window.
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let dir = astrot_core::scratch::views();
        std::fs::create_dir_all(&dir).map_err(|e| native_err(&e.to_string()))?;
        let out = dir.join(format!("RGB_Combination_{}.fit", N.fetch_add(1, Ordering::SeqCst)));
        line.push_str(&format!(" \"-out={}\"", out.to_string_lossy()));
    }
    for file in reference_files(&obj, cx)? {
        line.push_str(&format!(" \"-ref={file}\""));
    }
    if view_id >= DETACHED_BASE {
        let text = exec_detached(view_id, |e| e.exec_line(&line))?;
        return Ok(JsValue::from(js_string!(text.as_str())));
    }
    let mut text = match with_host(|h| h.host.call(HostCall::Exec { id: view_id, cmd: line }))? {
        HostReply::Text(t) => t,
        HostReply::Error(e) => return Err(native_err(&e)),
        _ => String::new(),
    };
    // `JSChannelCombinationProcess`: the composition opens as a new window, and a
    // luminance image is recombined into it in HSL at full blend.
    let tag = obj.get(js_string!("__proc"), cx)?.as_string().map(|s| s.to_std_string_escaped()).unwrap_or_default();
    if tag == "ChannelCombination" {
        let file = composed_file(&text).ok_or_else(|| native_err("ChannelCombination: the composition wrote no file"))?;
        let new_id = match with_host(|h| h.host.call(HostCall::Open { path: file }))? {
            HostReply::ViewId(id) if id > 0 => id,
            HostReply::Error(e) => return Err(native_err(&e)),
            _ => return Err(native_err("ChannelCombination: the composition could not be opened")),
        };
        let lum_v = obj.get(js_string!("lum"), cx)?;
        let lum = js_value_to_arg(&lum_v, cx).trim().trim_matches('"').to_string();
        if !lum.trim().is_empty() && lum != "undefined" && lum != "0" {
            let lum = image_arg_to_file(&lum_v, &lum, cx)?;
            let line = format!("recombine_luminance \"{}\" -colorspace=hsl -blend=1", lum.replace('"', ""));
            match with_host(|h| h.host.call(HostCall::Exec { id: new_id, cmd: line }))? {
                HostReply::Text(t) => {
                    text.push('\n');
                    text.push_str(&t);
                }
                HostReply::Error(e) => return Err(native_err(&e)),
                _ => {}
            }
        }
    }
    Ok(JsValue::from(js_string!(text.as_str())))
}

/// Find the view id from a target (view object or image object) or fall back
/// to the active view.
fn resolve_view_id(target: Option<&JsValue>, cx: &mut Context) -> JsResult<i64> {
    // A standalone `new Image()` answers with its own id (from `DETACHED_BASE` up): the
    // callers run the command on that buffer instead of a window.
    let check = |o: &JsObject, cx: &mut Context| -> JsResult<Option<i64>> {
        for key in ["__imgId", "__viewId", "id"] {
            let v = o.get(js_string!(key), cx)?;
            if let Some(n) = js_number(&v) {
                return Ok(Some(n as i64));
            }
        }
        Ok(None)
    };
    let mut id = 0i64;
    if let Some(t) = target {
        if let Some(o) = t.as_object() {
            id = check(&o, cx)?.unwrap_or(0);
            if id == 0
                && let Some(img) = o.get(js_string!("image"), cx)?.as_object()
            {
                id = check(&img, cx)?.unwrap_or(0);
            }
        } else if let Some(n) = js_number(t) {
            id = n as i64;
        }
    }
    if id > 0 { Ok(id) } else { with_host(|h| h.host.active_view()) }
}

/// Serialise the default values of a process class as the CLI line of its command.
/// The console builds the same line from a live object; this mirror lets a test prove that
/// every process of the scripting surface produces arguments its command accepts.
#[cfg(test)]
fn process_default_line(spec: &ProcSpec) -> String {
    let mut parts: Vec<String> = vec![spec.cmd.to_string()];
    let mut positional: Vec<String> = Vec::new();
    let mut channels: Vec<(&str, String)> = Vec::new();
    for p in spec.props {
        if p.dflt.is_empty() {
            continue;
        }
        // A string default is written with its quotes in the table; the console hands the
        // engine the bare value.
        let v = p.dflt.trim_matches('"');
        if v.is_empty() || (p.ty == "q" && v == "0") {
            continue;
        }
        if is_channel_prop(spec.cmd, p.name) {
            channels.push((p.name, v.to_string()));
            continue;
        }
        push_mapped_arg(spec.cmd, p.name, v, &mut parts, &mut positional);
    }
    push_channel_word(spec.cmd, &channels, &mut parts, &mut positional);
    join_line(&parts, &positional)
}

/// The line of every process of the console that runs a command, with its name.
#[cfg(test)]
pub(crate) fn process_default_lines() -> Vec<(&'static str, String)> {
    PROCESSES.iter().filter(|s| !s.cmd.is_empty() && !s.cmd.starts_with('@')).map(|s| (s.id, process_default_line(s))).collect()
}

/// Read the process class tag + its property values and serialise them as a
/// CLI line interpreted by the engine command dispatcher.
fn build_command_line(obj: &JsObject, cx: &mut Context) -> JsResult<String> {
    let tag = obj.get(js_string!("__proc"), cx)?;
    let name = tag.as_string().map(|s| s.to_std_string_escaped()).unwrap_or_default();
    let spec = PROCESSES.iter().find(|p| p.id == name).ok_or_else(|| native_err("executeOn: not a process object"))?;
    if spec.cmd.is_empty() || spec.cmd.starts_with('@') {
        return Err(native_err(&format!("{} is only available as a dialog in AstroT; nothing to run from scripts.", spec.id)));
    }
    let mut parts: Vec<String> = vec![spec.cmd.to_string()];
    let mut positional: Vec<String> = Vec::new();
    let mut channels: Vec<(&str, String)> = Vec::new();
    for p in spec.props {
        let v = obj.get(js_string!(p.name), cx)?;
        let s = js_value_to_arg(&v, cx);
        // A document property is an identifier: zero means "no document chosen".
        if s.is_empty() || (p.ty == "q" && s == "0") {
            continue;
        }
        // A second image (a window, its id or title, a standalone image) reaches the command as
        // a file, the form the commands read.
        let s = if is_image_prop(spec.cmd, p.ty, p.name) { image_arg_to_file(&v, &s, cx)? } else { s };
        if is_channel_prop(spec.cmd, p.name) {
            channels.push((p.name, s));
            continue;
        }
        push_mapped_arg(spec.cmd, p.name, &s, &mut parts, &mut positional);
    }
    push_channel_word(spec.cmd, &channels, &mut parts, &mut positional);
    Ok(join_line(&parts, &positional))
}

/// The properties of a process that name another image: the view-typed ones (`q`) and the
/// channels of ChannelCombination.
fn is_image_prop(cmd: &str, ty: &str, name: &str) -> bool {
    ty == "q" || (cmd == "rgbcomp" && matches!(name, "red" | "green" | "blue" | "lum"))
}

/// One image argument of a process as a file the engine loads: a window (its object, image, id
/// or title, with or without the extension) or a standalone `new Image()` is written to a
/// temporary FITS; any other text is taken as a path, as typed.
fn image_arg_to_file(v: &JsValue, text: &str, cx: &mut Context) -> JsResult<String> {
    let id = if v.is_object() {
        resolve_view_id(Some(v), cx)?
    } else if let Some(n) = js_number(v) {
        n as i64
    } else if let Ok(n) = text.trim().parse::<i64>() {
        n
    } else {
        let views = with_host(|h| h.host.list_views()).unwrap_or_default();
        let t = text.trim();
        let stem = |s: &str| std::path::Path::new(s).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        match views.iter().find(|w| w.title == t).or_else(|| views.iter().find(|w| stem(&w.title) == t || w.title == stem(t))) {
            Some(w) => w.id,
            None => return Ok(text.to_string()),
        }
    };
    let image = if id >= DETACHED_BASE {
        detached_read(id, |d| d.image.clone())?
    } else {
        // No window behind the console (a line checked off-screen): the text as written.
        if with_host(|h| h.host.list_views()).is_err() {
            return Ok(text.to_string());
        }
        match with_host(|h| h.host.call(HostCall::Pixels { id }))? {
            HostReply::Pixels(w, h, c, data, meta) => image_of_reply(w, h, c, data, &meta)?,
            HostReply::Error(e) => return Err(native_err(&e)),
            _ => return Err(native_err(&format!("no open image with id {id}"))),
        }
    };
    let dir = astrot_core::scratch::views();
    std::fs::create_dir_all(&dir).map_err(|e| native_err(&e.to_string()))?;
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let path = dir.join(format!("js-{}-{id}-{}.fit", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
    astrot_io::save(&path, &image, &opts).map_err(|e| native_err(&e.to_string()))?;
    Ok(path.to_string_lossy().to_string())
}

fn flatten_array(o: &JsObject, out: &mut Vec<String>, cx: &mut Context) {
    let Ok(arr) = JsArray::from_object(o.clone()) else { return };
    let n = arr.length(cx).unwrap_or(0);
    for i in 0..n {
        let Ok(v) = arr.get(i, cx) else { continue };
        if let Some(inner) = v.as_object().filter(|x| x.is_array()) {
            let inner = inner.clone();
            flatten_array(&inner, out, cx);
        } else if let Some(x) = js_number(&v) {
            out.push(format!("{x}"));
        } else if let Some(s) = v.as_string() {
            out.push(s.to_std_string_escaped());
        }
    }
}

fn js_value_to_arg(v: &JsValue, cx: &mut Context) -> String {
    // An array (the points of a curve, `[[0, 0], [1, 1]]`) is written as its numbers in a row.
    if let Some(o) = v.as_object()
        && o.is_array()
    {
        let mut out = Vec::new();
        flatten_array(&o, &mut out, cx);
        return out.join(",");
    }
    if let Some(s) = v.as_string() {
        s.to_std_string_escaped()
    } else if let Some(b) = v.as_boolean() {
        b.to_string()
    } else if let Some(n) = js_number(v) {
        if n.fract() == 0.0 && n.abs() < 9e15 { format!("{:.0}", n) } else { format!("{}", n) }
    } else {
        String::new()
    }
}

/// Join the option words and the positional arguments of a command line. The options come
/// first, except for the commands whose parser reads its first positional argument before
/// looking at the options (`resample factor [-interp=]`).
fn join_line(parts: &[String], positional: &[String]) -> String {
    let Some(command) = parts.first() else { return positional.join(" ") };
    let positional_first = matches!(command.as_str(), "resample");
    let mut words: Vec<String> = Vec::with_capacity(parts.len() + positional.len());
    words.push(command.clone());
    if positional_first {
        words.extend(positional.iter().cloned());
    }
    words.extend(parts[1..].iter().cloned());
    if !positional_first {
        words.extend(positional.iter().cloned());
    }
    words.join(" ")
}

/// A process property the dialog keeps as a whole number.
fn whole(val: &str) -> i64 {
    val.parse::<f64>().map(|v| v.round() as i64).unwrap_or(0)
}

/// A percentage: the dialogs show 0..100, the process classes carry 0..1.
fn percent(val: &str) -> String {
    let v = val.parse::<f64>().unwrap_or(0.0);
    let pct = if v <= 1.0 { v * 100.0 } else { v };
    format!("{}", pct.round() as i64)
}

/// Whether the property is one of the channel selections that the commands take as one word.
fn is_channel_prop(cmd: &str, prop: &str) -> bool {
    let lp = prop.to_ascii_lowercase();
    match cmd {
        "ghs" | "mtf" | "curves" => matches!(lp.as_str(), "red" | "green" | "blue"),
        "spcc" => matches!(lp.as_str(), "rungradient" | "gradientmethod"),
        "extract_luminance" => matches!(lp.as_str(), "weightr" | "weightg" | "weightb"),
        "continuum_subtract" => matches!(lp.as_str(), "redfactor" | "greenfactor" | "bluefactor"),
        _ => false,
    }
}

/// Fold the channel selections of a process class into the single word the command expects:
/// a channel mask for `ghs`/`mtf`, the weights of `extract_luminance`, the factors of
/// `continuum_subtract`.
fn push_channel_word(cmd: &str, values: &[(&str, String)], parts: &mut Vec<String>, positional: &mut Vec<String>) {
    let get = |name: &str| values.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone()).unwrap_or_default();
    match cmd {
        "ghs" | "mtf" => {
            let mut word = String::new();
            for (letter, name) in [("r", "red"), ("g", "green"), ("b", "blue")] {
                if get(name) == "true" {
                    word.push_str(letter);
                }
            }
            if !word.is_empty() && word != "rgb" {
                positional.push(word);
            }
        }
        // The reference SPCC: the gradient surface runs only with its switch, of the chosen degree.
        "spcc" => {
            if get("runGradient") == "true" {
                parts.push(format!("-gradient={}", get("gradientMethod").to_ascii_lowercase()));
            }
        }
        // The reference JSCurvesProcess: the channels the curve is applied to (all three by default).
        "curves" => {
            let word: String =
                [("r", "red"), ("g", "green"), ("b", "blue")].iter().filter(|(_, n)| get(n) != "false").map(|(l, _)| *l).collect();
            if !word.is_empty() && word != "rgb" {
                parts.push(format!("-channels={word}"));
            }
        }
        "extract_luminance" => {
            let w: Vec<String> = ["weightr", "weightg", "weightb"].iter().map(|n| get(n)).collect();
            if w.iter().any(|v| v.parse::<f64>().unwrap_or(0.0) != 0.0) {
                parts.push(format!("-weights={},{},{}", w[0], w[1], w[2]));
            }
        }
        "continuum_subtract" => {
            let f: Vec<String> = ["redfactor", "greenfactor", "bluefactor"].iter().map(|n| get(n)).collect();
            if f.iter().any(|v| v.parse::<f64>().unwrap_or(0.0) != 0.0) {
                parts.push(format!("-factors={},{},{}", f[0], f[1], f[2]));
            }
        }
        _ => (),
    }
}

/// Map one JS property to the engine CLI flag (or positional) based on the
/// engine `usage` lines in `astrot-engine` - the same mapping used by the
/// C++ `JSProcesses` classes.
#[allow(clippy::collapsible_match)] // every dialog keeps its own match on the property name
fn push_mapped_arg(cmd: &str, prop: &str, val: &str, parts: &mut Vec<String>, positional: &mut Vec<String>) {
    let lp = prop.to_ascii_lowercase();
    macro_rules! flag {
        ($n:expr) => {
            parts.push(format!("-{}={}", $n, val))
        };
    }
    macro_rules! bflag {
        ($n:expr) => {
            if val == "true" {
                parts.push($n.to_string())
            }
        };
    }
    macro_rules! pos {
        () => {
            positional.push(val.to_string())
        };
    }
    match cmd {
        // ---------- Tone mappings ----------
        "astro_stretch" => match lp.as_str() {
            "targetmedian" => flag!("median"),
            "shadows" => flag!("shadows"),
            "midtones" => flag!("midtones"),
            "highlights" => flag!("highlights"),
            "contrast" => flag!("contrast"),
            "stars" => flag!("stars"),
            "color" => flag!("color"),
            _ => (),
        },
        "asinh" => match lp.as_str() {
            // `asinh [-human] stretch [offset]`: both numbers are positional, in this order.
            "stretchfactor" => pos!(),
            "blackpoint" => pos!(),
            "humanluminance" => {
                if val == "true" {
                    parts.push("-human".into());
                }
            }
            _ => (),
        },
        "ghs" => match prop {
            "D" => flag!("D"),
            "B" => flag!("B"),
            "SP" => flag!("SP"),
            "LP" => flag!("LP"),
            "HP" => flag!("HP"),
            "BP" => flag!("BP"),
            // `ImageBuffer::GHSMode`: generalized hyperbolic, its inverse, linear, arcsinh, its
            // inverse.
            "mode" => parts.push(format!(
                "-mode={}",
                match val {
                    "1" => "invghs",
                    "2" => "linear",
                    "3" => "arcsinh",
                    "4" => "invarcsinh",
                    _ => "ghs",
                }
            )),
            "colorMode" => parts.push(format!(
                "-color={}",
                match val {
                    "0" => "independent",
                    "1" => "human",
                    "2" => "even",
                    "3" => "saturation",
                    _ => "independent",
                }
            )),
            "clipMode" => parts.push(format!(
                "-clipmode={}",
                match val {
                    "0" => "clip",
                    "1" => "rescale",
                    "2" => "rgbblend",
                    "3" => "globalrescale",
                    _ => "clip",
                }
            )),
            // `GHSParams::inverse` and `applyLog` are carried but not read by `applyGHS`.
            "inverse" | "applyLog" => (),
            _ => (),
        },
        "mtf" => match lp.as_str() {
            // `mtf low mid high [channels]`: the three numbers are positional.
            "shadows" => pos!(),
            "midtones" => pos!(),
            "highlights" => pos!(),
            _ => (),
        },
        "scnr" => match lp.as_str() {
            "amount" => flag!("amount"),
            // SCNRDialog: Average Neutral, Maximum Neutral, Minimum Neutral.
            "method" => parts.push(format!(
                "-method={}",
                match val {
                    "0" => "average",
                    "1" => "maximum",
                    "2" => "minimum",
                    _ => "average",
                }
            )),
            _ => (),
        },
        // The reference JSCurvesProcess: the control points in [0, 1], as x,y pairs.
        "curves" => {
            if lp == "points" {
                parts.push(format!("-points={val}"));
            }
        }
        // Catalog Background Extraction on the engine command (the reference kept it to its dialog).
        "cbe" => match lp.as_str() {
            "survey" => flag!("survey"),
            "scale" => flag!("scale"),
            "protectstars" => parts.push(format!("-protect_stars={}", if val == "true" { "on" } else { "off" })),
            "gradientmap" => bflag!("-gradient"),
            _ => (),
        },
        // ---------- Colour ----------
        "saturation" => match lp.as_str() {
            "amount" => flag!("amount"),
            "bgfactor" => flag!("background"),
            "huecenter" => flag!("huecenter"),
            "huewidth" => flag!("huewidth"),
            "huesmooth" => flag!("huesmooth"),
            // `JSSaturationProcess::executeOn` does not read `protect`.
            "protect" => (),
            _ => (),
        },
        "temperature_tint" => match lp.as_str() {
            // TemperatureTintDialog: both values are whole numbers of the spinner range.
            "temperature" => parts.push(format!("-temperature={}", whole(val))),
            "tint" => parts.push(format!("-tint={}", whole(val))),
            _ => (),
        },
        "magenta_correction" => match lp.as_str() {
            "amount" => flag!("amount"),
            "threshold" => flag!("threshold"),
            "withstarmask" => bflag!("-starmask"),
            _ => (),
        },
        "star_stretch" => match lp.as_str() {
            "stretchamount" => flag!("amount"),
            "colorboost" => flag!("boost"),
            "scnr" => bflag!("-scnr"),
            _ => (),
        },
        // ---------- Expression / RGB composition ----------
        "pixel_math" => match lp.as_str() {
            // one word, whatever blanks it has
            "expression" => positional.push(format!("\"{val}\"")),
            "rescale" => bflag!("-rescale"),
            _ => (),
        },
        "rgbcomp" => match lp.as_str() {
            // `rgbcomp red green blue`: the files are positional, in this order.
            "red" => pos!(),
            "green" => pos!(),
            "blue" => pos!(),
            // The luminance is recombined by a second command (`proc_execute_on`).
            "lum" => (),
            _ => (),
        },
        // ---------- Background ----------
        "abe" => match lp.as_str() {
            "degree" => flag!("degree"),
            "samples" => flag!("samples"),
            "down" => flag!("down"),
            "patch" => flag!("patch"),
            "rbf" => parts.push(format!("-rbf={}", u8::from(val == "true"))),
            "smooth" => flag!("smooth"),
            "normalize" => parts.push(format!("-normalize={}", u8::from(val == "true"))),
            _ => (),
        },
        // `JSPCCProcess::executeOn` always neutralises against the mean background and does not
        // read `neutralizeBackground`.
        "pcc" => {}
        "background_neutralization" => match lp.as_str() {
            "left" => flag!("left"),
            "top" => flag!("top"),
            "width" => flag!("width"),
            "height" => flag!("height"),
            _ => (),
        },
        // ---------- Raw / geometry ----------
        "debayer" => match lp.as_str() {
            "pattern" => flag!("pattern"),
            // 0=Bilinear, 1=VNG, 2=AHD, 4=Edge-aware, the start value of the window.
            "method" => {
                // `JSDebayerProcess`: bilinear, VNG, AHD, PPG (PPG is not in the engine: the
                // command reports the method it does not know instead of falling back silently).
                if let Some(name) = ["bilinear", "vng", "ahd", "ppg", "edge"].get(val.parse::<usize>().unwrap_or(0)) {
                    parts.push(format!("-method={name}"));
                }
            }
            _ => (),
        },
        "binning" => match lp.as_str() {
            "factor" => pos!(),
            // `ImageBuffer::bin(factor)`: the method is carried, not read.
            "method" => (),
            _ => (),
        },
        "crop_rotate" => match lp.as_str() {
            "left" => flag!("left"),
            "top" => flag!("top"),
            "width" => flag!("width"),
            "height" => flag!("height"),
            "angle" => flag!("angle"),
            _ => (),
        },
        "resample" => match lp.as_str() {
            // `resample factor [-interp=]`: the factor is positional.
            "factor" => pos!(),
            // UpscaleDialog: Nearest, Bilinear, Bicubic, Lanczos4.
            "method" => parts.push(format!(
                "-interp={}",
                // `ImageBuffer::InterpolationMethod`: Nearest, Linear, Cubic, Lanczos (the engine
                // reads the first two letters, so "bicubic" would be taken for bilinear).
                match val {
                    "0" => "nearest",
                    "1" => "linear",
                    "2" => "cubic",
                    _ => "lanczos4",
                }
            )),
            _ => (),
        },
        "align_channels" => {
            // `JSAlignChannelsProcess::executeOn` registers on stars and reads neither `method`
            // nor `upscale`.
            if lp.as_str() == "referencechannel" {
                flag!("ref");
            }
        }
        "clahe" => match lp.as_str() {
            // `clahe clip_limit tileSize`: both are positional, in this order.
            "cliplimit" => pos!(),
            "gridsize" => pos!(),
            // The dialog shows the opacity as a percentage, the command takes 0..100.
            "opacity" => parts.push(format!("-opacity={}", percent(val))),
            _ => (),
        },
        "morphology" => match lp.as_str() {
            // `JSMorphologyProcess`: erode, dilate, open, close, gradient, top hat, black hat.
            "operation" => parts.push(format!(
                "-op={}",
                match val {
                    "0" => "erode",
                    "1" => "dilate",
                    "2" => "open",
                    "4" => "gradient",
                    "5" => "tophat",
                    "6" => "blackhat",
                    _ => "close",
                }
            )),
            "kernelsize" => flag!("size"),
            "iterations" => flag!("iterations"),
            _ => (),
        },
        // ---------- Calibration ----------
        "spcc" => match lp.as_str() {
            // The sensor and its filter are free-text names from the database; "(None)" is the
            // empty item of the combo and means "not chosen".
            "whiteref" => parts.push(format!("-whiteref=\"{val}\"")),
            "sensor" => {
                if val != "(None)" {
                    parts.push(format!("-oscsensor=\"{val}\""));
                }
            }
            "filter" => {
                if val != "(None)" {
                    parts.push(format!("-oscfilter=\"{val}\""));
                }
            }
            "lpfilter" | "lpfilter1" => {
                if val != "(None)" {
                    parts.push(format!("-osclpf=\"{val}\""));
                }
            }
            // The reference SPCCDialog: the filters of a mono camera, one per channel.
            "rfilter" | "gfilter" | "bfilter" => {
                if val != "(None)" {
                    parts.push(format!("-{lp}=\"{val}\""));
                }
            }
            "bgmethod" => parts.push(format!("-bgmethod={}", val.to_ascii_lowercase())),
            "usefullmatrix" => bflag!("-matrix"),
            _ => (),
        },
        // ---------- AI ----------
        "graxpert" => match lp.as_str() {
            "isdenoise" => bflag!("-denoise"),
            "strength" => flag!("strength"),
            "smoothing" => flag!("smoothing"),
            "aiversion" => parts.push(format!("-ai_version=\"{val}\"")),
            "usegpu" => {
                if val == "false" {
                    parts.push("-cpu".into());
                }
            }
            _ => (),
        },
        "starnet" => match lp.as_str() {
            "stride" => flag!("stride"),
            // A linear frame is stretched first (the default); `-nostretch` when it is not.
            "islinear" => {
                if val == "false" {
                    parts.push("-nostretch".into());
                }
            }
            "generatemask" => bflag!("-mask"),
            "upsample" => flag!("upsample"),
            _ => (),
        },
        "cosmic_clarity" => match lp.as_str() {
            // The modes of the Cosmic Clarity dialog.
            "mode" => parts.push(format!(
                "-mode={}",
                match val {
                    "0" => "sharpen",
                    "1" => "denoise",
                    "2" => "both",
                    "4" => "satellite",
                    "5" => "darkstar",
                    "6" => "correct",
                    _ => "superres",
                }
            )),
            // Sharpen mode: Both, Stellar Only, Non-Stellar Only.
            "sharpenmode" => parts.push(format!(
                "\"-sharpenmode={}\"",
                match val {
                    "0" => "Both",
                    "1" => "Stellar Only",
                    _ => "Non-Stellar Only",
                }
            )),
            "stellaramount" => flag!("stellar"),
            "nonstellaramount" => flag!("nonstellar"),
            "nonstellarpsf" => flag!("psf"),
            "denoiselum" => flag!("luma"),
            "denoisecolor" => flag!("color"),
            "denoisemode" => parts.push(format!("-denoisemode={}", if val == "1" { "luminance" } else { "full" })),
            "separatechannelssharpen" => bflag!("-separate_sharpen"),
            "separatechannelsdenoise" => bflag!("-separate_denoise"),
            "autopsf" => {
                if val == "false" {
                    parts.push("-noautopsf".into());
                }
            }
            "scalefactor" => {
                if val != "1" {
                    parts.push(format!("-scale={val}x"));
                }
            }
            "usegpu" => {
                if val == "false" {
                    parts.push("-cpu".into());
                }
            }
            _ => (),
        },
        "rar" => match lp.as_str() {
            // `RARParams` has no strength: the reference's executeOn does not read it.
            "strength" => (),
            "modelpath" => flag!("model"),
            "patchsize" => flag!("patch"),
            "overlap" => flag!("overlap"),
            "provider" => parts.push(format!(
                "-provider={}",
                match val {
                    "0" => "CPU",
                    "1" => "CUDA",
                    "2" => "DirectML",
                    "4" => "CoreML",
                    "5" => "WebGPU",
                    _ => "Auto",
                }
            )),
            _ => (),
        },
        // ---------- Narrowband ----------
        "nb_normalization" => match lp.as_str() {
            // The process works on the channels of the current image: the command needs -fromimage.
            "scenario" | "palette" => {
                parts.push("-fromimage".into());
                parts.push(format!(
                    "-scenario={}",
                    match val {
                        "0" => "sho",
                        "1" => "hso",
                        "2" => "hos",
                        _ => "hoo",
                    }
                ));
            }
            "mode" => parts.push(format!("-mode={}", if val == "1" { "nonlinear" } else { "linear" })),
            "shadowboost" => flag!("blackpoint"),
            "highlights" => flag!("hlrecover"),
            _ => (),
        },
        "nb_rgb_stars" => match lp.as_str() {
            "hapath" => flag!("ha"),
            "oiiipath" => flag!("oiii"),
            "siipath" => flag!("sii"),
            "ratio" => flag!("ratio"),
            "stretch" => flag!("factor"),
            "saturation" => flag!("saturation"),
            _ => (),
        },
        // ---------- Astrometry ----------
        "platesolve" => match lp.as_str() {
            "rahint" => flag!("ra"),
            "dechint" => flag!("dec"),
            "radius" => flag!("radius"),
            "pixelscale" => {
                if val.parse::<f64>().unwrap_or(0.0) > 0.0 {
                    flag!("pixelscale");
                }
            }
            _ => (),
        },
        // ---------- Utilities ----------
        "astrospike" => match lp.as_str() {
            "quantity" => flag!("quantity"),
            "angle" => flag!("angle"),
            "length" => flag!("length"),
            "spikewidth" => flag!("spike_width"),
            "globalscale" => flag!("global_scale"),
            "intensity" => flag!("intensity"),
            "colorsaturation" => flag!("color_saturation"),
            "hueshift" => flag!("hue_shift"),
            "secondaryintensity" => flag!("secondary_intensity"),
            "secondarylength" => flag!("secondary_length"),
            "secondaryoffset" => flag!("secondary_offset"),
            "enablehalo" => parts.push(format!("-halo={}", if val == "true" { "on" } else { "off" })),
            "halointensity" => flag!("halo_intensity"),
            "haloscale" => flag!("halo_scale"),
            _ => (),
        },
        "continuum_subtract" => {
            // `continuum_subtract continuum_file [-factors=r,g,b]`: the file is positional and
            // the three factors are folded into one word by `push_channel_word`.
            if lp.as_str() == "continuumsource" {
                pos!();
            }
        }
        "star_recomposition" => match lp.as_str() {
            "starlayer" => pos!(),
            "stretch" => flag!("stretch"),
            _ => (),
        },
        "wavescale_hdr" => match lp.as_str() {
            "layers" => flag!("layers"),
            "amount" => flag!("amount"),
            _ => (),
        },
        "star_halo_removal" => match lp.as_str() {
            "radius" => flag!("radius"),
            "strength" => flag!("strength"),
            "threshold" => flag!("threshold"),
            _ => (),
        },
        // `JSStarAnalysisProcess::executeOn` detects on the luminance and does not read `threshold`.
        "star_analysis" => {}
        "multiscale_decomp" => match lp.as_str() {
            "layers" => flag!("layers"),
            "detailamount" => flag!("detail"),
            _ => (),
        },
        "image_blend" => match lp.as_str() {
            "topimage" => pos!(),
            // ImageBlendingDialog: the nine blend modes of the combo, in order.
            "mode" => parts.push(format!(
                "-mode={}",
                match val {
                    "0" => "normal",
                    "1" => "multiply",
                    "2" => "screen",
                    "3" => "overlay",
                    "4" => "add",
                    "5" => "subtract",
                    "6" => "difference",
                    "7" => "softlight",
                    _ => "hardlight",
                }
            )),
            // `JSImageBlendingProcess` carries the opacity as the fraction it is
            // (`m_opacity = 1.0`) and the command takes the same fraction: no rescaling.
            "opacity" => flag!("opacity"),
            "lowrange" => flag!("low"),
            "highrange" => flag!("high"),
            "feather" => flag!("feather"),
            // ImageBlendingDialog: Red, Green, Blue, All/RGB.
            "targetchannel" => parts.push(format!(
                "-channel={}",
                match val {
                    "0" => "red",
                    "1" => "green",
                    "2" => "blue",
                    _ => "all",
                }
            )),
            _ => (),
        },
        "aberration_inspector" => match lp.as_str() {
            "gridsize" => flag!("grid"),
            "cropsize" => flag!("crop"),
            _ => (),
        },
        "blink_comparator" => match lp.as_str() {
            "secondimage" => pos!(),
            "mode" => parts.push(format!(
                "-mode={}",
                match val {
                    "0" => "difference",
                    "1" => "absdiff",
                    _ => "ratio",
                }
            )),
            "gain" => flag!("gain"),
            _ => (),
        },
        "extract_luminance" => {
            // ExtractLuminanceDialog: the eight items of the combo, in order.
            if lp.as_str() == "method" {
                parts.push(format!(
                    "-method={}",
                    match val {
                        "0" => "rec709",
                        "1" => "rec601",
                        "2" => "rec2020",
                        "3" => "average",
                        "4" => "max",
                        "5" => "median",
                        "6" => "snr",
                        _ => "custom",
                    }
                ));
            }
        }
        "recombine_luminance" => match lp.as_str() {
            // `recombine_luminance luminance_file [-colorspace=hsl|hsv|lab] [-blend=1]`.
            "luminancesource" => pos!(),
            "colorspace" => parts.push(format!(
                "-colorspace={}",
                match val {
                    "0" => "hsl",
                    "1" => "hsv",
                    _ => "lab",
                }
            )),
            "blend" => flag!("blend"),
            _ => (),
        },
        "selective_color" => {
            if lp == "invert" {
                bflag!("-invert");
            } else {
                flag!(lp.as_str());
            }
        }
        _ => flag!(lp.as_str()),
    }
}

// The shared process methods (name/parameters/executeOn) are installed on
// every constructed instance by `install_process_methods`, which
// `process_ctor` calls - the C++ reference implements them as Q_INVOKABLEs
// on the process base class, i.e. class-level entries inherited by instances.
fn install_process_methods(obj: &JsObject, cx: &mut Context) -> JsResult<()> {
    for (name, f) in [
        ("name", proc_name as fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>),
        ("parameters", proc_parameters),
        ("executeOn", proc_execute_on),
    ] {
        obj.define_property_or_throw(
            js_string!(name),
            PropertyDescriptor::builder()
                .value(JsValue::from(NativeFunction::from_fn_ptr(f).to_js_function(cx.realm())))
                .writable(false)
                .enumerable(false)
                .configurable(true),
            cx,
        )?;
    }
    Ok(())
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn run_code(code: &str) -> (ScriptState, Vec<(LineKind, String)>) {
        run_code_views(code, Vec::new(), 0)
    }

    fn run_code_views(code: &str, views: Vec<JsViewInfo>, active: i64) -> (ScriptState, Vec<(LineKind, String)>) {
        let (tx, _rx) = mpsc::channel::<HostRequest>();
        let host = JsHost {
            tx,
            views: Arc::new(std::sync::Mutex::new(views)),
            active: Arc::new(std::sync::Mutex::new(active)),
            cancel: Arc::default(),
        };
        let out = Arc::new(std::sync::Mutex::new(Vec::<(LineKind, String)>::new()));
        let o2 = Arc::clone(&out);
        let push: LogFn = Arc::new(move |k, t| {
            o2.lock().unwrap().push((k, t));
        });
        let st = eval_script(code, host, Arc::new(AtomicBool::new(false)), push);
        let v = out.lock().unwrap().clone();
        (st, v)
    }

    #[test]
    fn console_log_and_alias() {
        let (st, out) = run_code("Console.log('hello'); console.log('world');");
        assert!(matches!(st, ScriptState::Completed), "{:?}", out);
        assert!(out.iter().any(|(k, t)| matches!(k, LineKind::Std) && t == "hello"));
        assert!(out.iter().any(|(k, t)| matches!(k, LineKind::Std) && t == "world"));
    }

    #[test]
    fn console_levels() {
        let (_st, out) = run_code("console.warn('w'); console.info('i'); console.error('e');");
        assert!(out.iter().any(|(k, t)| matches!(k, LineKind::Warn) && t.contains("[WARN] w")));
        assert!(out.iter().any(|(k, t)| matches!(k, LineKind::Info) && t.contains("[INFO] i")));
        assert!(out.iter().any(|(k, t)| matches!(k, LineKind::Err) && t == "e"));
    }

    #[test]
    fn throw_reports_error_and_fails() {
        let (st, out) = run_code("throw new Error('boom 42');");
        assert!(matches!(st, ScriptState::Failed), "{:?}", out);
        assert!(out.iter().any(|(k, t)| matches!(k, LineKind::Err) && t.contains("boom 42")));
    }

    #[test]
    fn pixel_math_reads_its_reference_images() {
        let (st, out) = run_code(
            "function flat(v) { var i = new Image(); i.setBuffer(2, 2, 1, [v, v, v, v]); return i; }\n\
             var t = flat(0.5), p = new PixelMath();\n\
             p.setReference('I1', flat(0.25)); p.setReference('I2', flat(0.5)); p.expression = 'I1 * I2';\n\
             p.executeOn(t); Console.log('v ' + t.getPixel(1, 1, 0));\n\
             var q = new PixelMath(); q.setReference('I2', t); q.expression = 'I2';\n\
             try { q.executeOn(t); } catch (e) { Console.log('gap'); }\n\
             try { q.setReference('X', t); } catch (e) { Console.log('name'); }",
        );
        assert!(matches!(st, ScriptState::Completed), "{out:?}");
        for line in ["v 0.125", "gap", "name"] {
            assert!(out.iter().any(|(_, t)| t == line), "{line}: {out:?}");
        }
    }

    #[test]
    fn syntax_error_fails() {
        let (st, out) = run_code("var x = ;");
        assert!(matches!(st, ScriptState::Failed));
        assert!(out.iter().any(|(k, _)| matches!(k, LineKind::Err)));
    }

    #[test]
    fn app_metadata() {
        let (_st, out) = run_code("Console.log(App.appName()); Console.log(App.version());");
        assert!(out.iter().any(|(_, t)| t == "AstroT"));
        assert!(out.iter().any(|(_, t)| t == env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn active_window_null_with_no_views() {
        let (_st, out) = run_code("var v = App.activeWindow(); Console.log(v === null ? 'no-win' : 'win');");
        assert!(out.iter().any(|(_, t)| t == "no-win"), "{:?}", out);
    }

    #[test]
    fn app_sleep_and_undo_redo_exist() {
        // Bound members exist without a live host (sleep(0) is a no-op).
        let (st, out) = run_code(
            "Console.log(typeof App.sleep + ',' + typeof App.undo + ',' + typeof App.redo); sleep(0); App.sleep(0); Console.log('after-sleep');",
        );
        assert!(matches!(st, ScriptState::Completed), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "function,function,function"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "after-sleep"), "{:?}", out);
    }

    #[test]
    fn detached_image_is_invalid_until_filled() {
        // `new Image()`: empty buffer, isValid false, geometry zero-ish.
        let (_st, out) = run_code(
            "var i = new Image(); Console.log(i.isValid + ' ' + typeof i.getPixel + ' ' + typeof i.setBuffer + ' ' + typeof i.pushUndo + ' ' + typeof i.refresh + ' ' + typeof i.clone);",
        );
        assert!(out.iter().any(|(_, t)| t == "false function function function function function"), "{:?}", out);
    }

    #[test]
    fn detached_image_buffer_roundtrip_and_stats() {
        // setBuffer a 2x2 mono buffer, read back pixels, medians and statistics.
        let (_st, out) = run_code(
            r#"var i = new Image();
i.setBuffer(2, 2, 1, [0.1, 0.2, 0.3, 0.4]);
Console.log('v=' + i.isValid + ' wh=' + i.width + 'x' + i.height + ' c=' + i.channels);
Console.log('px=' + i.getPixel(0, 0, 0).toFixed(3) + ' ' + i.getPixel(1, 0, 0).toFixed(3) + ' ' + i.getPixel(0, 1, 0).toFixed(3));
i.setPixel(0, 0, 0, 0.4);
Console.log('after=' + i.getPixel(0, 0, 0).toFixed(3));
var m = i.medians();
Console.log('med=' + m.length + ':' + m[0].toFixed(3));
var s = i.getStatistics();
Console.log('stats=' + s.min[0].toFixed(3) + ',' + s.max[0].toFixed(3) + ',' + s.mean[0].toFixed(3));
var h = i.computeHistogram(4);
Console.log('hist=' + h.length + 'x' + h[0].length + ':' + h[0].join('-'));"#,
        );
        assert!(out.iter().any(|(_, t)| t == "v=true wh=2x2 c=1"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "px=0.100 0.200 0.300"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "after=0.400"), "{:?}", out);
        // Median of [0.4,0.2,0.3,0.4]: sorted [0.2,0.3,0.4,0.4] -> (0.3+0.4)/2=0.35
        assert!(out.iter().any(|(_, t)| t == "med=1:0.350"), "{:?}", out);
        // min=0.2, max=0.4, mean=(0.4+0.2+0.3+0.4)/4=0.325
        assert!(out.iter().any(|(_, t)| t == "stats=0.200,0.400,0.325"), "{:?}", out);
        // Histogram of [0.4,0.2,0.3,0.4] over [0,1] 4 bins: values land in
        // bins 0.133..0.267(1), 0.267..0.4(2), 0.4..0.533(1) approximately.
        assert!(out.iter().any(|(_, t)| t.starts_with("hist=1x4")), "{:?}", out);
    }

    #[test]
    fn detached_image_clone_is_a_deep_copy() {
        let (_st, out) = run_code(
            r#"var i = new Image();
i.setBuffer(1, 2, 1, [0.25, 0.75]);
var j = i.clone();
j.setPixel(0, 0, 0, 0.5);
Console.log('i=' + i.getPixel(0, 0, 0) + ' j=' + j.getPixel(0, 0, 0) + ' same=' + (i === j));"#,
        );
        assert!(out.iter().any(|(_, t)| t == "i=0.25 j=0.5 same=false"), "{:?}", out);
    }

    #[test]
    fn detached_image_get_header_value_empty_without_cards() {
        let (_st, out) = run_code(
            "var i = new Image(); Console.log('h=' + (i.getHeaderValue('OBJECT') || 'EMPTY')); Console.log(i.objectName || 'NONAME'); Console.log(i.filePath === '' ? 'NOPATH' : i.filePath);",
        );
        assert!(out.iter().any(|(_, t)| t == "h=EMPTY"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "NONAME"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "NOPATH"), "{:?}", out);
    }

    #[test]
    fn widget_classes_registered_with_tstar_defaults() {
        let (st, out) = run_code(
            r#"var d = new Dialog();
Console.log('dlg=' + d.windowTitle + ',' + d.width + 'x' + d.height + ',' + typeof d.execute + ',' + typeof d.setSizer + ',' + typeof d.ok + ',' + typeof d.cancel);
var lbl = new Label('Hello <b>World</b>');
Console.log('lbl=' + lbl.text + ',' + lbl.wordWrap + ',' + lbl.alignment);
var bt = new PushButton('Apply');
Console.log('btn=' + bt.text + ',' + bt.checkable + ',' + bt.checked + ',' + (bt.onClick === null));
var sl = new Slider();
Console.log('sl=' + sl.min + '/' + sl.max + '/' + sl.value + '/' + sl.step);
var sp = new SpinBox();
Console.log('sp=' + sp.min + '/' + sp.max + '/' + sp.step + '/' + sp.precision + ' suffix="' + sp.suffix + '"');
var cb = new CheckBox('Link');
Console.log('cb=' + cb.text + ',' + cb.checked + ',' + (cb.onToggled === null));
var hist = new ScriptHistogram();
Console.log('hist=' + hist.logScale + ',' + hist.showGrid + ',' + hist.showCurve + ',' + hist.minHeight);"#,
        );
        assert!(matches!(st, ScriptState::Completed), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "dlg=Script Dialog,380x240,function,function,function,function"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "lbl=Hello <b>World</b>,false,33"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "btn=Apply,false,false,true"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "sl=0/100/0/1"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "sp=0/1/0.01/2 suffix=\"\""), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "cb=Link,false,true"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "hist=false,true,true,120"), "{:?}", out);
    }

    #[test]
    fn combobox_add_clear_items_work() {
        let (_st, out) = run_code(
            r#"var cb = new ComboBox();
cb.addItem('Linear');
cb.addItem('Log');
Console.log('a=' + cb.items.length + ',' + cb.selectedIndex + ',' + cb.currentText);
cb.onIndexChanged = function(i) { Console.log('Changed:' + i); };
cb.clearItems();
Console.log('b=' + cb.items.length + ',' + cb.selectedIndex + ',' + (cb.currentText === '' ? 'EMPTY' : cb.currentText));"#,
        );
        assert!(out.iter().any(|(_, t)| t == "a=2,0,Linear"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "b=0,0,EMPTY"), "{:?}", out);
    }

    #[test]
    fn sizers_collect_children() {
        let (_st, out) = run_code(
            r#"var vs = new VerticalSizer();
var hs = new HorizontalSizer();
hs.add(new Label('Name:'), 0);
hs.addStretch();
hs.addStretch(2);
vs.add(hs, 0);
vs.addSpacing(8);
var b = new PushButton('OK');
vs.add(b, 1);
b.onClick = function() { Console.log('clicked'); };
Console.log('ok children');"#,
        );
        assert!(out.iter().any(|(_, t)| t == "ok children"), "{:?}", out);
    }

    #[test]
    fn factory_shim_exposes_create_methods() {
        let (st, out) = run_code(
            "Console.log(typeof __factory.createCurves + ',' + typeof __factory.createImage + ',' + typeof __factory.createGHT + ',' + typeof __factory.createDialog + ',' + typeof __factory.createComboBox + ',' + typeof __factory.createScriptHistogram); var c = __factory.createCurves(); Console.log(typeof c.executeOn);",
        );
        assert!(matches!(st, ScriptState::Completed), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "function,function,function,function,function,function"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "function"), "{:?}", out);
    }

    #[test]
    fn view_exposes_file_path_and_preview_lut_members() {
        let v = vec![JsViewInfo {
            id: 42,
            title: "M104".into(),
            width: 2000,
            height: 1500,
            channels: 3,
            file_path: "/img/m104.fit".into(),
            object_name: "M104 Gal".into(),
        }];
        let (_st, out) = run_code_views(
            "var v = App.activeWindow(); Console.log(v.filePath + '|' + typeof v.pushUndo + '|' + typeof v.setPreviewLUT + '|' + typeof v.clearPreviewLUT); Console.log(v.image.objectName + '|' + v.image.channels + '|' + v.image.isValid);",
            v,
            42,
        );
        assert!(out.iter().any(|(_, t)| t == "/img/m104.fit|function|function|function"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "M104 Gal|3|true"), "{:?}", out);
    }

    /// The API Reference and the guide list what the scripts really have: every member of every
    /// object, and none that does not exist.
    #[test]
    fn the_reference_lists_the_members_the_scripts_have() {
        let view =
            JsViewInfo { id: 7, title: "a".into(), width: 4, height: 3, channels: 3, file_path: "a.fit".into(), object_name: "a".into() };
        let objects = [
            ("Console", "Console"),
            ("App", "App"),
            ("View", "App.activeWindow()"),
            ("Image", "App.activeWindow().image"),
            ("Tool / Tools", "Tools"),
            ("Dialog", "new Dialog()"),
            ("VerticalSizer / HorizontalSizer", "new VerticalSizer()"),
            ("Label", "new Label('a')"),
            ("PushButton", "new PushButton('a')"),
            ("Slider", "new Slider()"),
            ("SpinBox", "new SpinBox()"),
            ("CheckBox", "new CheckBox('a')"),
            ("ComboBox", "new ComboBox()"),
            ("ScriptHistogram", "new ScriptHistogram()"),
        ];
        let words = |t: &str| -> Vec<String> {
            t.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).map(str::to_string).collect()
        };
        let common = crate::jsconsole_data::API_ENTRIES.iter().find(|e| e.name.starts_with("Widgets")).unwrap();
        let shared: Vec<String> = common.props.iter().chain(common.methods).flat_map(|p| words(p.0)).collect();
        let guide = words(include_str!("../../../docs/scripting.md"));
        let mut wrong = Vec::new();
        for (name, made) in objects {
            let code = format!(
                "var o = {made}; var n = {{}}; for (var p = o; p && p !== Object.prototype; p = Object.getPrototypeOf(p)) \
                 Object.getOwnPropertyNames(p).forEach(function (k) {{ if (k !== 'constructor') n[k] = 1; }}); \
                 Console.log('members ' + Object.keys(n).join(' '));"
            );
            let (_st, out) = run_code_views(&code, vec![view.clone()], 7);
            let line = out.iter().find_map(|(_, t)| t.strip_prefix("members ")).unwrap_or_else(|| panic!("{name}: {out:?}"));
            let has: Vec<&str> = line.split(' ').filter(|k| !k.starts_with('_')).collect();
            let e = crate::jsconsole_data::API_ENTRIES.iter().find(|e| e.name == name).unwrap();
            let methods: Vec<&str> = e.methods.iter().map(|m| m.0).filter(|m| !m.starts_with("tool.") && !m.starts_with("new ")).collect();
            let told: Vec<String> = e
                .props
                .iter()
                .map(|p| p.0.to_string())
                .chain(methods.iter().map(|m| m.split('(').next().unwrap_or_default().trim_start_matches("Tools.").to_string()))
                .collect();
            for k in &has {
                // the controls take their values with setX too, which the guide says once for all
                let setter = k.strip_prefix("set").is_some_and(|r| r.starts_with(char::is_uppercase) && !told.iter().any(|t| t == k));
                let widget = name != "App" && name != "View" && name != "Image";
                if !told.iter().any(|t| t == k) && !shared.iter().any(|t| t == k) && !(setter && widget) {
                    wrong.push(format!("{name}.{k} is not in the reference"));
                }
                if !widget && !guide.iter().any(|w| w == k) {
                    wrong.push(format!("{name}.{k} is not in docs/scripting.md"));
                }
            }
            let kinds: Vec<String> = e.props.iter().map(|p| format!("typeof o.{} === 'function' ? '{}' : ''", p.0, p.0)).collect();
            let (_st, out) = run_code_views(
                &format!("var o = {made}; Console.log('functions ' + [{}].join(' ').trim());", kinds.join(", ")),
                vec![view.clone()],
                7,
            );
            let functions = out.iter().find_map(|(_, t)| t.strip_prefix("functions")).unwrap_or_default().trim();
            if !functions.is_empty() {
                wrong.push(format!("{name}: {functions} is a function, not a property"));
            }
            wrong.extend(told.iter().filter(|t| !has.contains(&t.as_str())).map(|t| format!("{name}.{t} does not exist")));
        }
        let classes = crate::jsconsole_data::PROCESSES.len();
        if !include_str!("../../../docs/scripting.md").contains(&format!("a set of {classes} classes")) {
            wrong.push(format!("docs/scripting.md does not say {classes} classes"));
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn windows_empty_and_filled() {
        let (_st, out) = run_code("Console.log('n=' + App.windows().length);");
        assert!(out.iter().any(|(_, t)| t == "n=0"), "{:?}", out);
        let v = vec![
            JsViewInfo {
                id: 7,
                title: "M31".into(),
                width: 4000,
                height: 3000,
                channels: 3,
                file_path: "/data/m31.fit".into(),
                object_name: "M31".into(),
            },
            JsViewInfo {
                id: 3,
                title: "Orion".into(),
                width: 1000,
                height: 1000,
                channels: 1,
                file_path: "".into(),
                object_name: "".into(),
            },
        ];
        let (_st, out) = run_code_views(
            "var w = App.windows(); Console.log('n=' + w.length + ' ' + w[0].title + ' ' + w[1].title + ' i0=' + w[0].image.width);",
            v,
            7,
        );
        assert!(out.iter().any(|(_, t)| t == "n=2 Orion M31 i0=1000"), "{:?}", out);
    }

    #[test]
    fn active_window_returns_object() {
        let v = vec![JsViewInfo {
            id: 42,
            title: "M104".into(),
            width: 2000,
            height: 1500,
            channels: 3,
            file_path: "/img/m104.fit".into(),
            object_name: "M104 Gal".into(),
        }];
        let (_st, out) = run_code_views(
            "var v = App.activeWindow(); Console.log(v.title + ' ' + v.width + 'x' + v.height + ' img=' + v.image.width);",
            v,
            42,
        );
        assert!(out.iter().any(|(_, t)| t == "M104 2000x1500 img=2000"), "{:?}", out);
    }

    #[test]
    fn process_constructs_with_defaults_ghs() {
        let (_st, out) = run_code("var p = new GHS(); Console.log([p.D,p.B,p.SP,p.LP,p.HP,p.BP].join(':'));");
        assert!(out.iter().any(|(_, t)| t == "0:0:0:0:1:0"), "GHS defaults: {:?}", out);
    }

    #[test]
    fn process_scnr_defaults() {
        let (_st, out) = run_code("var p = new SCNR(); Console.log(p.amount + ',' + p.method);");
        assert!(out.iter().any(|(_, t)| t == "1,0"), "SCNR defaults: {:?}", out);
    }

    #[test]
    fn process_name_and_parameters() {
        let (_st, out) = run_code(
            "var p = new Saturation(); p.amount = 2.5; \
             Console.log(p.name()); \
             var q = p.parameters(); Console.log(q.amount + ',' + q.protect);",
        );
        assert!(out.iter().any(|(_, t)| t == "Saturation"), "{:?}", out);
        assert!(out.iter().any(|(_, t)| t == "2.5,false"), "parameters(): {:?}", out);
    }

    #[test]
    fn every_process_default_line_parses() {
        let e = astrot_engine::Engine::new();
        let mut errors = Vec::new();
        for spec in PROCESSES {
            if spec.cmd.is_empty() || spec.cmd.starts_with('@') {
                continue;
            }
            let line = process_default_line(spec);
            let Err(err) = e.check_line(&line) else { continue };
            // A process whose defaults are empty asks the caller for a file or an expression:
            // the command answers with its usage line, which proves the name and the options.
            let text = err.to_string();
            if text.contains("usage:") || text.contains("required") {
                continue;
            }
            errors.push(format!("{}: `{line}` -> {text}", spec.id));
        }
        assert!(errors.is_empty(), "process lines the engine rejects:\n{}", errors.join("\n"));
    }

    #[test]
    fn all_process_classes_constructible() {
        for spec in PROCESSES {
            let code =
                format!("try {{ var p = new {}(); Console.log('OK ' + p.name()); }} catch(e) {{ console.error('FAIL ' + e); }}", spec.id);
            let (_st, out) = run_code(&code);
            assert!(out.iter().any(|(_, t)| t == &format!("OK {}", spec.id)), "process {} failed: {:?}", spec.id, out);
        }
    }

    /// `ImageBlending.opacity` is the fraction of `JSImageBlendingProcess` (`m_opacity = 1.0`) and
    /// the command reads the same fraction: the console must not turn it into a percentage.
    #[test]
    fn image_blending_opacity_stays_a_fraction() {
        let mut parts = Vec::new();
        let mut positional = Vec::new();
        push_mapped_arg("image_blend", "opacity", "0.5", &mut parts, &mut positional);
        assert_eq!(parts, vec!["-opacity=0.5".to_string()], "half opacity is sent as 0.5, not 50");
        parts.clear();
        push_mapped_arg("image_blend", "opacity", "1.0", &mut parts, &mut positional);
        assert_eq!(parts, vec!["-opacity=1.0".to_string()], "the default of the process class stays full");
        // The CLAHE dialog, on the other hand, carries the percentage the command takes.
        parts.clear();
        push_mapped_arg("clahe", "opacity", "0.5", &mut parts, &mut positional);
        assert_eq!(parts, vec!["-opacity=50".to_string()]);
    }

    #[test]
    fn execute_on_ui_only_process_errors_cleanly() {
        let (_st, out) = run_code("var p = new WCSMosaic(); p.executeOn(App.activeWindow());");
        assert!(out.iter().any(|(k, t)| matches!(k, LineKind::Err) && t.contains("dialog")), "{:?}", out);
    }

    #[test]
    fn arithmetic_and_loops() {
        let (_st, out) = run_code("var s = 0; for (var i = 0; i < 10; i++) s += i; Console.log('sum=' + s);");
        assert!(out.iter().any(|(_, t)| t == "sum=45"), "{:?}", out);
    }

    #[test]
    fn fn_scope_and_closures() {
        let (_st, out) = run_code("function mk(n){ return () => n * 2; } var f2 = mk(21); Console.log('v=' + f2());");
        assert!(out.iter().any(|(_, t)| t == "v=42"), "{:?}", out);
    }
}

// ---------------------------------------------------------------------------
// JS syntax highlighting for the editor (port of `JSSyntaxHighlighter.cpp`'s
// rule set: keywords purple/bold, literals blue, the reference globals blue/bold,
// identifiers-before-`(` yellow, numbers light green, strings orange,
// comments green/italic).
// ---------------------------------------------------------------------------

const KW_COLOR: egui::Color32 = egui::Color32::from_rgb(0xc5, 0x86, 0xc0);
const LIT_COLOR: egui::Color32 = crate::theme::PALETTE.text_blue;
const TS_COLOR: egui::Color32 = crate::theme::PALETTE.text_blue;
const CALL_COLOR: egui::Color32 = egui::Color32::from_rgb(0xdc, 0xdc, 0xaa);
const NUM_COLOR: egui::Color32 = egui::Color32::from_rgb(0xb5, 0xce, 0xa8);
const STR_COLOR: egui::Color32 = egui::Color32::from_rgb(0xce, 0x91, 0x78);
const CMT_COLOR: egui::Color32 = egui::Color32::from_rgb(0x6a, 0x99, 0x55);
const PLAIN_COLOR: egui::Color32 = egui::Color32::from_rgb(0xd4, 0xd4, 0xd4);

const JS_KEYWORDS: &[&str] = &[
    "var",
    "let",
    "const",
    "function",
    "return",
    "if",
    "else",
    "for",
    "while",
    "do",
    "switch",
    "case",
    "break",
    "continue",
    "new",
    "this",
    "typeof",
    "instanceof",
    "in",
    "of",
    "try",
    "catch",
    "finally",
    "throw",
    "delete",
    "void",
    "with",
    "yield",
    "class",
    "extends",
    "super",
    "import",
    "export",
    "default",
    "async",
    "await",
];
const JS_LITERALS: &[&str] = &["true", "false", "null", "undefined", "NaN", "Infinity"];
const TS_GLOBALS: &[&str] = &[
    "App",
    "Console",
    "console",
    "Curves",
    "Saturation",
    "SCNR",
    "GHS",
    "Stretch",
    "Image",
    "Dialog",
    "Window",
    "Slider",
    "SpinBox",
    "CheckBox",
    "ComboBox",
    "Label",
    "PushButton",
    "VerticalSizer",
    "HorizontalSizer",
    "ScriptHistogram",
];

/// Build an egui layout job for a block of JavaScript source with the
/// `JSSyntaxHighlighter` colors applied.
pub fn js_highlight_job(text: &str, font_height: f32) -> egui::text::LayoutJob {
    let font_id = egui::FontId::monospace(font_height.max(10.0));
    let mut job = egui::text::LayoutJob::default();
    // Plain `(color, italics)` styled segment queue.
    let mut sections: Vec<(egui::Color32, bool, String)> = Vec::new();
    let mut in_ml_comment = false;
    for line in text.split_inclusive('\n') {
        let b = line.as_bytes();
        let mut i = 0usize;
        #[allow(unused_assignments)]
        let mut seg = 0usize; // start of the pending styled segment
        // The pending segment style inherits the comment state only across a
        // multi-line comment block (Qt `previousBlockState() == 1`).
        #[allow(unused_assignments)]
        let mut cur: (egui::Color32, bool) = if in_ml_comment { (CMT_COLOR, true) } else { (PLAIN_COLOR, false) };
        macro_rules! flush {
            ($to:expr) => {{
                #[allow(unused_assignments)]
                if $to > seg {
                    let chunk = &line[seg..$to];
                    if !chunk.is_empty() {
                        sections.push((cur.0, cur.1, chunk.to_string()));
                    }
                    seg = $to;
                }
            }};
        }
        while i < b.len() {
            if in_ml_comment {
                if b[i..].starts_with(b"*/") {
                    i += 2;
                    flush!(i);
                    in_ml_comment = false;
                    cur = (PLAIN_COLOR, false);
                } else {
                    i += 1;
                }
                continue;
            }
            if b[i..].starts_with(b"/*") {
                flush!(i);
                cur = (CMT_COLOR, true);
                in_ml_comment = true;
                i += 2;
                continue;
            }
            if b[i..].starts_with(b"//") {
                flush!(i);
                cur = (CMT_COLOR, true);
                i = b.len();
                continue;
            }
            let c = b[i];
            if c == b'"' || c == b'\'' || c == b'`' {
                let q = c;
                let mut j = i + 1;
                while j < b.len() && b[j] != q && b[j] != b'\n' {
                    j += 1;
                }
                if j < b.len() && b[j] == q {
                    j += 1;
                }
                flush!(i);
                cur = (STR_COLOR, false);
                flush!(j);
                cur = (PLAIN_COLOR, false);
                i = j;
                continue;
            }
            if c.is_ascii_digit() {
                let mut j = i;
                while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.' || b[j] == b'_') {
                    j += 1;
                }
                if j < b.len() && (b[j] == b'e' || b[j] == b'E') {
                    let mut k = j + 1;
                    if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
                        k += 1;
                    }
                    while k < b.len() && b[k].is_ascii_digit() {
                        k += 1;
                    }
                    if k > j + 1 {
                        j = k;
                    }
                }
                flush!(i);
                cur = (NUM_COLOR, false);
                flush!(j);
                cur = (PLAIN_COLOR, false);
                i = j;
                continue;
            }
            if c.is_ascii_alphabetic() || c == b'_' {
                let mut j = i;
                while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                    j += 1;
                }
                let word = &line[i..j];
                let mut k = j;
                while k < b.len() && (b[k] == b' ' || b[k] == b'\t') {
                    k += 1;
                }
                let is_call = k < b.len() && b[k] == b'(';
                let col = if JS_KEYWORDS.contains(&word) {
                    KW_COLOR
                } else if TS_GLOBALS.contains(&word) {
                    TS_COLOR
                } else if JS_LITERALS.contains(&word) {
                    LIT_COLOR
                } else if is_call {
                    CALL_COLOR
                } else {
                    PLAIN_COLOR
                };
                flush!(i);
                cur = (col, false);
                flush!(j);
                cur = (PLAIN_COLOR, false);
                i = j;
                continue;
            }
            i += 1;
        }
        flush!(b.len());
    }
    for (color, italics, chunk) in sections {
        job.append(&chunk, 0.0, egui::text::TextFormat { font_id: font_id.clone(), color, italics, ..Default::default() });
    }
    job
}

#[cfg(test)]
mod ui_tests {
    use super::*;

    fn job_colors(src: &str) -> Vec<(egui::Color32, String)> {
        let job = js_highlight_job(src, 10.0);
        job.sections.iter().map(|s| (s.format.color, job.text[s.byte_range.start.0..s.byte_range.end.0].to_string())).collect()
    }

    /// The JSSyntaxHighlighter rule set: keywords purple, the reference globals teal,
    /// numbers light green, strings orange, comments green.
    #[test]
    fn highlight_colors_match_qt_rules() {
        let kw = job_colors("let x = 1;");
        assert!(kw.iter().any(|(c, t)| *c == KW_COLOR && t == "let"));
        let glob = job_colors("Console.log('a');");
        assert!(glob.iter().any(|(c, t)| *c == TS_COLOR && t == "Console"));
        assert!(glob.iter().any(|(c, t)| *c == STR_COLOR && t.contains("'a'")));
        let num = job_colors("var d = 1.5e-3;");
        assert!(num.iter().any(|(c, t)| *c == NUM_COLOR && t == "1.5e-3"), "{num:?}");
        let cmt = job_colors("// note\nvar y = 2;");
        assert!(cmt.iter().any(|(c, t)| *c == CMT_COLOR && t.contains("note")), "{cmt:?}");
        let lit = job_colors("var b = true;");
        assert!(lit.iter().any(|(c, t)| *c == LIT_COLOR && t == "true"));
        let call = job_colors("foo(1);");
        assert!(call.iter().any(|(c, t)| *c == CALL_COLOR && t == "foo"));
    }

    /// Multi-line block comments keep the comment style across lines and close
    /// properly (the Qt blockState 0/1 logic).
    #[test]
    fn highlight_multiline_comment() {
        let j = job_colors("var a = 1; /* open\nvar b = 2;\nclose */ var c = 3;");
        // Anything between /* and */ is green, the trailing code is default.
        assert!(j.iter().any(|(c, t)| *c == CMT_COLOR && t.contains("var b = 2;")), "{j:?}");
        // "var" resta colorato come keyword; il resto della riga e' di default.
        let plain: String = j.iter().filter(|(c, _)| *c == PLAIN_COLOR).map(|(_, t)| t.clone()).collect();
        assert!(plain.contains("c = "), "{j:?} plain={plain:?}");
        assert!(j.iter().any(|(c, t)| *c == NUM_COLOR && t == "3"), "{j:?}");
    }

    /// The job never rewrites glyph content: concatenation equals the source.
    #[test]
    fn highlight_preserves_text() {
        let src = "function f(a, b) {\n  return a * b; // done\n}\n\"str\" `tpl` 'sq' 1.5e3";
        let job = js_highlight_job(src, 10.0);
        let joined: String = job.sections.iter().map(|s| job.text[s.byte_range.start.0..s.byte_range.end.0].to_string()).collect();
        assert_eq!(joined, src);
    }
}

#[cfg(test)]
mod property_reach_tests {
    use super::*;

    /// The line a process object builds, after `edit` changed one property.
    fn line_with(id: &str, edit: Option<(&str, JsValue)>) -> Result<String, String> {
        let mut cx = Context::default();
        register_process_classes(&mut cx).map_err(|e| e.to_string())?;
        let obj = cx.eval(Source::from_bytes(format!("new {id}()").as_bytes())).map_err(|e| e.to_string())?;
        let obj = obj.as_object().ok_or("no object")?.clone();
        if let Some((k, v)) = edit {
            obj.set(js_string!(k), v, false, &mut cx).map_err(|e| e.to_string())?;
        }
        build_command_line(&obj, &mut cx).map_err(|e| e.to_string())
    }

    /// Every property of every process class reaches the command line it runs: a property the
    /// line ignores would do nothing in a script.
    /// The properties that leave the command as it was, and why.
    const QUIET: &[&str] = &[
        // The reference's executeOn carries them without reading them.
        "Saturation.protect",
        "GHS.inverse",
        "GHS.applyLog",
        "RAR.strength",
        "PCC.neutralizeBackground",
        "Binning.method",
        "StarAnalysis.threshold",
        // SPCC: the stars come from the catalogue and the calibration is always linear; the
        // engine has one light-pollution filter; the degree acts with its switch.
        "SPCC.lpFilter2",
        "SPCC.sepThreshold",
        "SPCC.maxStars",
        "SPCC.gaiaFallback",
        "SPCC.linearMode",
        "SPCC.gradientMethod",
        // The reference's AlignChannels registers on stars without reading these two.
        "AlignChannels.method",
        "AlignChannels.upscale",
        // Recombined by a second command after the composition.
        "ChannelCombination.lum",
        // The super-resolution factor belongs to the super-resolution mode.
        "CosmicClarity.scaleFactor",
        // The probe value is outside the range of the property (the command says so).
        "Curves.points",
        "GHS.LP",
        "PixelMath.expression",
        "ArcsinhStretch.stretchFactor",
        // One without the other is an error: the probe changes a property at a time.
        "CropRotate.width",
        "CropRotate.height",
        "Binning.factor",
        // Whole kelvin and tint steps: the probe moves less than one.
        "TemperatureTint.temperature",
        "TemperatureTint.tint",
    ];

    #[test]
    fn every_process_property_reaches_its_command() {
        let mut silent = Vec::new();
        let engine = astrot_engine::Engine::new();
        // What the command reads from a line: its canonical parameters (an option the parser does
        // not know leaves them as they are).
        let parsed = |line: &str| -> String {
            let words = astrot_engine::words::split(line).unwrap_or_default();
            match words.split_first() {
                Some((n, a)) => match engine.parse_words(n, a) {
                    Ok((_, v)) => v.to_string(),
                    Err(e) => format!("parse error: {e}"),
                },
                None => String::new(),
            }
        };
        for spec in PROCESSES {
            if spec.cmd.is_empty() || spec.cmd.starts_with('@') {
                continue;
            }
            let Ok(base_line) = line_with(spec.id, None) else { continue };
            let base = parsed(&base_line);
            for p in spec.props {
                let changed: JsValue = match p.ty {
                    "B" => JsValue::from(p.dflt != "true"),
                    "I" => {
                        let d = p.dflt.parse::<f64>().unwrap_or(0.0);
                        JsValue::from(if d >= 2.0 { d - 1.0 } else { d + 1.0 })
                    }
                    "D" => {
                        let d = p.dflt.parse::<f64>().unwrap_or(0.0);
                        JsValue::from(if d > 0.0 && d <= 1.0 {
                            d * 0.5
                        } else if d > 1.0 {
                            d - 0.5
                        } else {
                            d + 0.25
                        })
                    }
                    "q" => JsValue::from(7),
                    _ => JsValue::from(js_string!("probe_value")),
                };
                let base_error = base.starts_with("parse error");
                match line_with(spec.id, Some((p.name, changed))).map(|l| (parsed(&l), l)) {
                    // A line that needs a file or an image to parse: the text has to change.
                    Ok((_, l)) if base_error && l == base_line => silent.push(format!("{}.{} ({}): {l}", spec.id, p.name, spec.cmd)),
                    Ok(_) if base_error => {}
                    Ok((v, l)) if v == base => silent.push(format!("{}.{} ({}): {l}", spec.id, p.name, spec.cmd)),
                    Ok((v, l)) if v.starts_with("parse error") => silent.push(format!("{}.{} ({}): {l} -> {v}", spec.id, p.name, spec.cmd)),
                    Err(e) => silent.push(format!("{}.{} error {e}", spec.id, p.name)),
                    _ => {}
                }
            }
        }
        let unexpected: Vec<&String> = silent.iter().filter(|l| !QUIET.iter().any(|q| l.starts_with(&format!("{q} ")))).collect();
        assert!(unexpected.is_empty(), "process properties that do not reach their command:\n{unexpected:#?}");
    }
}
