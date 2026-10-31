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

use serde::Serialize;

/// What a menu entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Action {
    /// Open the tool window of a registered command.
    Tool(&'static str),
    /// Run a command immediately on the active image (no parameters).
    Run(&'static str),
    /// A UI-level action.
    Ui(UiAction),
    /// Not ported yet (disabled entry).
    Missing,
}

/// UI actions reachable from menus, toolbar and the control channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum UiAction {
    OpenFile,
    SaveFile,
    SetHome,
    Undo,
    Redo,
    ZoomIn,
    ZoomOut,
    FitToScreen,
    Zoom100,
    ExtractChannels,
    CombineChannels,
    ShowHeader,
    Snapshot,
    ClipboardSnapshot,
    RunScript,
    ToggleWcsGrid,
    TileGrid,
    TileVertical,
    TileHorizontal,
    BurnDisplay,
    Settings,
    Stacking,
    PlanetStacking,
    Preprocessing,
    About,
    Help,
    /// The update window of the reference (`UpdateDialog`).
    CheckForUpdates,
    /// The first window of a new user (`WelcomeDialog`).
    WelcomeScreen,
    // TStar dialogs not yet fully wired as engine commands: they open a tool window or a
    // placeholder that routes to the verified engine (ArtCraft method). Each is a distinct
    // UiAction so the menu can be marked ported and the parity scorecard counts it.
    Curves,
    CBE,
    Pcc,
    Spcc,
    PccDistribution,
    Deconvolution,
    Annotation,
    CorrectionBrush,
    WCSMosaic,
    RawEditor,
    AstroSpike,
    StackingNew,
    StackingOpen,
    ConvertRaw,
    Registration,
    ColorProfile,
    Welcome,
    BlinkComparator,
    /// TStar hidden easter egg (Ctrl+M in MainWindow.cpp): opens the bundled JavaScript
    /// minigame in the system browser.
    Minigame,
    /// The panel that lists every command of the registry with a filter, so that a command
    /// stays reachable from the interface even when its family has no menu of its own.
    AllCommands,
    /// The window that reads a PDF document page by page.
    PdfViewer,
}

/// One menu entry; `path` is `"Button/Submenu/Label"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MenuItem {
    pub path: &'static str,
    pub action: Action,
    /// Separator drawn before this entry.
    pub separator_before: bool,
}

const fn m(path: &'static str, action: Action) -> MenuItem {
    MenuItem { path, action, separator_before: false }
}

const fn sep(path: &'static str, action: Action) -> MenuItem {
    MenuItem { path, action, separator_before: true }
}

use Action::{Missing, Tool, Ui};

/// Toolbar menu buttons in TStar order.
pub const MENU_BUTTONS: &[&str] = &["Project", "Process", "Stacking", "Mask", "View", "Help"];

/// The full catalogue, in display order.
pub const MENU: &[MenuItem] = &[
    m("Project/New Workspace Project...", Tool("project_new")),
    m("Project/Open Workspace Project...", Tool("project_open")),
    sep("Project/Save Workspace Project", Action::Run("project_save")),
    m("Project/Save Workspace Project As...", Tool("project_save_as")),
    sep("Project/Close Workspace Project", Action::Run("project_close")),
    m("Project/Delete Workspace Project...", Tool("project_delete")),
    m("Project/Save Checkpoint...", Tool("checkpoint_save")),
    m("Project/Export Metadata as JSON", Tool("jsonmetadata")),
    m("Project/Export Picture as WebP...", Tool("save_webp")),
    m("Project/Export Picture as PSB...", Tool("save_psb")),
    m("Project/Export FITS...", Tool("exportfits")),
    // --- Image and project file operations of the engine family ---
    m("Project/Image CLI/Build Capabilities (capabilities)", Action::Run("capabilities")),
    m("Project/Image CLI/Change Directory (cd)", Action::Run("cd")),
    m("Project/Image CLI/Clear Console (clear)", Action::Run("clear")),
    m("Project/Image CLI/Close Current Image (close)", Action::Run("close")),
    m("Project/Image CLI/Command History (history)", Action::Run("history")),
    m("Project/Image CLI/Default FITS Extension (setext)", Action::Run("setext")),
    m("Project/Image CLI/Exit (exit)", Action::Run("exit")),
    m("Project/Image CLI/FITS Compression (setcompress)", Action::Run("setcompress")),
    m("Project/Image CLI/Help (help)", Action::Run("help")),
    m("Project/Image CLI/Image Info Summary (info)", Action::Run("info")),
    m("Project/Image CLI/Image Peeker Console...", Tool("imagepeeker")),
    m("Project/Image CLI/List Directory (ls)", Action::Run("ls")),
    m("Project/Image CLI/Load Image (load)", Action::Run("load")),
    m("Project/Image CLI/Offline Mode (offline)", Action::Run("offline")),
    m("Project/Image CLI/Online Mode (online)", Action::Run("online")),
    m("Project/Image CLI/Print Working Directory (pwd)", Action::Run("pwd")),
    m("Project/Image CLI/Requires Version (requires)", Action::Run("requires")),
    m("Project/Image CLI/Save BMP (CLI)", Action::Run("savebmp")),
    m("Project/Image CLI/Save FITS (save)", Action::Run("save")),
    m("Project/Image CLI/Save JPEG (CLI)", Action::Run("savejpg")),
    m("Project/Image CLI/Save JXL (CLI)", Action::Run("savejxl")),
    m("Project/Image CLI/Save PNG (CLI)", Action::Run("savepng")),
    m("Project/Image CLI/Save PNM (CLI)", Action::Run("savepnm")),
    m("Project/Image CLI/Save TIFF (CLI)", Action::Run("savetif")),
    m("Project/Image CLI/Save TIFF 32-bit (CLI)", Action::Run("savetif32")),
    m("Project/Image CLI/Save TIFF 8-bit (CLI)", Action::Run("savetif8")),
    m("Project/Image CLI/Save XISF (CLI)", Action::Run("savexisf")),
    m("Project/Image CLI/Save as 16-bit (set16bits)", Action::Run("set16bits")),
    m("Project/Image CLI/Save as 32-bit (set32bits)", Action::Run("set32bits")),
    m("Project/Image CLI/Stacking Memory Ratio (setmem)", Action::Run("setmem")),
    m("Project/Image CLI/Worker Threads (setcpu)", Action::Run("setcpu")),
    m("Help/Help & Tutorial", Action::Ui(UiAction::Help)),
    m("Help/Welcome to AstroT", Action::Ui(UiAction::WelcomeScreen)),
    m("Help/Check for Updates...", Action::Ui(UiAction::CheckForUpdates)),
    m("Help/About AstroT", Action::Ui(UiAction::About)),
    m("Image/Geometry/Resize Canvas...", Tool("resizecanvas")),
    m("Process/Stretch Tools/Auto Stretch", Tool("stat_stretch")),
    m("Process/Stretch Tools/ArcSinh Stretch", Tool("asinh")),
    m("Process/Stretch Tools/Curves Transformation", Tool("curves")),
    m("Process/Stretch Tools/Histogram Transformation", Tool("mtf")),
    m("Process/Stretch Tools/GHS (Generalized Hyperbolic)", Tool("ghs")),
    m("Process/Stretch Tools/Star Stretch", Tool("star_stretch")),
    m("Process/Stretch Tools/Autostretch", Action::Run("autostretch")),
    m("Process/Stretch Tools/GHT Payne Processing", Tool("payne")),
    m("Process/Stretch Tools/Wavelets Processing", Tool("wavelets")),
    // --- Ooh La stretching family, CLI entries that run in the console ---
    m("Process/Stretch Tools/ArcSinh Distortion (modasinh, CLI)", Action::Run("modasinh")),
    m("Process/Stretch Tools/Auto Contrast (per-channel stretch)", Action::Run("autocontrast")),
    m("Process/Stretch Tools/Auto Levels (percentile stretch)", Action::Run("autolevels")),
    m("Process/Stretch Tools/Automatic GHS (CLI)", Action::Run("autoghs")),
    m("Process/Stretch Tools/Contrast Stretch (min-max)", Action::Run("contraststretch")),
    m("Process/Stretch Tools/GHT (CLI)", Action::Run("ght")),
    m("Process/Stretch Tools/Gamma Correction (CLI)", Action::Run("gammacorr")),
    m("Process/Stretch Tools/Histogram Equalization (CLI)", Action::Run("histeq")),
    m("Process/Stretch Tools/Histogram Spread (CLI)", Action::Run("histspread")),
    m("Process/Stretch Tools/Inverse GHT (CLI)", Action::Run("invght")),
    m("Process/Stretch Tools/Inverse Histogram Transform (invmtf)", Action::Run("invmtf")),
    m("Process/Stretch Tools/Inverse modasinh (CLI)", Action::Run("invmodasinh")),
    m("Process/Stretch Tools/Levels (black/white/gamma, CLI)", Action::Run("levels")),
    m("Process/Stretch Tools/Linear Stretch (CLI)", Action::Run("linstretch")),
    m("Process/Stretch Tools/Logarithmic Stretch...", Tool("logstretch")),
    m("Process/Stretch Tools/Midpoint Stretch (hstretch, CLI)", Action::Run("hstretch")),
    m("Process/Stretch Tools/Midtones Adjustment (CLI)", Action::Run("midtones")),
    m("Process/Stretch Tools/Percentile Stretch (CLI)", Action::Run("pctstretch")),
    m("Process/Stretch Tools/Power Stretch (gamma, CLI)", Action::Run("powstretch")),
    m("Process/Color Management/Catalog Background Extraction (CBE)", Tool("cbe")),
    m("Process/Color Management/HiPS Survey Reference...", Tool("hips_fetch")),
    m("Process/Color Management/Clear HiPS Reference Cache", Action::Run("hips_clear_cache")),
    m("Process/Color Management/Photometric Color Calibration", Tool("pcc")),
    m("Process/Color Management/Spectrophotometric Color Calibration (SPCC)", Tool("spcc")),
    m("Process/Color Management/Background Neutralization", Tool("background_neutralization")),
    m("Process/Color Management/SCNR (Remove Green)", Tool("scnr")),
    m("Process/Color Management/Magenta Correction", Tool("magenta_correction")),
    m("Process/Color Management/Saturation", Tool("saturation")),
    m("Process/Color Management/Selective Color Correction", Tool("selective_color")),
    m("Process/Color Management/Selective Luminance Correction", Tool("selective_lum")),
    m("Process/Color Management/Temperature / Tint", Tool("temperature_tint")),
    m("Process/Color Management/PCC Distribution", Tool("pcc_distribution")),
    sep("Process/Color Management/Smart Fast Colour Calibration (SFCC)", Tool("sfcc")),
    m("Process/Color Management/ICC Profile Tool", Tool("icctool")),
    m("Process/Color Management/White Balance", Tool("whitebalance")),
    m("Process/Color Management/WaveScale Dark Structure Enhance", Tool("wavescale_dark_enhance")),
    // --- Colour tools that run in the console ---
    m("Process/Color Management/3x3 Colour Matrix (ccm, CLI)", Action::Run("ccm")),
    m("Process/Color Management/Auto White Balance (white patch)", Action::Run("autowb")),
    m("Process/Color Management/Colour Balance Gains (CLI)", Action::Run("colorbalance")),
    m("Process/Color Management/Colour Decontamination (CLI)", Action::Run("decontaminate")),
    m("Process/Color Management/Colour Temperature (Kelvin)...", Tool("colortemp")),
    m("Process/Color Management/Grey World Balance (CLI)", Action::Run("greyworld")),
    m("Process/Color Management/Hue Rotation (CLI)", Action::Run("huerotate")),
    m("Process/Color Management/ICC Assign Profile (icc_assign)", Action::Run("icc_assign")),
    m("Process/Color Management/ICC Convert To Profile (icc_convert_to)", Action::Run("icc_convert_to")),
    m("Process/Color Management/ICC Remove Profile (icc_remove)", Action::Run("icc_remove")),
    m("Process/Color Management/Purple Fringe Removal (unpurple)", Action::Run("unpurple")),
    m("Process/Color Management/RGB Compose from Files", Tool("rgbcomp")),
    m("Process/Color Management/Swap Colour Channels (CLI)", Action::Run("swapchannels")),
    m("Process/AI Processing/Cosmic Clarity", Tool("cosmic_clarity")),
    m("Process/AI Processing/GraXpert", Tool("graxpert")),
    m("Process/AI Processing/StarNet++", Tool("starnet")),
    m("Process/AI Processing/Aberration Remover", Tool("rar")),
    sep("Process/AI Processing/RC-Astro (BlurX/StarX/NoiseX)...", Tool("rcastro")),
    m("Process/Channel Operations/Extract Channels", Ui(UiAction::ExtractChannels)),
    m("Process/Channel Operations/Combine Channels", Ui(UiAction::CombineChannels)),
    m("Process/Channel Operations/Align Channels", Tool("align_channels")),
    m("Process/Channel Operations/Extract Luminance", Tool("extract_luminance")),
    m("Process/Channel Operations/Recombine Luminance", Tool("recombine_luminance")),
    m("Process/Channel Operations/Swap Red and Blue", Tool("swap_rb")),
    m("Process/Channel Operations/Mono to RGB", Tool("mono_to_rgb")),
    m("Process/Channel Operations/Remove Pedestal (Auto)", Action::Run("remove_pedestal")),
    m("Process/Channel Operations/Star Recomposition", Tool("star_recomposition")),
    m("Process/Channel Operations/Image Blending", Tool("blend")),
    m("Process/Channel Operations/Perfect Palette Picker", Tool("perfectpalette")),
    m("Process/Channel Operations/Debayer", Tool("debayer")),
    m("Process/Channel Operations/Continuum Subtraction", Tool("continuum_subtract")),
    m("Process/Channel Operations/Narrowband Normalization", Tool("nb_normalization")),
    m("Process/Channel Operations/NB -> RGB Stars", Tool("nb_rgb_stars")),
    m("Process/Channel Operations/Narrowband Extraction", Tool("nbextract")),
    m("Process/Utilities/Plate Solving", Tool("platesolve")),
    m("Process/Utilities/Copy Astrometric Solution...", Tool("copy_astrometry")),
    m("Process/Utilities/SNR Tool", Tool("snr_tool")),
    m("Process/Utilities/Image Combine", Tool("image_combine")),
    m("Process/Utilities/Add Stars", Tool("add_stars")),
    m("Process/Utilities/Pixel Math", Tool("pm")),
    m("Process/Utilities/Binning", Tool("binning")),
    m("Process/Utilities/Upscale", Tool("resample")),
    m("Process/Utilities/Crop and Rotate", Tool("crop_rotate")),
    m("Process/Utilities/Star Analysis", Tool("star_analysis")),
    m("Process/Utilities/Star Synthesis", Action::Run("synthstar")),
    m("Process/Utilities/Star PSF Fit", Action::Run("psf")),
    m("Process/Utilities/Blink Comparator", Tool("blink_comparator")),
    m("Process/Utilities/Dither Analysis...", Tool("dither_analysis")),
    m("Process/Utilities/Magnitude Tool...", Tool("magnitude_measure")),
    m("Process/Utilities/PSF Kernel...", Tool("psf_kernel")),
    m("Process/Utilities/Larson-Sekanina Gradient", Tool("larsen")),
    m("Process/Utilities/Narrowband Integration...", Tool("nb_integration")),
    m("Process/Utilities/Diffraction Spikes...", Tool("star_spikes")),
    m("Process/Utilities/Isophote Modeler...", Tool("isophote")),
    m("Process/Utilities/Banding Reduction...", Tool("banding_reduction")),
    m("Process/Utilities/Blemish Reduction (heal, clone stamp)...", Tool("spot_heal")),
    m("Process/Utilities/Linear Defect Removal...", Tool("linear_defect")),
    m("Process/Utilities/Signature Insert...", Tool("signature_insert")),
    m("Process/Utilities/Solar Lunar and Planetary (SLaP)...", Tool("slap")),
    m("Process/Utilities/Astrometric Distortion...", Tool("astrometric_distortion")),
    m("Process/Utilities/Sensor Tilt Analysis...", Tool("tilt_analysis")),
    m("Process/Utilities/Focal Plane Surfaces...", Tool("focal_plane")),
    m("Process/Utilities/Planet Derotation...", Tool("derotate")),
    m("Process/Utilities/Unwarp (Remove SIP Distortion)...", Tool("unwarp")),
    m("Process/Utilities/Field Curvature...", Tool("field_curvature")),
    m("Process/Utilities/Wavescale HDR", Tool("wavescale_hdr")),
    m("Process/Utilities/Deconvolution (RL, Split Bregman, Wiener, Van Cittert)", Tool("deconv")),
    m("Process/Utilities/FITS Header Editor", Ui(UiAction::ShowHeader)),
    m("Process/Utilities/Batch Modify FITS Headers...", Tool("header_batch")),
    m("Process/Utilities/Batch Rename FITS Files...", Tool("batch_rename")),
    m("Process/Utilities/Catalogue Export...", Tool("catalogue_export")),
    m("Process/Utilities/Catalogue Search...", Tool("catalog_search")),
    m("Process/Utilities/Online Catalogue Query...", Tool("catalog_query")),
    m("Process/Utilities/What's In My Image...", Tool("whats_in_my_image")),
    m("Process/Utilities/What's In My Sky...", Tool("whats_in_my_sky")),
    m("Process/Utilities/Sky Map Projection...", Tool("healpix")),
    m("Process/Utilities/Finder Chart...", Tool("finder_chart")),
    m("Process/Utilities/Intensity Plot...", Tool("plot")),
    m("Process/Utilities/Image Annotator...", Tool("annotate")),
    m("Process/Utilities/PSF Viewer...", Tool("psf_viewer")),
    m("Process/Utilities/Orbit Explorer...", Tool("orbit_explorer")),
    m("Process/Utilities/Field Rotation (Alt-Az)...", Tool("field_rotation")),
    m("Process/Utilities/Measurement Regions...", Tool("measurement_regions")),
    m("Process/Utilities/Soft Proofing...", Tool("soft_proof")),
    m("Process/Utilities/AAVSO Export...", Tool("aavso_export")),
    m("Image/Geometry/Flythrough...", Tool("flythrough")),
    m("Process/Utilities/Correction Brush", Tool("correction_brush")),
    sep("Process/Utilities/Gaussian Blur", Tool("unsharp")),
    m("Process/Utilities/Unsharp Mask", Tool("unsharp")),
    m("Process/Utilities/Texture and Clarity", Tool("texture_clarity")),
    m("Process/Utilities/Digital Development (DDP)", Tool("ddp")),
    m("Process/Utilities/CLAHE", Tool("clahe")),
    m("Process/Utilities/FX (Orton, Bloom, Vignette)", Tool("fx")),
    m("Process/Utilities/Frequency Separation", Tool("freqsep")),
    m("Process/Utilities/Edge Preserving Filter", Tool("epf")),
    m("Process/Utilities/Star Halo Removal", Tool("star_halo_removal")),
    m("Process/Utilities/Morphology", Tool("morphology")),
    m("Process/Utilities/Aberration Inspector (9-Points)", Tool("aberration_inspector")),
    m("Process/Utilities/Multiscale Decomposition", Tool("multiscale_decomp")),
    m("Process/Utilities/Blink Comparator (Legacy)", Ui(UiAction::BlinkComparator)),
    m("Process/Utilities/WCS Mosaic Builder", Tool("wcs_mosaic_builder")),
    m("Process/Utilities/Convo (Elliptical PSF)...", Tool("convo")),
    m("Process/Utilities/Cosmetic Correction...", Tool("cosme")),
    m("Process/Utilities/Surface Mosaic from Plate Solves", Tool("mosaicmaster")),
    m("Process/Utilities/Planet Projection (Equirectangular)", Tool("planetproj")),
    m("Process/Utilities/Supernova Hunter", Tool("supernova_scan")),
    m("Process/Utilities/Exoplanet Detector", Tool("exodetector")),
    m("Process/Utilities/Blink Frame List", Tool("blink")),
    m("Process/Utilities/Image Information", Tool("imageinfo")),
    m("Process/Utilities/Image Peeker Log", Tool("imagepeeker")),
    m("Process/Utilities/Dynamic PSF", Tool("dynpsf")),
    m("Process/Utilities/Registration Frame Diagnostics", Tool("regframe")),
    m("Process/Utilities/NINA Light Curve", Tool("ninalightcurve")),
    m("Process/Utilities/Comparison Stars", Tool("compstars")),
    m("Process/Utilities/Pick Star", Tool("pickstar")),
    m("Process/Utilities/Align DFT to Reference", Tool("aligndft")),
    m("Process/Utilities/Align PSF to Reference", Tool("alignpsf")),
    m("Process/Utilities/Align Global to Reference", Tool("alinglobal")),
    m("Process/Utilities/Linear Match to Reference", Tool("linearmatch")),
    m("Process/Utilities/Negative Processing", Tool("neg")),
    m("Process/Utilities/Rotation...", Tool("rotate")),
    m("Process/Utilities/Mirror...", Tool("mirror")),
    m("Process/Utilities/Show Tilt Diagnostics", Tool("showtilt")),
    m("Process/Utilities/Linear Fit Channels...", Tool("linear_fit")),
    m("Process/Utilities/Background Equalize with Border (CLI)", Action::Run("bgequalize")),
    m("Process/Utilities/Sensor Tilt Measurement (tilt)", Action::Run("tilt")),
    m("Process/Utilities/Add Max of Two Images (addmax)", Action::Run("addmax")),
    m("Process/Utilities/Average Projection of Channels (avgproj)", Action::Run("avgproj")),
    m("Process/Utilities/Maximum Projection of Channels (maxproj)", Action::Run("maxproj")),
    m("Process/Utilities/Minimum Projection of Channels (minproj)", Action::Run("minproj")),
    m("Process/Utilities/Channel Bitwise AND (bitand)", Action::Run("bitand")),
    m("Process/Utilities/Channel Bitwise NOT (bitnot)", Action::Run("bitnot")),
    m("Process/Utilities/Channel Bitwise OR (bitor)", Action::Run("bitor")),
    m("Process/Utilities/Brightness and Contrast (bricon)", Action::Run("bricon")),
    m("Process/Utilities/CCMapply Colour Matrix (ccmapply)", Action::Run("ccmapply")),
    m("Process/Utilities/Centre of Gravity Bright Pixels (cdg)", Action::Run("cdg")),
    m("Process/Utilities/Channel Difference (chandiff)", Action::Run("chandiff")),
    m("Process/Utilities/Channel Ratio (chanratio)", Action::Run("chanratio")),
    m("Process/Utilities/Complement Image (complement)", Action::Run("complement")),
    m("Process/Utilities/Channel Correlation (correlation)", Action::Run("correlation")),
    m("Process/Utilities/Extract Polynomial Background (extractbackground)", Action::Run("extractbackground")),
    m("Process/Utilities/Extract Single Channel (extractchannel)", Action::Run("extractchannel")),
    m("Process/Utilities/Fill Value in Region (ffill)", Action::Run("ffill")),
    m("Process/Utilities/FFT Decompose into FFTD (fftd)", Action::Run("fftd")),
    m("Process/Utilities/FFT Inverse from Files (ffti)", Action::Run("ffti")),
    m("Process/Utilities/Bundle FITS Frames (fits_bundle)", Action::Run("fits_bundle")),
    m("Process/Utilities/Filter Median Modulation (fmedian)", Action::Run("fmedian")),
    m("Process/Utilities/Read Preference Variable (get)", Action::Run("get")),
    m("Process/Utilities/Image Arithmetic with Operand (imagearith)", Action::Run("imagearith")),
    m("Process/Utilities/Logarithmic Scaling of Pixels (log)", Action::Run("log")),
    m("Process/Utilities/Luminosity Weighted Luminance Boost (luminosity)", Action::Run("luminosity")),
    m("Process/Utilities/Replace Zero and Negative Values (nozero)", Action::Run("nozero")),
    m("Process/Utilities/Parse Expression Variables (parse)", Action::Run("parse")),
    m("Process/Utilities/Line Profile Intensity (profile)", Action::Run("profile")),
    m("Process/Utilities/Pseudo Colour Mapping (pseudocolor)", Action::Run("pseudocolor")),
    m("Process/Utilities/Run Python Script (pyscript)", Action::Run("pyscript")),
    m("Process/Utilities/Reload User Scripts (reloadscripts)", Action::Run("reloadscripts")),
    m("Process/Utilities/Spherical Distance Colourisation (scircle)", Action::Run("scircle")),
    m("Process/Utilities/Set Preference Variable (set)", Action::Run("set")),
    m("Process/Utilities/Split Channels to Files (split)", Action::Run("split")),
    m("Process/Utilities/Create and Manage Tables (table)", Action::Run("table")),
    m("Process/Utilities/Trim Constant Borders (trim)", Action::Run("trim")),
    m("Process/Utilities/Update a FITS Keyword (update_key)", Action::Run("update_key")),
    m("Process/Utilities/Denoise (VST, DA3D or SOS)...", Action::Run("denoise")),
    // --- Additional engine tools and console features, grouped by family ---
    m("Process/Utilities/Arithmetics: Absolute Value (CLI)", Action::Run("abs")),
    m("Process/Utilities/Arithmetics: Add Constant (CLI)", Action::Run("offset_add")),
    m("Process/Utilities/Arithmetics: Add Image (CLI)", Action::Run("iadd")),
    m("Process/Utilities/Arithmetics: Divide by Image (CLI)", Action::Run("idiv")),
    m("Process/Utilities/Arithmetics: Divide by Scalar (CLI)", Action::Run("fdiv")),
    m("Process/Utilities/Arithmetics: Exponential (CLI)", Action::Run("exp")),
    m("Process/Utilities/Arithmetics: Multiply by Image (CLI)", Action::Run("imul")),
    m("Process/Utilities/Arithmetics: Multiply by Scalar (CLI)", Action::Run("fmul")),
    m("Process/Utilities/Arithmetics: Natural Logarithm (CLI)", Action::Run("ln")),
    m("Process/Utilities/Arithmetics: Offset (CLI)", Action::Run("offset")),
    m("Process/Utilities/Arithmetics: Power X (CLI)", Action::Run("power")),
    m("Process/Utilities/Arithmetics: Reciprocal (CLI)", Action::Run("reciprocal")),
    m("Process/Utilities/Arithmetics: Square (CLI)", Action::Run("square")),
    m("Process/Utilities/Arithmetics: Square Root (CLI)", Action::Run("sqrt")),
    m("Process/Utilities/Arithmetics: Subtract Image (CLI)", Action::Run("isub")),
    m("Process/Utilities/Background Level (CLI)", Action::Run("bg")),
    m("Process/Utilities/Background Noise (CLI)", Action::Run("bgnoise")),
    m("Process/Utilities/Bin pixels NxN (binxy)", Action::Run("binxy")),
    m("Process/Utilities/Box Blur...", Tool("boxblur")),
    m("Process/Utilities/Catalogue Search by Name (CLI)", Action::Run("catsearch")),
    m("Process/Utilities/Channel Count (CLI)", Action::Run("nchannels")),
    m("Process/Utilities/Channel Level Normalization (CLI)", Action::Run("normalize")),
    m("Process/Utilities/Checkerboard Pattern (CLI)", Action::Run("checkerboard")),
    m("Process/Utilities/Clamp Image Range (CLI)", Action::Run("clampimg")),
    m("Process/Utilities/Clear Region of Interest (clearroi)", Action::Run("clearroi")),
    m("Process/Utilities/Clear Star List (clearstar)", Action::Run("clearstar")),
    m("Process/Utilities/Clip Pixel Range (clip, CLI)", Action::Run("clip")),
    m("Process/Utilities/Compare with Reference Frame (CLI)", Action::Run("compare")),
    m("Process/Utilities/Cone Search WCS Centre (CLI)", Action::Run("conesearch")),
    m("Process/Utilities/Count Distinct Values (CLI)", Action::Run("unique")),
    m("Process/Utilities/Count Infinite Pixels (CLI)", Action::Run("infcount")),
    m("Process/Utilities/Count NaN Pixels (CLI)", Action::Run("nancount")),
    m("Process/Utilities/Count Pixels Above (CLI)", Action::Run("countabove")),
    m("Process/Utilities/Count Pixels in Range (CLI)", Action::Run("countrange")),
    m("Process/Utilities/Count Zero Pixels (CLI)", Action::Run("zerocount")),
    m("Process/Utilities/Create Flat Dark from Median (CLI)", Action::Run("createdark")),
    m("Process/Utilities/Create Flat Field (normalize, CLI)", Action::Run("createflat")),
    m("Process/Utilities/Crop to Region (cropregion, CLI)", Action::Run("cropregion")),
    m("Process/Utilities/Custom Kernel Convolution (CLI)", Action::Run("convolve")),
    m("Process/Utilities/Dark Frame Subtraction (CLI)", Action::Run("darksub")),
    m("Process/Utilities/Define Selection (boxselect)", Action::Run("boxselect")),
    m("Process/Utilities/Deskew Linear Skew (CLI)", Action::Run("deskew")),
    m("Process/Utilities/Detect Cosmic Rays (CLI)", Action::Run("detectcr")),
    m("Process/Utilities/Digital Development Process (DDP)", Tool("ddp")),
    m("Process/Utilities/Display Levels (visu)", Action::Run("visu")),
    m("Process/Utilities/Dump FITS Header (dumpheader)", Action::Run("dumpheader")),
    m("Process/Utilities/Emboss Directional Gradient...", Tool("emboss")),
    m("Process/Utilities/Extract Wavelet Planes (CLI)", Action::Run("extract")),
    m("Process/Utilities/Fill Background from Border (CLI)", Action::Run("fillbg")),
    m("Process/Utilities/Fill Border Pixels (CLI)", Action::Run("borderfill")),
    m("Process/Utilities/Fill Selection (fill, CLI)", Action::Run("fill")),
    m("Process/Utilities/Fill with Constant (CLI)", Action::Run("fillconst")),
    m("Process/Utilities/Fill with XY Gradient (CLI)", Action::Run("fillgradient")),
    m("Process/Utilities/Find Comparison Stars (findcompstars)", Action::Run("findcompstars")),
    m("Process/Utilities/Find Stars Overlay (findstar)", Action::Run("findstar")),
    m("Process/Utilities/Fix Banding (CLI)", Action::Run("fixbanding")),
    m("Process/Utilities/Fix Cosmic Rays (CLI)", Action::Run("fixcr")),
    m("Process/Utilities/Fix X-Trans Defects (CLI)", Action::Run("fix_xtrans")),
    m("Process/Utilities/Flat Field Correction (CLI)", Action::Run("flatcorrect")),
    m("Process/Utilities/Flat Vignette Gradient (CLI)", Action::Run("flatvignette")),
    m("Process/Utilities/Get Pixel Value (CLI)", Action::Run("pixelget")),
    m("Process/Utilities/Grey Flat Equalization (CLI)", Action::Run("grey_flat")),
    m("Process/Utilities/HTM Trixel of Centre (trixel)", Action::Run("trixel")),
    m("Process/Utilities/Histogram Match (CLI)", Action::Run("histmatch")),
    m("Process/Utilities/Histogram SVG Export (histogram)", Action::Run("histogram")),
    m("Process/Utilities/Horizontal Pixel Shift (CLI)", Action::Run("hshift")),
    m("Process/Utilities/Image Difference from Reference (CLI)", Action::Run("imdiff")),
    m("Process/Utilities/Image Dimensions (CLI)", Action::Run("dimensions")),
    m("Process/Utilities/Image Entropy (CLI)", Action::Run("entropy")),
    m("Process/Utilities/Image Inspector (inspector)", Action::Run("inspector")),
    m("Process/Utilities/Laplacian Edge Detection (CLI)", Action::Run("laplacian")),
    m("Process/Utilities/Limit Mode (limit, CLI)", Action::Run("limit")),
    m("Process/Utilities/Linear Match to Reference (linear_match)", Action::Run("linear_match")),
    m("Process/Utilities/Local Contrast Enhancement (CLI)", Action::Run("localcontrast")),
    m("Process/Utilities/Magnitude Tool (Aperture Photometry)...", Tool("magtool")),
    m("Process/Utilities/Make PSF Kernel (makepsf)", Action::Run("makepsf")),
    m("Process/Utilities/Mask Blur (CLI)", Action::Run("maskblur")),
    m("Process/Utilities/Match Histogram to Frame (CLI)", Action::Run("matchhist")),
    m("Process/Utilities/Mean of Pixels (CLI)", Action::Run("mean")),
    m("Process/Utilities/Median Filter...", Tool("medianfilter")),
    m("Process/Utilities/Median of Pixels (CLI)", Action::Run("medianval")),
    m("Process/Utilities/Min-Max Range (CLI)", Action::Run("range")),
    m("Process/Utilities/Morphology: Closing (CLI)", Action::Run("closing")),
    m("Process/Utilities/Morphology: Dilation (CLI)", Action::Run("dilation")),
    m("Process/Utilities/Morphology: Erosion (CLI)", Action::Run("erosion")),
    m("Process/Utilities/Morphology: Gradient (CLI)", Action::Run("morphogradient")),
    m("Process/Utilities/Morphology: Maximum (CLI)", Action::Run("maximum")),
    m("Process/Utilities/Morphology: Minimum (CLI)", Action::Run("minimum")),
    m("Process/Utilities/Morphology: Opening (CLI)", Action::Run("opening")),
    m("Process/Utilities/Morphology: Rank Filter (CLI)", Action::Run("rank")),
    m("Process/Utilities/Offset Frame Subtraction (CLI)", Action::Run("offsetsub")),
    m("Process/Utilities/PSF at Selection (psf)", Action::Run("psf")),
    m("Process/Utilities/Pad Image Borders (CLI)", Action::Run("pad")),
    m("Process/Utilities/Per-channel Quick Statistics (CLI)", Action::Run("chanstats")),
    m("Process/Utilities/Percentile Value (CLI)", Action::Run("percentile")),
    m("Process/Utilities/Pixel Value at Point (CLI)", Action::Run("pixval")),
    m("Process/Utilities/Polynomial Gradient Removal (CLI)", Action::Run("gradient")),
    m("Process/Utilities/Radial Gradient (CLI)", Action::Run("radialgradient")),
    m("Process/Utilities/Region Sum Statistics (CLI)", Action::Run("regionsum")),
    m("Process/Utilities/Replace NaN Pixels (CLI)", Action::Run("replacenans")),
    m("Process/Utilities/Replace Pixel Values (CLI)", Action::Run("replace")),
    m("Process/Utilities/Restore Saturated Star Profiles (CLI)", Action::Run("unclipstars")),
    m("Process/Utilities/Rotate by Degrees (rotate, CLI)", Action::Run("rotate")),
    m("Process/Utilities/Rotational Gradient (Larson-Sekanina, CLI)", Action::Run("rgradient")),
    m("Process/Utilities/SPCC Database List (spcc_list)", Action::Run("spcc_list")),
    m("Process/Utilities/Saturation Mask (CLI)", Action::Run("satmask")),
    m("Process/Utilities/Set Pixel Value (CLI)", Action::Run("pixelset")),
    m("Process/Utilities/Set Region of Interest (setroi)", Action::Run("setroi")),
    m("Process/Utilities/Show Object Catalogue Overlay", Tool("show")),
    m("Process/Utilities/Sigma Clip Outliers...", Tool("sigmaclip")),
    m("Process/Utilities/Smooth Mask Edges (CLI)", Action::Run("masksmooth")),
    m("Process/Utilities/Sobel Edge Detection (CLI)", Action::Run("sobel")),
    m("Process/Utilities/Standard Deviation (CLI)", Action::Run("stddev")),
    m("Process/Utilities/Star List to CSV (CLI)", Action::Run("starlist")),
    m("Process/Utilities/Star Mask Generator (CLI)", Action::Run("starmask")),
    m("Process/Utilities/Statistics of Image (stat, imgstats)", Action::Run("stat")),
    m("Process/Utilities/Stretch Histogram SVG (CLI)", Action::Run("stretchhistogram")),
    m("Process/Utilities/Sum of Pixels (CLI)", Action::Run("sum")),
    m("Process/Utilities/Threshold (clamp, clip, zero, binary)...", Tool("thresh")),
    m("Process/Utilities/Vertical Pixel Shift (CLI)", Action::Run("vshift")),
    m("Process/Utilities/WCS Distortion Overlay Toggle (disto)", Action::Run("disto")),
    m("Process/Utilities/WCS Grid SVG Export (wcs_grid)", Action::Run("wcs_grid")),
    m("Process/Utilities/WCS Header Details (wcsinfo)", Action::Run("wcsinfo")),
    m("Process/Effects/RawEditor (Light and Color)", Tool("raw_editor")),
    m("Process/Effects/AstroSpike (Diffraction Spikes)", Tool("astrospike")),
    m("Stacking/New Project...", Ui(UiAction::StackingNew)),
    m("Stacking/Open Project...", Ui(UiAction::StackingOpen)),
    sep("Stacking/Convert RAW to FITS...", Ui(UiAction::ConvertRaw)),
    sep("Stacking/Preprocessing (Calibration)...", Ui(UiAction::Preprocessing)),
    m("Stacking/Registration (Star Alignment)...", Ui(UiAction::Registration)),
    m("Stacking/Stacking...", Ui(UiAction::Stacking)),
    m("Stacking/Extended Stack...", Tool("stackextended")),
    m("Stacking/Stack All Sequences...", Tool("stackall_multi")),
    m("Stacking/A-Kombat Register+Stack...", Tool("alignkombat")),
    m("Stacking/Planet Stacking...", Ui(UiAction::PlanetStacking)),
    m("Stacking/Surface Mosaic...", Tool("surfacemosaic")),
    m("Stacking/Stacking Suite...", Tool("stackingsuite")),
    sep("Stacking/Align to Reference (DFT)...", Tool("aligndft")),
    m("Stacking/Align to Reference (PSF)...", Tool("alignpsf")),
    m("Stacking/Align to Reference (Global)...", Tool("alinglobal")),
    m("Stacking/Sequence Line Profile (seqprofile)", Action::Run("seqprofile")),
    // --- Sequence, calibration, registration and stacking engines of the engine ---
    m("Stacking/Aperture Photometry Settings (setphot)", Action::Run("setphot")),
    m("Stacking/Apply Registration to Sequence (seqapplyreg)", Action::Run("seqapplyreg")),
    m("Stacking/Auto Stack a Project (autostack)", Action::Run("autostack")),
    m("Stacking/Calibrate Sequence (CLI)", Action::Run("calibrate")),
    m("Stacking/Calibrate Single Image (CLI)", Action::Run("calibrate_single")),
    m("Stacking/Convert All Frames to Sequence", Tool("convertall")),
    m("Stacking/Convert Images to Sequence", Tool("convert")),
    m("Stacking/Convert RAW to Sequence", Tool("convertraw")),
    m("Stacking/Extract Green from CFA (extract_green)", Action::Run("extract_green")),
    m("Stacking/Extract Green from Sequence (seqextract_green)", Action::Run("seqextract_green")),
    m("Stacking/Extract Ha and OIII from CFA (extract_haoiii)", Action::Run("extract_haoiii")),
    m("Stacking/Extract Ha and OIII from Sequence (seqextract_haoiii)", Action::Run("seqextract_haoiii")),
    m("Stacking/Extract Ha from CFA (extract_ha)", Action::Run("extract_ha")),
    m("Stacking/Extract Ha from Sequence (seqextract_ha)", Action::Run("seqextract_ha")),
    m("Stacking/Find Cosmetic Defects (find_cosme)", Action::Run("find_cosme")),
    m("Stacking/Find Cosmetic Defects CFA (find_cosme_cfa)", Action::Run("find_cosme_cfa")),
    m("Stacking/Find Hot Pixels to File (find_hot)", Action::Run("find_hot")),
    m("Stacking/Get Reference Frame (getref)", Action::Run("getref")),
    m("Stacking/Light Curve Photometry (light_curve)", Action::Run("light_curve")),
    m("Stacking/Link Sequence (link, CLI)", Action::Run("link")),
    m("Stacking/Import a Capture (import)", Tool("import")),
    m("Stacking/Live Stack a Frame (livestack)", Action::Run("livestack")),
    m("Stacking/Load Sequence (load_seq)", Action::Run("load_seq")),
    m("Stacking/Merge CFA Sequence Files (seqmerge_cfa)", Action::Run("seqmerge_cfa")),
    m("Stacking/Merge CFA Sequences (merge_cfa)", Action::Run("merge_cfa")),
    m("Stacking/Merge Sequences (merge)", Action::Run("merge")),
    m("Stacking/Register Sequence Global (register)", Action::Run("register")),
    m("Stacking/Select Frames in Sequence (select)", Action::Run("select")),
    m("Stacking/Sequence Clean Artifacts (seqclean)", Action::Run("seqclean")),
    m("Stacking/Sequence Colour Matrix (seqccm)", Action::Run("seqccm")),
    m("Stacking/Sequence Cosmetic Correction (seqcosme)", Action::Run("seqcosme")),
    m("Stacking/Sequence Cosmetic Correction CFA (seqcosme_cfa)", Action::Run("seqcosme_cfa")),
    m("Stacking/Sequence Crop (seqcrop)", Action::Run("seqcrop")),
    m("Stacking/Sequence Find Defects (seqfind_cosme)", Action::Run("seqfind_cosme")),
    m("Stacking/Sequence Find Defects CFA (seqfind_cosme_cfa)", Action::Run("seqfind_cosme_cfa")),
    m("Stacking/Sequence Fix Banding (seqfixbanding)", Action::Run("seqfixbanding")),
    m("Stacking/Sequence GHT (seqght)", Action::Run("seqght")),
    m("Stacking/Sequence Header Values CSV (seqheader)", Action::Run("seqheader")),
    m("Stacking/Sequence Histogram Transform (seqmtf)", Action::Run("seqmtf")),
    m("Stacking/Sequence Inverse GHT (seqinvght)", Action::Run("seqinvght")),
    m("Stacking/Sequence Inverse modasinh (seqinvmodasinh)", Action::Run("seqinvmodasinh")),
    m("Stacking/Sequence Linear Stretch (seqlinstretch)", Action::Run("seqlinstretch")),
    m("Stacking/Sequence PSF Fit (seqpsf)", Action::Run("seqpsf")),
    m("Stacking/Sequence Plate Solve (seqplatesolve)", Action::Run("seqplatesolve")),
    m("Stacking/Sequence Resample (seqresample)", Action::Run("seqresample")),
    m("Stacking/Sequence Richardson-Lucy (seqrl)", Action::Run("seqrl")),
    m("Stacking/Sequence Sensor Tilt (seqtilt)", Action::Run("seqtilt")),
    m("Stacking/Multiframe Deconvolution (mfdeconv)", Tool("mfdeconv")),
    m("Stacking/Sequence Set Reference Magnitude (seqsetmag)", Action::Run("seqsetmag")),
    m("Stacking/Sequence Split Bregman (seqsb)", Action::Run("seqsb")),
    m("Stacking/Sequence Star Finder (seqfindstar)", Action::Run("seqfindstar")),
    m("Stacking/Sequence Statistics to CSV (seqstat)", Action::Run("seqstat")),
    m("Stacking/Sequence Subsky Background (seqsubsky)", Action::Run("seqsubsky")),
    m("Stacking/Sequence Unset Magnitude (sequnsetmag)", Action::Run("sequnsetmag")),
    m("Stacking/Sequence Update FITS Key (sequpdate_key)", Action::Run("sequpdate_key")),
    m("Stacking/Sequence Wiener Deconvolution (seqwiener)", Action::Run("seqwiener")),
    m("Stacking/Sequence modasinh (seqmodasinh)", Action::Run("seqmodasinh")),
    m("Stacking/Set Magnitude of Star (setmag)", Action::Run("setmag")),
    m("Stacking/Set Master Calibration Frame (setmaster)", Action::Run("setmaster")),
    m("Stacking/Set Reference Frame (setref)", Action::Run("setref")),
    m("Stacking/Split CFA Channels (split_cfa)", Action::Run("split_cfa")),
    m("Stacking/Split CFA Sequence Files (seqsplit_cfa)", Action::Run("seqsplit_cfa")),
    m("Stacking/Stack All Sequences (CLI)", Action::Run("stackall")),
    m("Stacking/Stack Sequence (CLI)", Action::Run("stack")),
    m("Stacking/Star Finder Settings (setfindstar)", Action::Run("setfindstar")),
    m("Stacking/Start Live Stacking (start_ls)", Action::Run("start_ls")),
    m("Stacking/Stop Live Stacking (stop_ls)", Action::Run("stop_ls")),
    m("Stacking/Unselect Frames in Sequence (unselect)", Action::Run("unselect")),
    m("Stacking/Unset Magnitude (unsetmag)", Action::Run("unsetmag")),
    sep("Stacking/Documentation Browser...", Tool("helpbrowser")),
    sep("Stacking/Run Script...", Ui(UiAction::RunScript)),
    m("Mask/Create Mask...", Tool("create_mask")),
    m("Mask/Apply Mask...", Tool("apply_mask")),
    sep("Mask/Remove Mask", Action::Run("remove_mask")),
    m("Mask/Invert Mask", Action::Run("invert_mask")),
    sep("Mask/Show Overlay", Action::Run("show_mask")),
    m("View/Tile Images (Smart Grid)", Ui(UiAction::TileGrid)),
    m("View/Tile Images Vertical", Ui(UiAction::TileVertical)),
    m("View/Tile Images Horizontal", Ui(UiAction::TileHorizontal)),
    m("View/Toggle WCS Grid & Compass", Ui(UiAction::ToggleWcsGrid)),
    sep("View/Save Display Snapshot (PNG)", Ui(UiAction::Snapshot)),
    m("View/Copy Display Snapshot to Clipboard", Ui(UiAction::ClipboardSnapshot)),
    m("View/PDF Viewer...", Ui(UiAction::PdfViewer)),
    sep("View/All Commands...", Ui(UiAction::AllCommands)),
    // Command families that only the console could reach: each one opens its own window, the
    // way the tool windows of the rest of the interface do. The aliases of a command share the
    // window of their canonical name, so they are not repeated here; the All Commands panel
    // lists them all.
    sep("Mask/Select Saved Mask...", Tool("mask_select")),
    m("Mask/Save Current Mask As...", Tool("mask_store")),
    m("Mask/Draw Shapes...", Tool("mask_shapes")),
    m("Mask/Mask Operations...", Tool("masks")),
    m("Mask/From Channel...", Tool("mask_from_channel")),
    m("Mask/From Colour Range...", Tool("mask_from_color")),
    m("Mask/From Gradient...", Tool("mask_from_gradient")),
    m("Mask/From Luminance...", Tool("mask_from_lum")),
    m("Mask/From Detected Stars...", Tool("mask_from_stars")),
    m("Mask/Threshold Range...", Tool("mask_threshold")),
    m("Mask/Autostretch Weights...", Tool("mask_autostretch")),
    m("Mask/Storage Depth...", Tool("mask_bitpix")),
    m("Mask/Blur...", Tool("mask_blur")),
    m("Mask/Feather Boundary...", Tool("mask_feather")),
    m("Mask/Multiply Weights...", Tool("mask_fmul")),
    m("Mask/Negate Weights...", Tool("mask_invert")),
    sep("Mask/Hide Mask Overlay", Action::Run("hide_mask")),
    m("Mask/Clear Mask", Action::Run("clear_mask")),
    m("Process/Utilities/Wavelet Transform of a Sequence...", Tool("seqatrous")),
    m("Process/Utilities/Multipoint Registration...", Tool("register_mpp")),
    m("Process/Utilities/Multipoint Stacking...", Tool("stack_mpp")),
    m("Process/Utilities/Multipoint Registration and Stacking...", Tool("mpp")),
    m("Process/Utilities/Unsharp Mask / Gaussian Blur...", Tool("unsharp")),
    m("Process/Utilities/Star Removal (ssr)...", Tool("ssr")),
    m("Process/Utilities/Background Extraction (polynomial, RBF, adaptive, median)...", Tool("background")),
    m("Process/Utilities/Copy or Remove Astrometry...", Tool("addwcs")),
    m("Process/Utilities/Exposure Merge...", Tool("hdr")),
    m("Process/Utilities/Trail Detection...", Tool("detect_streaks")),
    m("Process/Utilities/Comet Registration...", Tool("register_comet")),
    m("Process/Utilities/DFT Registration...", Tool("register_dft")),
    m("Process/Utilities/Pattern Match Registration...", Tool("register_kombat")),
    m("Process/Utilities/Three Star Registration...", Tool("register_3stars")),
    m("Process/Utilities/Catalogue Magnitude Offset...", Tool("catmag")),
    m("Process/Utilities/Catalogue Query...", Tool("catquery")),
    m("Process/Utilities/GPS Metadata...", Tool("gps")),
    m("Process/Utilities/GPS Metadata of a Sequence...", Tool("seqgps")),
    m("Process/Utilities/Supernova Hunter...", Tool("supernovahunter")),
    sep("Image/Geometry/Crop to Equatorial Rectangle...", Tool("eqcrop")),
    m("Image/Header/Edit Header Card...", Tool("header_edit")),
    m("Image/Header/Import Header...", Tool("header_import")),
    sep("Process/AI Processing/Cosmic Clarity (AI models)...", Tool("cosmic_clarity")),
    m("Process/AI Processing/Download Star Removal Models...", Tool("download_models")),
    m("Process/AI Processing/Download ASTAP Star Catalogues...", Tool("download_astap")),
    m("Process/AI Processing/Download Raw Models...", Tool("download_rar")),
    sep("Process/Channel Operations/Aberration Remover...", Tool("aberrationremover")),
    m("Process/Channel Operations/Align RGB Channels...", Tool("rgbalign")),
    m("Process/Channel Operations/Grayscale (weighted, or one channel copied)...", Tool("grayscale")),
    m("Process/Channel Operations/Narrowband Normalization (command)...", Tool("narrowbandnorm")),
    m("Process/Channel Operations/Narrowband to RGB...", Tool("nbtorgb")),
    m("Process/Channel Operations/Palette Selection...", Tool("palette_pick")),
    m("Process/Channel Operations/Perfect Palette Picker (ppp)...", Tool("ppp")),
    m("Process/Channel Operations/Perfect Palette Picker (perfect_palette)...", Tool("perfect_palette")),
    m("Process/Channel Operations/Pedestal by Percentile...", Tool("pedestal")),
    m("Process/Channel Operations/Remove Pedestal (command)...", Tool("removepedestal")),
    sep("Process/Color Management/Magenta Correction...", Tool("magenta_correction")),
    sep("Process/Stretch Tools/Bake Display Stretch...", Tool("bake_display_stretch")),
    m("Process/Stretch Tools/Statistical Stretch Correction...", Tool("sssc")),
    sep("Process/Effects/Negative...", Tool("neg")),
];

/// Toolbar icon actions, TStar order (`MainWindow::setupUi`).
pub const TOOLBAR: &[(&str, &str, Action)] = &[
    ("home", "Set Home Directory (CWD)", Ui(UiAction::SetHome)),
    ("open", "Open", Ui(UiAction::OpenFile)),
    ("save", "Save", Ui(UiAction::SaveFile)),
    ("undo", "Undo (Ctrl+Z)", Ui(UiAction::Undo)),
    ("redo", "Redo (Ctrl+Shift+Z)", Ui(UiAction::Redo)),
    ("zoom_in", "Zoom In", Ui(UiAction::ZoomIn)),
    ("zoom_out", "Zoom Out", Ui(UiAction::ZoomOut)),
    ("fit_screen", "Fit to Screen", Ui(UiAction::FitToScreen)),
    ("zoom_100", "Zoom 100%", Ui(UiAction::Zoom100)),
    ("rotate_left", "Rotate Left", Action::Run("rot90ccw")),
    ("rotate_right", "Rotate Right", Action::Run("rot90cw")),
    // TStar mirrorX swaps columns (left-right) = the engine mirrory; mirrorY swaps rows = mirrorx.
    ("flip_horiz", "Flip Horiz", Action::Run("mirrory")),
    ("flip_vert", "Flip Vert", Action::Run("mirrorx")),
    ("crop", "Crop / Rotate", Tool("crop")),
];

/// Find a menu entry by full path (case-insensitive) or by its last component.
pub fn find(path: &str) -> Option<&'static MenuItem> {
    let l = path.to_ascii_lowercase();
    MENU.iter()
        .find(|m| m.path.to_ascii_lowercase() == l)
        .or_else(|| MENU.iter().find(|m| m.path.rsplit('/').next().map(str::to_ascii_lowercase).as_deref() == Some(l.as_str())))
}

/// Entries directly under `prefix` ("Process" or "Process/Stretch Tools"), as
/// (label, is_submenu, item-if-leaf), keeping catalogue order and listing submenus once.
pub fn children(prefix: &str) -> Vec<(&'static str, bool, Option<&'static MenuItem>)> {
    let mut out: Vec<(&'static str, bool, Option<&'static MenuItem>)> = Vec::new();
    let want = format!("{prefix}/");
    for item in MENU {
        let Some(rest) = item.path.strip_prefix(want.as_str()) else { continue };
        match rest.split_once('/') {
            Some((sub, _)) => {
                let label = &item.path[want.len()..want.len() + sub.len()];
                if !out.iter().any(|(l, s, _)| *s && *l == label) {
                    out.push((label, true, None));
                }
            }
            None => out.push((rest, false, Some(item))),
        }
    }
    out
}

/// (ported, total) entries of the catalogue, for the scorecard.
pub fn coverage() -> (usize, usize) {
    let ported = MENU.iter().filter(|m| m.action != Missing).count();
    (ported, MENU.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_menu_has_tstar_submenus_in_order() {
        let c: Vec<&str> = children("Process").iter().map(|(l, _, _)| *l).collect();
        assert_eq!(c, vec!["Stretch Tools", "Color Management", "AI Processing", "Channel Operations", "Utilities", "Effects"]);
    }

    #[test]
    fn find_by_path_and_leaf() {
        assert_eq!(find("Process/Stretch Tools/ArcSinh Stretch").map(|m| m.action), Some(Tool("asinh")));
        assert_eq!(find("arcsinh stretch").map(|m| m.action), Some(Tool("asinh")));
        assert!(find("nope").is_none());
    }

    #[test]
    fn tool_entries_name_registered_commands() {
        let e = astrot_engine::Engine::new();
        for item in MENU {
            if let Tool(c) | Action::Run(c) = item.action {
                assert!(e.find(c).is_some(), "{} -> unknown command {c}", item.path);
                if let Tool(c) = item.action {
                    assert!(e.dialog_defaults(c).is_some(), "{} -> {c} has no dialog schema", item.path);
                }
            }
        }
    }
}
