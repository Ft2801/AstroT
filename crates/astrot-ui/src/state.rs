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

use astrot_stretch::display::DisplayOptions;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Left sidebar panels (`SidebarWidget`: Console, Header, History).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeftTab {
    Console,
    Header,
    History,
}

/// Right sidebar panels (`RightSidebarWidget`: Previews, Search, Stats, Script).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RightTab {
    Previews,
    Search,
    Stats,
    Script,
}

/// Bottom tab of the right-sidebar Script panel (`ScriptConsoleWidget`'s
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
    /// Load a JavaScript script into the script console editor (`Open` button of
    /// `ScriptConsoleWidget`, filter `*.js`).
    JsEdit,
    /// Save the script console editor content as a `.js` file (`Save` button).
    JsSave,
    /// Pick a folder for a row of a tool window whose key ends in `_dir`.
    PickDir,
    /// Pick several files for a list of a tool window whose key ends in `_files`.
    PickMany,
    /// Pick a file already on disk for a file row of a tool window (the mono frames of a
    /// composition, the file a command reads). `pick_target` says which row receives it.
    Pick,
    /// Choose where a file row of a tool window writes (the save dialog).
    PickSave,
    /// Open Workspace Project (`*.astrotproj`).
    ProjectOpen,
    /// Save Workspace Project As (`*.astrotproj`).
    ProjectSave,
    /// The folder searched for the source images of a project that moved.
    ProjectRelink,
}

/// What a sub-window shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WindowKind {
    /// An image document.
    /// `LivePreviewDialog` (MaskGenerationDialog "Generate Preview"): a small dialog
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
    /// A command tool window (the reference dialogs are embedded as tool sub-windows).
    Tool {
        command: String,
        target: Option<u64>,
        values: Value,
        preview: bool,
    },
    /// Built-in file browser (the reference uses native file dialogs).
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
    /// `Save Options` dialog (MainWindow.cpp:2310): after the Save As path
    /// is chosen, the format row plus the Bit Depth combo
    /// (FITS/XISF/TIFF: 32-bit Float, 32-bit Integer, 16-bit Integer, 8-bit Integer;
    /// PNG: 16/8; JPG: 8) with the disabled "Burn Annotations" checkbox. AstroT adds
    /// a "16-bit Float" entry for XISF at the owner's request (the reference has none).
    SaveOptions {
        doc: u64,
        path: String,
        ext: String,
        depth_idx: usize,
        burn: bool,
    },
    /// Channel combination (`ChannelCombinationDialog`), of open images and files.
    Combine(Box<crate::combine::CombineForm>),
    /// `StackingDialog` ("Image Stacking").
    Stacking(Box<crate::seqtools::StackingForm>),
    /// `PreprocessingDialog` ("Image Calibration").
    Preprocessing(Box<crate::seqtools::PrepForm>),
    /// `RegistrationDialog` ("Image Registration").
    Registration(Box<crate::seqtools::RegisterForm>),
    /// `ScriptDialog` ("Script Runner").
    ScriptRunner(Box<crate::scriptrunner::ScriptRunnerForm>),
    /// `ScriptBrowserDialog`: the list of the scripts, their preview, Edit and Run.
    ScriptBrowser(Box<crate::scriptrunner::ScriptBrowserForm>),
    /// The reference `LiveStackWindow`: the watched folder, the masters and the running stack.
    LiveStack(Box<crate::livestack::LiveStackForm>),
    /// The reference Function Bundles, View Bundles and Workflow Assistant, in one window.
    Bundles(Box<crate::bundles::BundlesForm>),
    /// Two open images on one canvas: swipe, side by side or their difference.
    Compare(Box<crate::compare::CompareForm>),
    /// The Export Animation window.
    AnimExport(Box<crate::animexport::AnimForm>),
    /// The Export for the Web window.
    WebExport(Box<crate::webexport::WebForm>),
    /// The panels of the Moon or of the Sun joined in one image.
    SurfaceMosaic(Box<crate::surfacemosaic::SurfaceForm>),
    /// The Batch Processing window: the same steps on every image of a folder.
    Batch(Box<crate::batchwin::BatchForm>),
    /// The Multi-Night Stacking window: a folder for each night, one stack of all.
    Nights(Box<crate::nights::NightsForm>),
    /// The Sort Frames window: the images of a folder divided for the scripts.
    SortFrames(Box<crate::sortframes::SortForm>),
    /// The Light Curve window: a star measured over the images of a folder.
    LightCurve(Box<crate::lightcurvewin::LightForm>),
    /// The asteroids and comets that are in the active image.
    Solar(Box<crate::solarwin::SolarForm>),
    /// The asteroids and comets that move over the images of a night.
    Moving(Box<crate::movingwin::MovingForm>),
    /// The period of a light curve.
    Period(Box<crate::periodwin::PeriodForm>),
    /// SPCC Spectral Viewer plotting the selected SED, filter, and sensor QE curves.
    SpectralViewer(Box<crate::spectralview::SpectralViewerState>),
    /// Isophote Viewer plotting the intensity, ellipticity and position-angle profiles of a fit.
    IsophoteViewer(Box<crate::isophoteview::IsophoteViewerState>),
    /// Planet stacking window: the multipoint engine of the discs (`planetarystacker`).
    PlanetStacking(Box<crate::seqtools::PlanetForm>),
    /// The summary of the frames of the last stack, as a text to copy.
    Acquisition {
        text: String,
    },
    /// `AboutDialog`.
    About,
    /// `HelpDialog`.
    Help,
    /// `WelcomeDialog`: the first window of a new user, with the setup steps and the
    /// quick start (`src/dialogs/WelcomeDialog.cpp`).
    Welcome,
    /// `UpdateDialog`: what the release feed says about the running build, and the download of
    /// the package of this platform (`src/dialogs/UpdateDialog.cpp`).
    Update,
    /// `SettingsDialog` (two columns, Cancel/OK); the boxed draft is edited and only
    /// applied on OK, like the Qt dialog's accept/reject.
    Settings {
        draft: Box<crate::settings::AppSettings>,
    },
}

/// One MDI sub-window (`CustomMdiSubWindow`).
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
    /// The view follows the pan and zoom of the other linked views (the reference LINKED strip).
    #[serde(default)]
    pub linked: bool,
    /// Width, height and maximized state of the window before it was shaded (the reference
    /// `m_originalWidth`, `m_originalHeight`, `m_wasMaximized`).
    #[serde(default)]
    pub shade_restore: Option<(f32, f32, bool)>,
    /// The display of this view (the reference keeps the mode, the target median, the linked channels,
    /// the channel view, the inversion and the false colour on each `ImageViewer`); the toolbar
    /// shows the one of the active view in [`UiState::display`].
    #[serde(default)]
    pub display: Option<DisplayOptions>,
}

/// Width of a shaded window (`1.5 * FixedUI::minShadedWidth`).
pub const SHADED_WIDTH: f32 = 450.0;
/// The most of the height of the workspace a window takes when it opens or follows its rows.
pub const MAX_HEIGHT: f32 = 0.95;

/// Whole interface state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiState {
    /// Z-order: last is on top.
    pub windows: Vec<SubWindow>,
    pub active: Option<u64>,
    /// Panel of the expanded left sidebar (`None`: collapsed).
    pub left_tab: Option<LeftTab>,
    /// Content width of the expanded left sidebar (`SidebarWidget::m_expandedWidth`,
    /// 350 px, 100..800 with the resize handle).
    pub left_width: f32,
    /// Panel of the expanded right sidebar (`None`: collapsed).
    pub right_tab: Option<RightTab>,
    /// Base content width of the right sidebar (`RightSidebarWidget::m_expandedWidth`,
    /// 175 px); Search and Stats open at 1.5 times, Script at 3 times.
    pub right_width: f32,
    pub display: DisplayOptions,
    /// The image window whose display [`UiState::display`] holds (the last active view).
    #[serde(default)]
    pub display_owner: Option<u64>,
    /// The AutoStretch curves every image is shown with, and the name of the image they come from.
    #[serde(skip)]
    pub stretch_lock: Option<([astrot_stretch::mtf::MtfParams; 3], String)>,
    /// The values of the tools that remember them per view (`m_ghsStates`,
    /// `m_curvesStates`, `m_satStates`, `m_tempTintStates`), by command and document.
    #[serde(skip)]
    pub tool_states: std::collections::HashMap<(String, u64), Value>,
    /// The tool windows that turned to another image since the interface last looked, with the
    /// image each one left.
    #[serde(skip)]
    pub retargeted: Vec<(u64, Option<u64>)>,
    /// True once the user picks a display mode by hand: the Settings "Default Display Stretch"
    /// then no longer overrides the current choice for newly opened images.
    #[serde(default)]
    pub display_mode_touched: bool,
    pub search: String,
    /// Active bottom tab of the Script panel (`ScriptConsoleWidget` South tabs).
    pub script_panel_tab: ScriptPanelTab,
    /// Content of the script console editor.
    pub js_editor: String,
    /// The Script Runner window that asked for a file to save its text to.
    pub script_runner_save: Option<u64>,
    /// Last loaded/saved script file: its file name shows in the status bar (the reference
    /// `m_statusLabel->setText(QFileInfo(path).fileName())` on Open/Save).
    pub js_status_file: Option<String>,
    pub pixel_info: String,
    /// MDI area size seen in the last frame.
    pub mdi_size: [f32; 2],
    pub next_window_id: u64,
    /// The console was opened by `showConsoleTemporarily` and collapses at `console_until`
    /// unless the pointer is over the sidebar.
    #[serde(default)]
    pub console_temp: bool,
    /// Time of the next check of the temporary console (`m_tempConsoleTimer`).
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
            display_owner: None,
            stretch_lock: None,
            tool_states: std::collections::HashMap::new(),
            retargeted: Vec::new(),
            display_mode_touched: false,
            search: String::new(),
            script_panel_tab: ScriptPanelTab::Console,
            js_editor: String::new(),
            script_runner_save: None,
            js_status_file: None,
            pixel_info: String::new(),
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
            self.raise_tool_windows();
            self.follow_view(id);
        }
    }

    /// `subWindowActivated` for an image view: the toolbar takes the display of the view
    /// (the one it leaves keeps its own), and the open tools turn to it.
    fn follow_view(&mut self, id: u64) {
        let Some(WindowKind::Image { doc }) = self.window(id).map(|w| w.kind.clone()) else { return };
        if self.display_owner == Some(id) {
            return;
        }
        if let Some(prev) = self.display_owner {
            let shown = self.display;
            if let Some(w) = self.window_mut(prev) {
                w.display = Some(shown);
            }
        }
        match self.window(id).and_then(|w| w.display) {
            Some(d) => self.display = d,
            None => {
                let shown = self.display;
                if let Some(w) = self.window_mut(id) {
                    w.display = Some(shown);
                }
            }
        }
        self.display_owner = Some(id);
        self.retarget_tools(doc);
    }

    /// The display a view is drawn with: the toolbar one for the active view, its own otherwise.
    pub fn display_of(&self, id: u64) -> DisplayOptions {
        if self.display_owner == Some(id) {
            return self.shown();
        }
        self.with_lock(self.window(id).and_then(|w| w.display).unwrap_or(self.display))
    }

    /// The display of the active view, with the locked stretch when there is one.
    pub fn shown(&self) -> DisplayOptions {
        self.with_lock(self.display)
    }

    fn with_lock(&self, display: DisplayOptions) -> DisplayOptions {
        DisplayOptions { lock: self.stretch_lock.as_ref().map(|l| l.0), ..display }
    }

    /// Every open tool turns to the active view (`setViewer` / `setTarget` in
    /// `subWindowActivated`): the preview and the Apply act on the image selected last, not on
    /// the one the tool opened on. The four tools that keep their values per view swap them.
    /// The tools that turned are listed in [`UiState::retargeted`], for the interface to drop
    /// what it kept of the previous image (preview, canvases, applied results).
    fn retarget_tools(&mut self, doc: u64) {
        const KEEP: [&str; 4] = ["ghs", "curves", "saturation", "temperature_tint"];
        let mut states = std::mem::take(&mut self.tool_states);
        for w in &mut self.windows {
            let WindowKind::Tool { command, target, values, .. } = &mut w.kind else { continue };
            if *target == Some(doc) {
                continue;
            }
            if KEEP.contains(&command.as_str()) {
                if let Some(old) = *target {
                    states.insert((command.clone(), old), values.clone());
                }
                if let Some(saved) = states.get(&(command.clone(), doc)) {
                    *values = saved.clone();
                } else if let Some(map) = values.as_object_mut() {
                    // a rectangle drawn on the image that is left
                    map.remove("sel_rect");
                }
            }
            let left = target.replace(doc);
            self.retargeted.push((w.id, left));
        }
        self.tool_states = states;
    }

    /// `subWindowActivated` step 0.1: every tool window is raised above the image views
    /// whenever the active window changes, so a tool never goes behind the image it works on.
    pub fn raise_tool_windows(&mut self) {
        let (images, tools): (Vec<SubWindow>, Vec<SubWindow>) =
            std::mem::take(&mut self.windows).into_iter().partition(|w| matches!(w.kind, WindowKind::Image { .. }));
        self.windows = images;
        self.windows.extend(tools);
    }

    /// Whether a window is drawn as the one in use: the active window, and the image the tools
    /// work on, which stays marked while one of them is active.
    pub fn in_use(&self, id: u64) -> bool {
        self.active == Some(id) || self.display_owner == Some(id)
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
    /// A window that sat in the middle of the workspace at its size `before` stays there at the
    /// size it now has (a dialog fitting its rows); one placed elsewhere keeps its place.
    pub fn keep_centred(&mut self, id: u64, before: [f32; 4]) {
        let [mdi_w, mdi_h] = self.mdi_size;
        let Some(w) = self.window_mut(id) else { return };
        if w.maximized || mdi_w <= 0.0 || mdi_h <= 0.0 {
            return;
        }
        let centred = (before[0] - ((mdi_w - before[2]) / 2.0).max(0.0)).abs() <= 2.0
            && (before[1] - ((mdi_h - before[3]) / 2.0).max(0.0)).abs() <= 2.0;
        if centred {
            w.rect[0] = ((mdi_w - w.rect[2]) / 2.0).max(0.0).floor();
            w.rect[1] = ((mdi_h - w.rect[3]) / 2.0).max(0.0).floor();
        }
    }

    pub fn add_window(&mut self, title: impl Into<String>, kind: WindowKind, size: [f32; 2]) -> u64 {
        let id = self.next_window_id;
        self.next_window_id += 1;
        let index = self.windows.len() as i32;
        // The reference MainWindow::addImageWindow: the window opens centred on the MDI area (the
        // width clamp pair is its `winW = max(winW, 300)`, `winH = max(winH, 200)`), then a
        // cascade of step 25 shifts every later window; the batch lane cycles when the
        // vertical space runs out.
        // The 300 x 200 floor is the one of the image windows; a tool window keeps the size of its
        // dialog.
        let (win_w, win_h) =
            if matches!(kind, WindowKind::Image { .. }) { (size[0].max(300.0), size[1].max(200.0)) } else { (size[0], size[1]) };
        // No window opens larger than its share of the workspace (small screens, 150-200 % scaling):
        // the windows scroll what they cannot show.
        let (win_w, win_h) = if self.mdi_size[0] > 0.0 && self.mdi_size[1] > 0.0 {
            (win_w.min((self.mdi_size[0] * 0.9).floor()), win_h.min((self.mdi_size[1] * MAX_HEIGHT).floor()))
        } else {
            (win_w, win_h)
        };
        let (start_x, start_y) = (((self.mdi_size[0] - win_w) / 2.0).max(0.0), ((self.mdi_size[1] - win_h) / 2.0).max(0.0));
        // The image windows cascade; a tool or a dialog always opens in the middle.
        let step = if matches!(kind, WindowKind::Image { .. }) { 25.0f32 } else { 0.0 };
        let available = self.mdi_size[1] - win_h - start_y;
        let max_steps = (if available > 0.0 && step > 0.0 { (available / step) as i32 } else { 0 }).clamp(5, 10_000);
        let cascade = index % (max_steps + 1);
        let batch = index / (max_steps + 1);
        let mut x = start_x + (cascade + batch) as f32 * step;
        let mut y = start_y + cascade as f32 * step;
        // Safety bounds (the reference clamps the origin so the window stays fully visible).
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
            shade_restore: None,
            display: None,
        });
        self.active = Some(id);
        self.raise_tool_windows();
        self.follow_view(id);
        id
    }

    /// `CustomMdiSubWindow::toggleShade`: a shaded window keeps only its title bar,
    /// 450 px wide about its old centre; unshading gives back the size (or the maximized state)
    /// it had.
    pub fn toggle_shade(&mut self, id: u64) {
        let Some(w) = self.window_mut(id) else { return };
        let centre = w.rect[0] + w.rect[2] / 2.0;
        if w.shaded {
            w.shaded = false;
            let (width, height, was_max) = w.shade_restore.take().unwrap_or((w.rect[2], w.rect[3], false));
            w.rect[2] = width;
            w.rect[3] = height;
            w.rect[0] = centre - width / 2.0;
            w.maximized = was_max;
        } else {
            w.shade_restore = Some((w.rect[2], w.rect[3], w.maximized));
            w.shaded = true;
            w.maximized = false;
            w.rect[2] = SHADED_WIDTH;
            w.rect[0] = centre - SHADED_WIDTH / 2.0;
        }
    }

    /// The maximize button of the reference's title bar: maximizes or restores; a shaded window is
    /// unshaded first (its button is hidden, but the action also comes from the menus).
    pub fn toggle_maximize(&mut self, id: u64) {
        let Some(w) = self.window_mut(id) else { return };
        if w.shaded {
            w.shaded = false;
            if let Some((width, height, _)) = w.shade_restore.take() {
                let centre = w.rect[0] + w.rect[2] / 2.0;
                w.rect[2] = width;
                w.rect[3] = height;
                w.rect[0] = centre - width / 2.0;
            }
            w.maximized = true;
            return;
        }
        w.maximized = !w.maximized;
    }

    pub fn close_window(&mut self, id: u64) {
        let closed_doc = self.window(id).and_then(|w| if let WindowKind::Image { doc } = w.kind { Some(doc) } else { None });
        self.windows.retain(|w| w.id != id);
        if self.display_owner == Some(id) {
            self.display_owner = None;
        }
        if self.active == Some(id) {
            self.active = self.windows.last().map(|w| w.id);
        }
        // The tools of an image that is no longer shown turn to the top-most image left, or to
        // none.
        if let Some(doc) = closed_doc.filter(|d| self.image_window_of(*d).is_none()) {
            let next =
                self.windows.iter().rev().find_map(|w| if let WindowKind::Image { doc } = w.kind { Some((w.id, doc)) } else { None });
            match next {
                Some((win, _)) => self.follow_view(win),
                None => {
                    for w in &mut self.windows {
                        if let WindowKind::Tool { target, .. } = &mut w.kind
                            && *target == Some(doc)
                        {
                            *target = None;
                            self.retargeted.push((w.id, Some(doc)));
                        }
                    }
                }
            }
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

    #[test]
    fn each_view_keeps_its_display_and_the_tools_follow_the_active_one() {
        use astrot_stretch::display::DisplayMode;
        let mut s = UiState::default();
        let a = s.add_window("a", WindowKind::Image { doc: 1 }, [300.0, 200.0]);
        s.display.mode = DisplayMode::Log;
        let b = s.add_window("b", WindowKind::Image { doc: 2 }, [300.0, 200.0]);
        s.display.mode = DisplayMode::Linear;
        assert_eq!(s.display_of(a).mode, DisplayMode::Log, "the view left behind keeps its display");
        s.activate(a);
        assert_eq!(s.display.mode, DisplayMode::Log, "the toolbar shows the display of the active view");
        assert_eq!(s.display_of(b).mode, DisplayMode::Linear);
        s.stretch_lock = Some((Default::default(), "a".into()));
        assert!(s.display_of(a).lock.is_some() && s.display_of(b).lock.is_some(), "the lock reaches every view");
        s.stretch_lock = None;
        assert!(s.shown().lock.is_none());
        let tool = s.add_window(
            "GHS",
            WindowKind::Tool { command: "ghs".into(), target: Some(1), values: serde_json::json!({"d": 2.0}), preview: false },
            [300.0, 200.0],
        );
        assert!(s.in_use(tool) && s.in_use(a) && !s.in_use(b), "the tool and its image are both marked");
        s.activate(b);
        assert!(s.in_use(b) && !s.in_use(a));
        let target = |s: &UiState| match &s.window(tool).unwrap().kind {
            WindowKind::Tool { target, values, .. } => (*target, values.clone()),
            _ => unreachable!(),
        };
        assert_eq!(target(&s).0, Some(2), "the tool turns to the active view");
        if let WindowKind::Tool { values, .. } = &mut s.window_mut(tool).unwrap().kind {
            values["d"] = serde_json::json!(5.0);
        }
        s.activate(a);
        assert_eq!(target(&s), (Some(1), serde_json::json!({"d": 2.0})), "GHS gives back the values of the view");
    }

    #[test]
    fn tool_windows_stay_above_the_images() {
        let mut s = UiState::default();
        let a = s.add_window("a", WindowKind::Image { doc: 1 }, [300.0, 200.0]);
        let tool = s.add_window("Tool", WindowKind::About, [300.0, 200.0]);
        s.activate(a);
        assert_eq!(s.active, Some(a));
        assert_eq!(s.windows.last().map(|w| w.id), Some(tool));
    }

    #[test]
    fn shading_keeps_the_title_bar_and_gives_back_the_size() {
        let mut s = UiState::default();
        let a = s.add_window("a", WindowKind::Image { doc: 1 }, [600.0, 400.0]);
        let before = s.window(a).unwrap().rect;
        s.toggle_shade(a);
        let w = s.window(a).unwrap();
        assert!(w.shaded);
        assert_eq!(w.rect[2], SHADED_WIDTH);
        assert!((w.rect[0] + w.rect[2] / 2.0 - (before[0] + before[2] / 2.0)).abs() < 1e-3);
        s.toggle_shade(a);
        assert_eq!(s.window(a).unwrap().rect, before);
    }
}
