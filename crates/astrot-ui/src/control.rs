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

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::app::AstroTApp;
use crate::menus::{self, UiAction};
use crate::state::{UiState, WindowKind};

#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub id: Value,
    #[serde(default)]
    pub token: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct Response {
    pub id: Value,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(id: Value, result: Value) -> Self {
        Self { id, ok: true, result: Some(result), error: None }
    }

    pub fn err(id: Value, e: impl Into<String>) -> Self {
        Self { id, ok: false, result: None, error: Some(e.into()) }
    }
}

/// Work only the host can do (it owns the event loop and the framebuffer).
#[derive(Debug, Clone, PartialEq)]
pub enum HostRequest {
    Events(Vec<egui::Event>),
    Screenshot { path: Option<String> },
    Frames(u32),
}

/// Outcome of [`AstroTApp::control`].
#[derive(Debug, Clone, PartialEq)]
pub enum Dispatch {
    Done(Value),
    Host(HostRequest),
}

/// Constant-time token comparison.
pub fn token_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn str_param<'a>(p: &'a Value, key: &str) -> Result<&'a str, String> {
    p.get(key).and_then(Value::as_str).ok_or_else(|| format!("missing string parameter '{key}'"))
}

fn u64_param(p: &Value, key: &str) -> Result<u64, String> {
    p.get(key).and_then(Value::as_u64).ok_or_else(|| format!("missing integer parameter '{key}'"))
}

fn button(name: &str) -> Result<egui::PointerButton, String> {
    Ok(match name {
        "" | "left" | "primary" => egui::PointerButton::Primary,
        "right" | "secondary" => egui::PointerButton::Secondary,
        "middle" => egui::PointerButton::Middle,
        other => return Err(format!("unknown button {other}")),
    })
}

fn modifiers(p: &Value) -> egui::Modifiers {
    let mut m = egui::Modifiers::NONE;
    if let Some(list) = p.get("modifiers").and_then(Value::as_array) {
        for v in list.iter().filter_map(Value::as_str) {
            match v.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => {
                    m.ctrl = true;
                    m.command = true;
                }
                "shift" => m.shift = true,
                "alt" => m.alt = true,
                "cmd" | "command" => m.command = true,
                _ => {}
            }
        }
    }
    m
}

/// Translate `ui.pointer` parameters into egui events.
/// `{"x":10,"y":20,"action":"click"|"move"|"down"|"up"|"scroll"|"drag","button":"left","dx":..,"dy":..}`
pub fn pointer_events(p: &Value) -> Result<Vec<egui::Event>, String> {
    let x = p.get("x").and_then(Value::as_f64).ok_or("missing x")? as f32;
    let y = p.get("y").and_then(Value::as_f64).ok_or("missing y")? as f32;
    let pos = egui::Pos2::new(x, y);
    let action = p.get("action").and_then(Value::as_str).unwrap_or("click");
    let b = button(p.get("button").and_then(Value::as_str).unwrap_or(""))?;
    let m = modifiers(p);
    let press = |pressed| egui::Event::PointerButton { pos, button: b, pressed, modifiers: m };
    Ok(match action {
        "move" => vec![egui::Event::PointerMoved(pos)],
        "down" => vec![egui::Event::PointerMoved(pos), press(true)],
        "up" => vec![egui::Event::PointerMoved(pos), press(false)],
        "click" => vec![egui::Event::PointerMoved(pos), press(true), press(false)],
        "scroll" => {
            let dy = p.get("dy").and_then(Value::as_f64).unwrap_or(1.0) as f32;
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::Vec2::new(0.0, dy),
                    modifiers: m,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                },
            ]
        }
        other => return Err(format!("unknown pointer action {other}")),
    })
}

/// Translate `ui.key` parameters (`{"key":"Z","modifiers":["ctrl"]}`) into egui events.
pub fn key_events(p: &Value) -> Result<Vec<egui::Event>, String> {
    let name = str_param(p, "key")?;
    let key = egui::Key::from_name(name).ok_or_else(|| format!("unknown key {name}"))?;
    let m = modifiers(p);
    let ev = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m };
    Ok(vec![ev(true), ev(false)])
}

fn set_json_path(root: &mut Value, path: &str, value: Value) -> Result<(), String> {
    let mut cur = root;
    let parts: Vec<&str> = path.split('.').filter(|s| !s.is_empty()).collect();
    let Some((last, head)) = parts.split_last() else { return Err("empty path".into()) };
    for part in head {
        cur = match cur {
            Value::Object(m) => m.get_mut(*part).ok_or_else(|| format!("no field '{part}'"))?,
            Value::Array(a) => {
                let i: usize = part.parse().map_err(|_| format!("'{part}' is not an index"))?;
                a.get_mut(i).ok_or_else(|| format!("index {i} out of range"))?
            }
            _ => return Err(format!("cannot descend into '{part}'")),
        };
    }
    match cur {
        Value::Object(m) => {
            if !m.contains_key(*last) {
                return Err(format!("no field '{last}'"));
            }
            m.insert((*last).to_string(), value);
        }
        Value::Array(a) => {
            let i: usize = last.parse().map_err(|_| format!("'{last}' is not an index"))?;
            *a.get_mut(i).ok_or_else(|| format!("index {i} out of range"))? = value;
        }
        _ => return Err(format!("cannot set '{last}'")),
    }
    Ok(())
}

fn ui_action_by_name(name: &str) -> Option<UiAction> {
    let all = [
        UiAction::OpenFile,
        UiAction::SaveFile,
        UiAction::SetHome,
        UiAction::Undo,
        UiAction::Redo,
        UiAction::ZoomIn,
        UiAction::ZoomOut,
        UiAction::FitToScreen,
        UiAction::Zoom100,
        UiAction::ExtractChannels,
        UiAction::CombineChannels,
        UiAction::ShowHeader,
        UiAction::RunScript,
        UiAction::ScriptRunnerWindow,
        UiAction::ToggleWcsGrid,
        UiAction::RemoveMask,
        UiAction::ToggleMaskOverlay,
        UiAction::LiveStacking,
        UiAction::Bundles,
        UiAction::CompareImages,
        UiAction::ExportAnimation,
        UiAction::ExportWeb,
        UiAction::DuplicateImage,
        UiAction::ToggleHistory,
        UiAction::BatchProcessing,
        UiAction::MultiNight,
        UiAction::SortFrames,
        UiAction::LightCurve,
        UiAction::SolarObjects,
        UiAction::MovingObjects,
        UiAction::Period,
        UiAction::TileGrid,
        UiAction::TileVertical,
        UiAction::TileHorizontal,
        UiAction::BurnDisplay,
        UiAction::Settings,
        UiAction::Stacking,
        UiAction::PlanetStacking,
        UiAction::Preprocessing,
        UiAction::About,
        UiAction::WelcomeScreen,
        UiAction::Help,
        UiAction::AllCommands,
        UiAction::PdfViewer,
        UiAction::ScriptConsole,
        UiAction::ProjectNew,
        UiAction::ProjectOpen,
        UiAction::ProjectSave,
        UiAction::ProjectSaveAs,
        UiAction::ProjectClose,
        UiAction::ProjectDelete,
        UiAction::OpenLogFolder,
    ];
    all.into_iter().find(|a| format!("{a:?}").eq_ignore_ascii_case(name))
}

impl AstroTApp {
    /// Dispatch one control method.
    pub fn control(&mut self, method: &str, p: &Value) -> Result<Dispatch, String> {
        let done = |v: Value| Ok(Dispatch::Done(v));
        match method {
            "engine.commands" => {
                let list: Vec<Value> = self
                    .session
                    .engine
                    .commands()
                    .iter()
                    .map(|c| {
                        json!({
                            "name": c.name, "aliases": c.aliases, "usage": c.usage, "summary": c.summary,
                            "origins": crate::parx::map_collect(c.origins, |o| format!("{o:?}")),
                            "needs_image": c.needs_image, "records_history": c.records_history, "params": c.params,
                            "params_doc": c.params_doc(),
                        })
                    })
                    .collect();
                done(json!(list))
            }
            "engine.execute" => {
                if let Some(line) = p.get("line").and_then(Value::as_str) {
                    self.exec_console_line(line)?;
                } else {
                    let command = str_param(p, "command")?;
                    let params = p.get("params").cloned().unwrap_or_else(|| json!({}));
                    match p.get("doc").and_then(Value::as_u64) {
                        Some(doc) => self.run_on_doc(doc, command, &params)?,
                        None => self.run_on_active(command, &params)?,
                    }
                }
                done(json!({ "active_doc": self.state.active_doc(), "log": self.log_tail(8) }))
            }
            "doc.open" => {
                let win = self.open_path(str_param(p, "path")?)?;
                done(json!({ "window": win, "doc": self.state.active_doc() }))
            }
            "doc.save" => {
                let doc = p.get("doc").and_then(Value::as_u64).or(self.state.active_doc()).ok_or("no document")?;
                if p.get("burn").and_then(Value::as_bool).unwrap_or(false) {
                    // File > Save with the annotations burnt in, as the menu does it
                    self.pending.push(crate::app::Pending::SavePath(doc, str_param(p, "path")?.to_string(), None, true));
                } else {
                    self.session.save(doc, std::path::Path::new(str_param(p, "path")?)).map_err(|e| e.to_string())?;
                }
                done(json!({ "doc": doc }))
            }
            "doc.list" => done(self.docs_json()),
            "doc.synthetic" => {
                let w = p.get("width").and_then(Value::as_u64).unwrap_or(900) as usize;
                let h = p.get("height").and_then(Value::as_u64).unwrap_or(600) as usize;
                let c = p.get("channels").and_then(Value::as_u64).unwrap_or(3) as usize;
                let seed = p.get("seed").and_then(Value::as_u64).unwrap_or(1);
                let img = crate::session::synthetic_sky(w, h, c, seed).map_err(|e| e.to_string())?;
                let title = p.get("title").and_then(Value::as_str).unwrap_or("synthetic_sky.fit").to_string();
                let doc = self.session.add_image(title, img, None);
                let win = self.show_doc(doc);
                done(json!({ "doc": doc, "window": win }))
            }
            // The update window on a release given as the JSON of the releases API, without the
            // network: its layout can be checked in every state.
            "update.show" => {
                let json = p.get("release").map(Value::to_string).ok_or("release required")?;
                let release = astrot_net::update::parse_release(&json)?;
                self.update_state = crate::updates_ui::UpdateState::Available(Box::new(release));
                if !self.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Update)) {
                    self.state.add_window("Update Available", WindowKind::Update, [660.0, 560.0]);
                }
                done(json!({}))
            }
            "ui.inspect" => done(self.inspect()),
            "ui.set" => {
                let path = str_param(p, "path")?;
                let value = p.get("value").cloned().ok_or("missing 'value'")?;
                let mut v = serde_json::to_value(&self.state).map_err(|e| e.to_string())?;
                set_json_path(&mut v, path, value)?;
                self.state = serde_json::from_value::<UiState>(v).map_err(|e| format!("invalid value for {path}: {e}"))?;
                done(json!({ "path": path }))
            }
            "ui.menus" => done(
                json!({ "items": menus::MENU, "toolbar": menus::TOOLBAR.iter().map(|(i, t, a)| json!({"icon": i, "tooltip": t, "action": a})).collect::<Vec<_>>(), "total": menus::MENU.len() }),
            ),
            "ui.menu.invoke" => {
                let path = str_param(p, "path")?;
                let item = menus::find(path).ok_or_else(|| format!("no menu entry {path}"))?;
                self.invoke_menu(item)?;
                done(json!({ "path": item.path, "active_window": self.state.active }))
            }
            "ui.action" => {
                let name = str_param(p, "name")?;
                let a = ui_action_by_name(name).ok_or_else(|| format!("unknown action {name}"))?;
                self.ui_action(a)?;
                done(json!({ "action": name }))
            }
            "ui.tool.set" => {
                let id = u64_param(p, "window")?;
                let key = str_param(p, "key")?;
                let value = p.get("value").cloned().ok_or("missing 'value'")?;
                let w = self.state.window_mut(id).ok_or_else(|| format!("no window {id}"))?;
                match &mut w.kind {
                    WindowKind::Tool { values, preview, .. } => {
                        if key == "preview" {
                            *preview = value.as_bool().ok_or("preview must be a boolean")?;
                        } else {
                            let Value::Object(m) = values else { return Err("tool values are not an object".into()) };
                            if !m.contains_key(key) {
                                return Err(format!("unknown parameter {key}"));
                            }
                            m.insert(key.to_string(), value);
                        }
                    }
                    _ => return Err(format!("window {id} is not a tool window")),
                }
                done(json!({ "window": id }))
            }
            "ui.tool.apply" => {
                let id = u64_param(p, "window")?;
                self.apply_tool(id)?;
                done(json!({ "window": id, "log": self.log_tail(4) }))
            }
            "ui.window.activate" => {
                let id = u64_param(p, "window")?;
                self.state.window(id).ok_or_else(|| format!("no window {id}"))?;
                self.state.activate(id);
                done(json!({ "window": id }))
            }
            "ui.drop" => {
                // What the system does when files or folders are dropped on the window.
                let paths: Vec<std::path::PathBuf> = p
                    .get("paths")
                    .and_then(Value::as_array)
                    .ok_or("missing paths")?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(std::path::PathBuf::from)
                    .collect();
                self.drop_paths(paths);
                done(json!({ "dropped": true }))
            }
            "ui.window.close" => {
                let id = u64_param(p, "window")?;
                self.close_window(id);
                done(json!({ "window": id }))
            }
            "ui.pointer" => Ok(Dispatch::Host(HostRequest::Events(pointer_events(p)?))),
            "ui.click" => {
                // Click the centre of a named widget rectangle (see `ui.inspect` "widgets").
                let name = str_param(p, "widget")?;
                let r = self.widget_rects.get(name).ok_or_else(|| format!("no widget named {name} in the last frame"))?;
                let q = json!({"x": r[0] + r[2] / 2.0, "y": r[1] + r[3] / 2.0, "action": "click"});
                Ok(Dispatch::Host(HostRequest::Events(pointer_events(&q)?)))
            }
            "ui.key" => Ok(Dispatch::Host(HostRequest::Events(key_events(p)?))),
            "ui.text" => Ok(Dispatch::Host(HostRequest::Events(vec![egui::Event::Text(str_param(p, "text")?.to_string())]))),
            "ui.screenshot" => {
                Ok(Dispatch::Host(HostRequest::Screenshot { path: p.get("path").and_then(Value::as_str).map(String::from) }))
            }
            "ui.frames" => Ok(Dispatch::Host(HostRequest::Frames(p.get("n").and_then(Value::as_u64).unwrap_or(1).min(600) as u32))),
            other => Err(format!("unknown method {other}")),
        }
    }

    fn log_tail(&self, n: usize) -> Value {
        let start = self.session.log.len().saturating_sub(n);
        json!(self.session.log[start..])
    }

    fn docs_json(&self) -> Value {
        json!(self
            .session
            .docs
            .iter()
            .map(|d| json!({
                "id": d.id, "title": d.title, "path": d.path, "width": d.image.width(), "height": d.image.height(),
                "channels": d.image.channels(), "revision": d.revision, "undo": d.undo.len(), "redo": d.redo.len(), "history": d.history,
            }))
            .collect::<Vec<_>>())
    }

    /// Everything a control client needs to see the interface without pixels.
    pub fn inspect(&self) -> Value {
        json!({
            "state": self.state,
            "docs": self.docs_json(),
            "widgets": self.widget_rects,
            "log": self.log_tail(30),
            "frame": self.frame,
            // The flashes of the taskbar asked at the end of long work in the background.
            "attention_requests": self.attention_requests,
            // The windows whose content passes their size, with the size it needs (they scroll).
            "overflow": self.content_need.iter().map(|(id, need)| (id.to_string(), json!(need))).collect::<serde_json::Map<_, _>>(),
            // The windows whose sliders are shorter than `qt::SLIDER_MIN`, by how much.
            "slider_lack": self.slider_lack.iter().map(|(id, lack)| (id.to_string(), json!(lack))).collect::<serde_json::Map<_, _>>(),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn token_comparison() {
        assert!(token_eq("abc", "abc"));
        assert!(!token_eq("abc", "abd"));
        assert!(!token_eq("abc", "abcd"));
    }

    #[test]
    fn ui_set_edits_state_and_rejects_bad_values() {
        let mut app = AstroTApp::new();
        app.control("ui.set", &json!({"path": "display.mode", "value": "Log"})).unwrap();
        assert_eq!(app.state.display.mode, astrot_stretch::display::DisplayMode::Log);
        assert!(app.control("ui.set", &json!({"path": "display.mode", "value": "Nope"})).is_err());
        assert!(app.control("ui.set", &json!({"path": "display.nosuch", "value": 1})).is_err());
    }

    #[test]
    fn menu_invoke_opens_tool_and_tool_apply_runs_command() {
        let mut app = AstroTApp::new();
        let img = astrot_core::Image::from_planar(8, 8, 3, (0..192).map(|i| (i % 64) as f32 / 80.0).collect()).unwrap();
        let doc = app.session.add_image("t", img, None);
        app.show_doc(doc);
        app.control("ui.menu.invoke", &json!({"path": "Process/Stretch Tools/ArcSinh Stretch"})).unwrap();
        let win = app.state.active.unwrap();
        app.control("ui.tool.set", &json!({"window": win, "key": "beta", "value": 20.0})).unwrap();
        app.control("ui.tool.apply", &json!({"window": win})).unwrap();
        let d = app.session.doc(doc).unwrap();
        assert_eq!(d.undo.len(), 1);
        assert!(d.history[0].starts_with("asinh"));
        // The reference RawEditor: the real dialog opens from its menu row, takes edits and applies.
        app.control("ui.menu.invoke", &json!({"path": "Process/Effects/RawEditor (Light and Color)"})).unwrap();
        let win = app.state.active.unwrap();
        app.control("ui.tool.set", &json!({"window": win, "key": "exposure", "value": 0.5})).unwrap();
        app.control("ui.tool.set", &json!({"window": win, "key": "luma_nr", "value": 0.8})).unwrap();
        app.control("ui.tool.apply", &json!({"window": win})).unwrap();
        let d = app.session.doc(doc).unwrap();
        assert_eq!(d.undo.len(), 2);
        assert!(d.history.last().unwrap().starts_with("raw_editor"));
    }

    #[test]
    fn pointer_and_key_translation() {
        assert_eq!(pointer_events(&json!({"x": 1, "y": 2})).unwrap().len(), 3);
        assert!(pointer_events(&json!({"x": 1})).is_err());
        assert_eq!(key_events(&json!({"key": "Z", "modifiers": ["ctrl"]})).unwrap().len(), 2);
        assert!(key_events(&json!({"key": "NotAKey"})).is_err());
    }
}
