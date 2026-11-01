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
// Prominent Notice of Modification and Original Copyright
// -----------------------------------------------------------------------------
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_stretch::display::DisplayOptions;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Left sidebar panels (TStar `SidebarWidget`: Console, Header, History).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeftTab {
    Console,
    Header,
    History,
}

/// Right sidebar panels (TStar `RightSidebarWidget`: Previews, Search, Stats, Script).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RightTab {
    Previews,
    Search,
    Stats,
    Script,
}

/// Bottom tab of the right-sidebar Script panel (TStar `ScriptConsoleWidget`'s
/// `QTabWidget` with South tab position: Console | API Reference).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptPanelTab {
    Console,
    ApiReference,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrowserMode {
    Open,
    Save,
    Home,
    Script,
    /// Load a JavaScript script into the script console editor (TStar `Open` button of
    /// `ScriptConsoleWidget`, filter `*.js`).
    JsEdit,
    /// Save the script console editor content as a `.js` file (TStar `Save` button).
    JsSave,
    /// Pick a folder for a row of a tool window whose key ends in `_dir`.
    PickDir,
    /// Pick several files for a list of a tool window whose key ends in `_files`.
    PickMany,
    /// Pick a file already on disk for a file row of a tool window (the mono frames of a
    /// composition, the file a command reads). `pick_target` says which row receives it.
    Pick,
}

/// What a sub-window shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WindowKind {
    /// An image document.
    /// TStar `LivePreviewDialog` (MaskGenerationDialog "Generate Preview"): a small dialog
    /// showing the generated mask layer applied to the image, at canvas resolution. The mask
    /// comes from the tool's canvas shapes plus its edge blur (stored at open time, like the
    /// reference snapshotting its MaskLayer).
    MaskPreview {
        source: u64,
        target: u64,
    },
    Image {
        doc: u64,
    },
    /// A command tool window (TStar dialogs are embedded as tool sub-windows).
    Tool {
        command: String,
        target: Option<u64>,
        values: Value,
        preview: bool,
    },
    /// Built-in file browser (TStar uses native file dialogs).
    Browser {
        mode: BrowserMode,
        dir: String,
        name: String,
    },
    /// The list of every command of the registry, with a filter over the names and the
    /// summaries: the panel that keeps a command reachable when its family has no menu.
    Palette {
        filter: String,
    },
    /// A PDF document read inside its own window: the file, the page and the zoom.
    Pdf {
        path: String,
        page: usize,
        scale: f32,
    },
    /// TStar `Save Options` dialog (MainWindow.cpp:2310): after the Save As path
    /// is chosen, the format row plus the Bit Depth combo
    /// (FITS/XISF/TIFF: 32-bit Float, 32-bit Integer, 16-bit Integer, 8-bit Integer;
    /// PNG: 16/8; JPG: 8) with the disabled "Burn Annotations" checkbox. AstroT adds
    /// a "16-bit Float" entry for XISF at the owner's request (TStar has none).
    SaveOptions {
        doc: u64,
        path: String,
        ext: String,
        depth_idx: usize,
        burn: bool,
    },
    /// Channel combination (TStar `ChannelCombinationDialog`).
    Combine {
        r: Option<u64>,
        g: Option<u64>,
        b: Option<u64>,
        /// "Linear Fit (Match medians)".
        fit: bool,
    },
    /// TStar `StackingDialog` ("Image Stacking").
    Stacking(Box<crate::seqtools::StackingForm>),
    /// TStar `PreprocessingDialog` ("Image Calibration").
    Preprocessing(Box<crate::seqtools::PrepForm>),
    /// TStar `RegistrationDialog` ("Image Registration").
    Registration(Box<crate::seqtools::RegisterForm>),
    /// TStar `ScriptDialog` ("Script Runner").
    ScriptRunner(Box<crate::scriptrunner::ScriptRunnerForm>),
    /// TStar `ScriptBrowserDialog`: the list of the scripts, their preview, Edit and Run.
    ScriptBrowser(Box<crate::scriptrunner::ScriptBrowserForm>),
    /// SASPro `LiveStackWindow`: the watched folder, the masters and the running stack.
    LiveStack(Box<crate::livestack::LiveStackForm>),
    /// SASPro Function Bundles, View Bundles and Workflow Assistant, in one window.
    Bundles(Box<crate::bundles::BundlesForm>),
    /// Planet stacking window: the multipoint engine of the discs (`planetarystacker`).
    PlanetStacking(Box<crate::seqtools::PlanetForm>),
    /// TStar `AboutDialog`.
    About,
    /// TStar `HelpDialog`.
    Help,
    /// TStar `WelcomeDialog`: the first window of a new user, with the setup steps and the
    /// quick start (TStar `src/dialogs/WelcomeDialog.cpp`).
    Welcome,
    /// `UpdateDialog`: what the release feed says about the running build, and the download of
    /// the package of this platform (TStar `src/dialogs/UpdateDialog.cpp`).
    Update,
    /// TStar `SettingsDialog` (two columns, Cancel/OK); the boxed draft is edited and only
    /// applied on OK, like the Qt dialog's accept/reject.
    Settings {
        draft: Box<crate::settings::AppSettings>,
    },
}

/// One MDI sub-window (TStar `CustomMdiSubWindow`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubWindow {
    pub id: u64,
    pub title: String,
    pub kind: WindowKind,
    /// x, y, width, height relative to the MDI area.
    pub rect: [f32; 4],
    pub shaded: bool,
    pub maximized: bool,
    /// Image zoom (screen pixels per image pixel); ignored while `fit` is true.
    pub zoom: f32,
    /// Image offset of the view centre, in image pixels.
    pub pan: [f32; 2],
    pub fit: bool,
    /// The view follows the pan and zoom of the other linked views (TStar LINKED strip).
    #[serde(default)]
    pub linked: bool,
}

/// Whole interface state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiState {
    /// Z-order: last is on top.
    pub windows: Vec<SubWindow>,
    pub active: Option<u64>,
    /// Panel of the expanded left sidebar (`None`: collapsed).
    pub left_tab: Option<LeftTab>,
    /// Content width of the expanded left sidebar (TStar `SidebarWidget::m_expandedWidth`,
    /// 350 px, 100..800 with the resize handle).
    pub left_width: f32,
    /// Panel of the expanded right sidebar (`None`: collapsed).
    pub right_tab: Option<RightTab>,
    /// Base content width of the right sidebar (TStar `RightSidebarWidget::m_expandedWidth`,
    /// 175 px); Search and Stats open at 1.5 times, Script at 3 times.
    pub right_width: f32,
    pub display: DisplayOptions,
    /// True once the user picks a display mode by hand: the Settings "Default Display Stretch"
    /// then no longer overrides the current choice for newly opened images.
    #[serde(default)]
    pub display_mode_touched: bool,
    pub search: String,
    pub script_input: String,
    /// Active bottom tab of the Script panel (`ScriptConsoleWidget` South tabs).
    pub script_panel_tab: ScriptPanelTab,
    /// Content of the script console editor.
    pub js_editor: String,
    /// The Script Runner window that asked for a file to save its text to.
    pub script_runner_save: Option<u64>,
    /// Last loaded/saved script file: its file name shows in the status bar (TStar
    /// `m_statusLabel->setText(QFileInfo(path).fileName())` on Open/Save).
    pub js_status_file: Option<String>,
    pub pixel_info: String,
    pub status: String,
    /// MDI area size seen in the last frame.
    pub mdi_size: [f32; 2],
    pub next_window_id: u64,
    /// The console was opened by `showConsoleTemporarily` and collapses at `console_until`
    /// unless the pointer is over the sidebar.
    #[serde(default)]
    pub console_temp: bool,
    /// Time of the next check of the temporary console (TStar `m_tempConsoleTimer`).
    pub console_until: f64,
    /// Tool window and value key that receive the file chosen in a `BrowserMode::Pick` browser.
    #[serde(default)]
    pub pick_target: Option<(u64, String)>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            windows: Vec::new(),
            active: None,
            left_tab: None,
            left_width: 350.0,
            right_tab: None,
            right_width: 175.0,
            display: DisplayOptions::default(),
            display_mode_touched: false,
            search: String::new(),
            script_input: String::new(),
            script_panel_tab: ScriptPanelTab::Console,
            js_editor: String::new(),
            script_runner_save: None,
            js_status_file: None,
            pixel_info: String::new(),
            status: String::new(),
            mdi_size: [800.0, 600.0],
            next_window_id: 1,
            console_temp: false,
            console_until: 0.0,
            pick_target: None,
        }
    }
}

impl UiState {
    pub fn window(&self, id: u64) -> Option<&SubWindow> {
        self.windows.iter().find(|w| w.id == id)
    }

    pub fn window_mut(&mut self, id: u64) -> Option<&mut SubWindow> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    /// Bring a window to the top and make it active.
    pub fn activate(&mut self, id: u64) {
        if let Some(i) = self.windows.iter().position(|w| w.id == id) {
            let w = self.windows.remove(i);
            self.windows.push(w);
            self.active = Some(id);
        }
    }

    /// Document shown by the active window, or by the top-most image window.
    pub fn active_doc(&self) -> Option<u64> {
        let from = |w: &SubWindow| match &w.kind {
            WindowKind::Image { doc } => Some(*doc),
            WindowKind::Tool { target, .. } => *target,
            _ => None,
        };
        self.active
            .and_then(|a| self.window(a))
            .and_then(from)
            .or_else(|| self.windows.iter().rev().find_map(|w| if let WindowKind::Image { doc } = w.kind { Some(doc) } else { None }))
    }

    pub fn image_window_of(&self, doc: u64) -> Option<u64> {
        self.windows.iter().find(|w| w.kind == WindowKind::Image { doc }).map(|w| w.id)
    }

    /// Add a window cascaded like QMdiArea, returning its id.
    pub fn add_window(&mut self, title: impl Into<String>, kind: WindowKind, size: [f32; 2]) -> u64 {
        let id = self.next_window_id;
        self.next_window_id += 1;
        let index = self.windows.len() as i32;
        // TStar MainWindow::addImageWindow: the window opens centred on the MDI area (the
        // width clamp pair is its `winW = max(winW, 300)`, `winH = max(winH, 200)`), then a
        // cascade of step 25 shifts every later window; the batch lane cycles when the
        // vertical space runs out.
        // The 300 x 200 floor is the one of the image windows; a tool window keeps the size of its
        // dialog.
        let (win_w, win_h) =
            if matches!(kind, WindowKind::Image { .. }) { (size[0].max(300.0), size[1].max(200.0)) } else { (size[0], size[1]) };
        let (start_x, start_y) = (((self.mdi_size[0] - win_w) / 2.0).max(0.0), ((self.mdi_size[1] - win_h) / 2.0).max(0.0));
        let step = 25.0f32;
        let available = self.mdi_size[1] - win_h - start_y;
        let max_steps = (if available > 0.0 { (available / step) as i32 } else { 0 }).max(5);
        let cascade = index % (max_steps + 1);
        let batch = index / (max_steps + 1);
        let mut x = start_x + (cascade + batch) as f32 * step;
        let mut y = start_y + cascade as f32 * step;
        // Safety bounds (TStar clamps the origin so the window stays fully visible).
        x = x.min((self.mdi_size[0] - win_w).max(0.0));
        y = y.min((self.mdi_size[1] - win_h).max(0.0));
        let (w, h) = (win_w.min((self.mdi_size[0] - x - 10.0).max(200.0)), win_h.min((self.mdi_size[1] - y - 10.0).max(150.0)));
        self.windows.push(SubWindow {
            id,
            title: title.into(),
            kind,
            rect: [x, y, w, h],
            shaded: false,
            maximized: false,
            zoom: 1.0,
            pan: [0.0, 0.0],
            fit: true,
            linked: false,
        });
        self.active = Some(id);
        id
    }

    pub fn close_window(&mut self, id: u64) {
        self.windows.retain(|w| w.id != id);
        if self.active == Some(id) {
            self.active = self.windows.last().map(|w| w.id);
        }
    }

    /// Image windows, bottom to top.
    pub fn image_windows(&self) -> Vec<u64> {
        self.windows.iter().filter(|w| matches!(w.kind, WindowKind::Image { .. })).map(|w| w.id).collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn activation_reorders_and_state_roundtrips_json() {
        let mut s = UiState::default();
        let a = s.add_window("a", WindowKind::Image { doc: 1 }, [300.0, 200.0]);
        let b = s.add_window("b", WindowKind::Image { doc: 2 }, [300.0, 200.0]);
        assert_eq!(s.active, Some(b));
        s.activate(a);
        assert_eq!(s.windows.last().map(|w| w.id), Some(a));
        assert_eq!(s.active_doc(), Some(1));
        let j = serde_json::to_string(&s).unwrap();
        let back: UiState = serde_json::from_str(&j).unwrap();
        assert_eq!(back, s);
        s.close_window(a);
        assert_eq!(s.active, Some(b));
    }
}
