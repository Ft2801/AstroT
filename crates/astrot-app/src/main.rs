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
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

// The release build of Windows is a window application; its console (the terminal it was started
// from, or the window of the setting) is managed by the `console` module.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// The console functions of Windows (`console::platform`) and the calls of AppKit (`macmenu`,
// `macopen`) are the only unsafe code.
#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod awake;
mod console;
#[cfg(target_os = "macos")]
mod macmenu;
#[cfg(target_os = "macos")]
mod macopen;
mod winfade;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::panic::AssertUnwindSafe;
use std::sync::mpsc;
use std::time::Duration;

use astrot_ui::control::token_eq;
use astrot_ui::{AstroTApp, Dispatch, HostRequest, Request, Response};
use eframe::egui;
use serde_json::{Value, json};

struct Job {
    req: Request,
    reply: mpsc::Sender<Response>,
}

/// Whether the main window has been shown: a failure before it is one of the start-up.
static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Starts AstroT again in the next way a window may open on Linux: on X11 when a Wayland session
/// could not open it and has an X server too (XWayland), then with OpenGL drawn by the processor,
/// for a driver that does not work. The event loop of the window cannot be made twice in one
/// process. Each way is tried once: the new process has the variables of its own way set.
#[cfg(all(unix, not(target_os = "macos")))]
fn start_another_way(reason: &str) {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    if SHOWN.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    if (set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET")) && set("DISPLAY") {
        astrot_core::logger::warning("Startup", &format!("No window on Wayland ({reason}): starting again on X11"));
        restart(&on_x11);
    } else if (set("DISPLAY") || set("WAYLAND_DISPLAY")) && !set("LIBGL_ALWAYS_SOFTWARE") {
        astrot_core::logger::warning("Startup", &format!("No window ({reason}): starting again with software OpenGL"));
        restart(&|cmd| {
            cmd.env("LIBGL_ALWAYS_SOFTWARE", "1").env("__GLX_VENDOR_LIBRARY_NAME", "mesa");
        });
    }
}

/// X11 is what is left without a Wayland display.
#[cfg(all(unix, not(target_os = "macos")))]
fn on_x11(cmd: &mut std::process::Command) {
    cmd.env_remove("WAYLAND_DISPLAY").env_remove("WAYLAND_SOCKET");
}

/// AstroT again in the place of this process, with the same arguments; it returns only when the
/// program could not be started.
#[cfg(all(unix, not(target_os = "macos")))]
fn restart(change: &dyn Fn(&mut std::process::Command)) {
    use std::os::unix::process::CommandExt;
    let Ok(program) = std::env::current_exe() else { return };
    astrot_core::logger::shutdown();
    let mut cmd = std::process::Command::new(program);
    cmd.args(std::env::args_os().skip(1).filter(|a| a != "--x11"));
    change(&mut cmd);
    let failed = cmd.exec();
    eprintln!("astrot: {failed}");
}

/// The libraries the window opens while it starts, which the packages of a small system may not
/// have: the ones missing in the list of the system (`ldconfig -p`).
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn missing_libraries(list: &str, wayland: bool) -> Vec<&'static str> {
    const ALWAYS: &[&str] = &["libEGL.so.1", "libxkbcommon.so.0"];
    const X11: &[&str] = &["libX11.so.6", "libX11-xcb.so.1", "libXcursor.so.1", "libXi.so.6", "libxkbcommon-x11.so.0", "libGL.so.1"];
    const WAYLAND: &[&str] = &["libwayland-client.so.0", "libwayland-cursor.so.0", "libwayland-egl.so.1"];
    ALWAYS
        .iter()
        .chain(if wayland { WAYLAND } else { X11 })
        .copied()
        .filter(|name| !list.lines().any(|l| l.split_whitespace().next() == Some(*name)))
        .collect()
}

/// What to install when a library of the window is missing.
#[cfg(all(unix, not(target_os = "macos")))]
fn library_advice() -> Option<String> {
    let out = ["ldconfig", "/sbin/ldconfig", "/usr/sbin/ldconfig"]
        .iter()
        .find_map(|p| std::process::Command::new(p).arg("-p").output().ok().filter(|o| o.status.success()))?;
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let missing = missing_libraries(&String::from_utf8_lossy(&out.stdout), wayland);
    (!missing.is_empty()).then(|| format!("These libraries of the system are missing: {}", missing.join(", ")))
}

struct AstroTWindow {
    app: AstroTApp,
    jobs: Option<mpsc::Receiver<Job>>,
    queued: Vec<egui::Event>,
    waiting_frames: Vec<(u32, Value, mpsc::Sender<Response>)>,
    /// `MainWindow::closeEvent` fade-out bookkeeping: when the user confirms close we start the
    /// same 800 ms `OutQuad` fade used by the startup splash and send `ViewportCommand::Close`
    /// only after it finishes.
    closing_since: Option<f64>,
    /// The close fade runs on the opacity of the whole window (title bar included), not on the
    /// painted content.
    native_fade: bool,
    /// The opacity of the opening fade of the main window while it runs, and whether it is the
    /// opacity of the whole window.
    opening: Option<f32>,
    native_opening: bool,
    /// The text console: the log, and the commands typed in it.
    console: console::Console,
    awake: awake::Awake,
}

/// 256 bits from the generator of the operating system (`getrandom` on Linux, `BCryptGenRandom`
/// on Windows, `getentropy` on macOS); `None` when the system has none to give, and the control
/// channel then stays closed.
fn random_token() -> Option<String> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn write_token_file(port: u16, token: &str) -> Option<std::path::PathBuf> {
    let path = match std::env::var("ASTROT_CONTROL_TOKEN_FILE") {
        Ok(p) => std::path::PathBuf::from(p),
        Err(_) => astrot_core::dirs::cache_home()?.join("astrot").join(format!("control-{port}.token")),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok()?;
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&path).ok()?;
    f.write_all(token.as_bytes()).ok()?;
    Some(path)
}

fn handle_connection(stream: TcpStream, token: &str, tx: &mpsc::Sender<Job>, ctx: &egui::Context) {
    let Ok(read_half) = stream.try_clone() else { return };
    let mut writer = stream;
    let reader = BufReader::new(read_half.take(64 * 1024 * 1024));
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Request>(&line) {
            Err(e) => Response::err(Value::Null, format!("bad request: {e}")),
            Ok(req) if !token_eq(&req.token, token) => Response::err(req.id, "invalid token"),
            Ok(req) => {
                let id = req.id.clone();
                let (rtx, rrx) = mpsc::channel();
                if tx.send(Job { req, reply: rtx }).is_err() {
                    break;
                }
                ctx.request_repaint();
                rrx.recv_timeout(Duration::from_secs(300)).unwrap_or_else(|_| Response::err(id, "timeout waiting for the UI thread"))
            }
        };
        let text = serde_json::to_string(&resp).unwrap_or_else(|_| "{\"ok\":false,\"error\":\"serialization\"}".into());
        if writeln!(writer, "{text}").is_err() {
            break;
        }
    }
}

fn start_control(port: u16, ctx: egui::Context) -> Option<mpsc::Receiver<Job>> {
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("control: cannot bind 127.0.0.1:{port}: {e}");
            return None;
        }
    };
    let Some(token) = random_token() else {
        eprintln!("control: the system has no random generator, the control channel stays closed");
        return None;
    };
    println!("ASTROT_CONTROL port={port} token={token}");
    if let Some(p) = write_token_file(port, &token) {
        println!("ASTROT_CONTROL token file: {}", p.display());
    }
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (tx, token, ctx) = (tx.clone(), token.clone(), ctx.clone());
            std::thread::spawn(move || handle_connection(stream, &token, &tx, &ctx));
        }
    });
    Some(rx)
}

fn png_bytes(img: &egui::ColorImage) -> Result<Vec<u8>, String> {
    let [w, h] = img.size;
    let data: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    astrot_ui::Rgba { width: w, height: h, data }.to_png()
}

impl AstroTWindow {
    fn process_jobs(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.jobs else { return };
        let jobs: Vec<Job> = rx.try_iter().collect();
        for job in jobs {
            let id = job.req.id.clone();
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| self.app.control(&job.req.method, &job.req.params)));
            let reply = match result {
                Err(_) => Some(Response::err(id, "internal error: panic caught while dispatching")),
                Ok(Err(e)) => Some(Response::err(id, e)),
                Ok(Ok(Dispatch::Done(v))) => Some(Response::ok(id, v)),
                Ok(Ok(Dispatch::Host(HostRequest::Events(ev)))) => {
                    self.queued.extend(ev);
                    self.waiting_frames.push((2, id, job.reply.clone()));
                    None
                }
                Ok(Ok(Dispatch::Host(HostRequest::Frames(n)))) => {
                    self.waiting_frames.push((n.max(1), id, job.reply.clone()));
                    None
                }
                Ok(Ok(Dispatch::Host(HostRequest::Screenshot { path }))) => {
                    let reply = job.reply.clone();
                    let cb = egui::ScreenshotCallback::new(move |img| {
                        let r = match png_bytes(&img) {
                            Err(e) => Response::err(id, e),
                            Ok(bytes) => match &path {
                                Some(p) => match std::fs::write(p, &bytes) {
                                    Ok(()) => Response::ok(id, json!({ "path": p, "width": img.size[0], "height": img.size[1] })),
                                    Err(e) => Response::err(id, format!("{p}: {e}")),
                                },
                                None => {
                                    use base64::Engine as _;
                                    Response::ok(
                                        id,
                                        json!({ "png_base64": base64::engine::general_purpose::STANDARD.encode(&bytes), "width": img.size[0], "height": img.size[1] }),
                                    )
                                }
                            },
                        };
                        let _ = reply.send(r);
                    });
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
                    None
                }
            };
            if let Some(r) = reply {
                let _ = job.reply.send(r);
            }
        }
    }

    fn tick_waits(&mut self, ctx: &egui::Context) {
        if self.waiting_frames.is_empty() {
            return;
        }
        let mut keep = Vec::new();
        for (n, id, reply) in self.waiting_frames.drain(..) {
            if n <= 1 {
                let _ = reply.send(Response::ok(id, json!({ "frames": "done" })));
            } else {
                keep.push((n - 1, id, reply));
            }
        }
        self.waiting_frames = keep;
        ctx.request_repaint();
    }
}

impl AstroTWindow {
    /// The window opacity of the close fade (`None` while the window is not closing).
    fn closing_opacity(&self) -> Option<f32> {
        let start = self.closing_since?;
        Some(astrot_ui::splash::window_fade_out_opacity(self.app.time, start))
    }
}

/// Multiply the alpha of everything painted this frame by `opacity`: the background layer and
/// every area (panels, windows, menus, tooltips) the interface drew.
fn fade_painted_layers(ctx: &egui::Context, opacity: f32) {
    let mut layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    layers.push(egui::LayerId::background());
    ctx.graphics_mut(|g| {
        for layer in layers {
            let Some(list) = g.get_mut(layer) else { continue };
            for i in 0..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(i), |clipped| {
                    egui::epaint::shape_transform::adjust_colors(&mut clipped.shape, move |c| {
                        if *c != egui::Color32::PLACEHOLDER {
                            *c = c.gamma_multiply(opacity);
                        }
                    });
                });
            }
        }
    });
}

impl eframe::App for AstroTWindow {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(target_os = "macos")]
        for f in macopen::take() {
            self.app.open_file(&f);
        }
        self.console.sync(self.app.settings.console_window);
        for line in self.console.typed() {
            if line.eq_ignore_ascii_case("exit") || line.eq_ignore_ascii_case("quit") {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.app.queue_console_line(line);
            }
        }
        // --- MainWindow::closeEvent fade-out (800 ms OutQuad, eframe port) ---
        // `MainWindow::closeEvent` prompts "Are you sure?", saves the workspace,
        // stops threads, closes MDI windows, then calls `startFadeOut` (800 ms OutQuad,
        // then `std::exit(0)`). In eframe we intercept the close request via
        // `viewport().close_requested()` and `CancelClose`, drive the same 800 ms
        // OutQuad fade as the startup splash, then send `Close`.
        // The questions of `closeEvent` (exit, workspace project, unsaved images) come first: the
        // close request is cancelled and asked again of the interface, and the fade starts once
        // every one is answered.
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && self.closing_since.is_none() && !self.app.exit_confirmed() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.app.request_exit();
        }
        if self.app.exit_confirmed() && self.closing_since.is_none() {
            self.closing_since = Some(self.app.time);
        }
        self.process_jobs(&ctx);
        if std::panic::catch_unwind(AssertUnwindSafe(|| self.app.ui(ui))).is_err() {
            self.app.session.log(astrot_ui::session::LogLevel::Error, "internal error: the interface recovered from a panic");
        }
        if self.app.splash.is_none() {
            SHOWN.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.awake.set(self.app.working());
        self.tick_waits(&ctx);
        // `MainWindow::startFadeIn`: the main window comes up from transparent over 800 ms
        // (OutQuad), the whole window with its title bar where the platform has a window
        // opacity, the painted content otherwise.
        let opening = self
            .app
            .splash
            .as_ref()
            .filter(|s| matches!(s.phase(), astrot_ui::splash::Phase::MainFadeIn))
            .map(|s| s.main_opacity(self.app.time));
        match opening {
            Some(opacity) => {
                self.native_opening = winfade::set_window_opacity(frame, opacity);
                if !self.native_opening {
                    fade_painted_layers(&ctx, opacity);
                }
                ctx.request_repaint();
            }
            None if self.opening.is_some() && self.native_opening => {
                winfade::set_window_opacity(frame, 1.0);
            }
            None => {}
        }
        self.opening = opening;
        // `MainWindow::startFadeOut`: the window opacity runs from 1 to 0 (800 ms OutQuad) and
        // the application quits once it is invisible. The window is transparent (it opened as
        // the splash), so every layer painted this frame is multiplied by the opacity and the
        // clear colour goes transparent with it: the close the system animates is then of an
        // invisible window, and no second fade shows.
        if let Some(opacity) = self.closing_opacity() {
            // `setWindowOpacity` of the reference: the whole window fades, its title bar too.
            // Where the platform has no window opacity the painted content fades instead.
            self.native_fade = winfade::set_window_opacity(frame, opacity);
            if !self.native_fade {
                fade_painted_layers(&ctx, opacity);
            }
            if opacity <= 0.0 {
                self.app.end_session();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint();
            }
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.app.splash_showing() {
            return [0.0; 4];
        }
        let [r, g, b, a] = visuals.panel_fill.to_normalized_gamma_f32();
        let closing = if self.native_fade { 1.0 } else { self.closing_opacity().unwrap_or(1.0) };
        let opening = if self.native_opening { 1.0 } else { self.opening.unwrap_or(1.0) };
        let k = closing * opening;
        [r * k, g * k, b * k, a * k]
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // while a dialog of the system is open the window only waits for it
        if self.app.file_dialog_open() {
            raw_input.dropped_files.clear();
            raw_input.events.retain(|e| {
                use egui::Event as E;
                !matches!(
                    e,
                    E::PointerButton { pressed: true, .. }
                        | E::Key { pressed: true, .. }
                        | E::MouseWheel { .. }
                        | E::Text(_)
                        | E::Paste(_)
                        | E::Copy
                        | E::Cut
                )
            });
        }
        raw_input.events.append(&mut self.queued);
    }
}

fn main() -> eframe::Result {
    // The session log first (one file per run in the data folder), so that a panic escaped before
    // or during the start-up still lands in a file the person can send back. The hook of the
    // logger writes the payload, place, thread and backtrace and then chains to the previous hook;
    // dispatch and file import/export are additionally wrapped in catch_unwind, so user data is
    // kept. The log is the record: stderr may not be attached to a desktop launch at all.
    astrot_core::logger::init(astrot_core::logger::Config::app(env!("CARGO_PKG_VERSION")));
    astrot_core::logger::install_panic_hook();
    astrot_core::host::raise_file_limit();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut port: Option<u16> = None;
    let mut files = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            // X11 in a Wayland session, for a desktop that handles it better (dragging files from
            // the file manager among others)
            "--x11" =>
            {
                #[cfg(all(unix, not(target_os = "macos")))]
                if std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
                    restart(&on_x11);
                }
            }
            "--control" => port = it.next().and_then(|p| p.parse().ok()),
            "--version" | "-V" => {
                println!("astrot {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                println!(
                    "AstroT, the desktop application\n\nusage: astrot [--x11] [--control PORT] [--version] [file ...]\n\n  --x11   on Linux, X11 in place of Wayland\n\nThe command line is astrot-cli."
                );
                return Ok(());
            }
            other => files.push(other.to_string()),
        }
    }
    // The package of the update that brought this version is no longer needed.
    astrot_net::update::clean_after_update(env!("CARGO_PKG_VERSION"));
    // The application window opens as the frameless transparent splash, centred on screen.
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("AstroT v{}", env!("CARGO_PKG_VERSION")))
        // the name of the desktop entry (`astrot.desktop`, `StartupWMClass=astrot`): the docks of
        // Linux match the window to its entry, and so to its icon, by this id
        .with_app_id("astrot")
        .with_inner_size(astrot_ui::splash::SPLASH_SIZE)
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(true)
        .with_always_on_top();
    if let Some((w, h, rgba)) = astrot_ui::assets::decode_png_rgba(astrot_ui::assets::LOGO_PNG) {
        viewport = viewport.with_icon(egui::IconData { rgba, width: w as u32, height: h as u32 });
    }
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    #[cfg(target_os = "macos")]
    macopen::install(&files);
    let run = move || {
        eframe::run_native(
            "AstroT",
            options,
            Box::new(move |cc| {
                astrot_ui::assets::install_fonts(&cc.egui_ctx);
                // A test aid: `ASTROT_ZOOM=1.5` (or 2) shows the interface as a 1280 x 720 screen or a
                // scaling of 150 % (200 %) would; without it the scale is the one of the system.
                if let Some(z) = std::env::var("ASTROT_ZOOM").ok().and_then(|v| v.parse::<f32>().ok()).filter(|z| (0.5..=4.0).contains(z)) {
                    cc.egui_ctx.set_zoom_factor(z);
                }
                let mut app = AstroTApp::new();
                let console = console::Console::start(cc.egui_ctx.clone(), app.settings.console_window);
                if let Some(prev) = astrot_core::logger::previous_session_crashed() {
                    app.session.log(
                        astrot_ui::session::LogLevel::Warning,
                        format!("The previous session ended unexpectedly; its log is {}", prev.display()),
                    );
                }
                // The window of the desktop shows the file dialogs of the system, as the reference does; a
                // window driven through the control channel keeps the in-app browser, which the
                // channel can drive (a dialog of the system would hold the window until a person
                // closed it).
                // `ASTROT_FILE_BROWSER=1` puts the browser of AstroT in the place of every one of them.
                app.native_dialogs = port.is_none() || std::env::var_os("ASTROT_FILE_BROWSER").is_some_and(|v| v == "1");
                #[cfg(target_os = "macos")]
                let _ = astrot_ui::filedlg::PANEL_HOOK.set(macmenu::panel);
                // The tools run on a worker thread, so the window keeps answering while they work.
                app.background_jobs = true;
                // The preferences the commands save outlive the run, and win over the defaults.
                app.remember_preferences();
                app.enable_recovery();
                // The commands print while they run, in the console and in the window that asked.
                astrot_ui::linejobs::install_live_log(cc.egui_ctx.clone());
                for f in &files {
                    app.open_file(f);
                }
                #[cfg(target_os = "macos")]
                macopen::set_context(cc.egui_ctx.clone());
                let jobs = port.and_then(|p| start_control(p, cc.egui_ctx.clone()));
                Ok(Box::new(AstroTWindow {
                    app,
                    jobs,
                    queued: Vec::new(),
                    waiting_frames: Vec::new(),
                    closing_since: None,
                    native_fade: false,
                    opening: None,
                    native_opening: false,
                    console,
                    awake: Default::default(),
                }))
            }),
        )
    };
    // A library of the system that is missing ends the start of the window with a panic: it is
    // told as any other failure of the start.
    let result = std::panic::catch_unwind(AssertUnwindSafe(run));
    // The programs AstroT started (installs, external tools, scripts) end with it.
    astrot_core::children::end_all();
    astrot_core::scratch::end();
    let result = match result {
        Ok(result) => result,
        Err(panic) if SHOWN.load(std::sync::atomic::Ordering::Relaxed) => std::panic::resume_unwind(panic),
        Err(panic) => {
            let text = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_string()));
            Err(eframe::Error::AppCreation(text.unwrap_or_else(|| "the start of the window failed".into()).into()))
        }
    };
    if let Err(err) = &result {
        #[cfg(all(unix, not(target_os = "macos")))]
        start_another_way(&err.to_string());
        astrot_core::logger::critical("Startup", &format!("The window could not be created: {err}"));
        report_startup_failure(&err.to_string());
    }
    astrot_core::logger::info("Logger", "Application closed");
    astrot_core::logger::shutdown();
    result
}

/// The window could not be created: the console may be hidden or closed at once, so the reason is
/// written to `startup-error.log` in the data folder of AstroT and shown in a message box, with
/// what usually fixes it (the OpenGL 2.0 driver of the graphics card).
fn report_startup_failure(reason: &str) {
    let log = astrot_core::dirs::data_home().map(|d| d.join("AstroT").join("startup-error.log"));
    if let Some(path) = &log {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(
            path,
            format!(
                "AstroT {} could not open its window:
{reason}
",
                env!("CARGO_PKG_VERSION")
            ),
        );
    }
    eprintln!("astrot: the window could not be opened: {reason}");
    let mut text = format!(
        "AstroT could not open its window.

{reason}

AstroT draws its interface with OpenGL 2.0 or newer. Install the latest driver of the graphics card (NVIDIA, AMD or Intel); on a virtual machine or a remote desktop session, enable 3D acceleration."
    );
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(advice) = library_advice() {
        eprintln!("astrot: {advice}");
        text.push_str(&format!("\n\n{advice}"));
    }
    if let Some(path) = &log {
        text.push_str(&format!(
            "

The details are saved in {}",
            path.display()
        ));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if plain_message(&text) {
        return;
    }
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("AstroT")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// Shows `text` with the first of the small programs of the desktops that is installed.
#[cfg(all(unix, not(target_os = "macos")))]
fn plain_message(text: &str) -> bool {
    let programs: [(&str, &[&str]); 3] = [
        ("zenity", &["--error", "--no-markup", "--title=AstroT", "--text"]),
        ("kdialog", &["--title", "AstroT", "--error"]),
        ("xmessage", &["-center"]),
    ];
    programs.iter().any(|(program, args)| std::process::Command::new(program).args(*args).arg(text).status().is_ok_and(|s| s.success()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_missing_libraries_are_named() {
        let list = "2 libs found in cache\n\tlibEGL.so.1 (libc6,x86-64) => /lib/libEGL.so.1\n\tlibxkbcommon.so.0 (libc6) => /lib/libxkbcommon.so.0\n\tlibwayland-client.so.0 (libc6) => /lib/a\n\tlibwayland-egl.so.1 (libc6) => /lib/b\n";
        assert_eq!(missing_libraries(list, true), ["libwayland-cursor.so.0"]);
        assert!(missing_libraries(list, false).contains(&"libxkbcommon-x11.so.0"));
    }
}
