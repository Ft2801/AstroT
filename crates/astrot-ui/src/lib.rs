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

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The policy above is about production code: a test that cannot fail loudly is not a test,
// so the unit tests of this crate may unwrap, expect, panic and mark unreachable arms.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable, clippy::approx_constant))]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

pub mod about;
mod aiask;
pub mod anim;
pub mod animexport;
pub mod app;
pub mod assets;
pub mod batchwin;
#[cfg(test)]
mod behaviour_tests;
pub mod bgcanvas;
mod bundles;
mod catalog_overlay;
pub mod combine;
pub mod compare;
mod continuumjob;
pub mod control;
mod control_tips;
mod control_tips_data;
mod cosmicask;
pub mod darkmask;
pub mod defectcanvas;
pub mod derotime;
pub mod dialogs;
pub mod distplot;
mod docview;
pub mod filedlg;
pub mod ghsdialog;
mod help_manual;
mod historyedit;
mod histplot;
mod isophoteview;
pub mod jsconsole;
pub mod jsconsole_data;
pub mod l10n;
mod l10n_engine;
mod l10n_extra;
mod l10n_manual;
mod l10n_scan;
pub(crate) mod l10n_tables;
mod l10n_ui;
mod lightcurvewin;
pub mod linejobs;
mod livestack;
pub mod loader;
pub mod maskcanvas;
mod masters;
pub mod mdi;
pub mod menus;
mod movingwin;
pub mod msgbox;
mod nbwin;
pub mod nights;
mod periodwin;
mod solarwin;
pub mod surfacemosaic;
mod tooltip_data;
mod tooltips;
pub mod viewcolor;
pub mod viewzoom;
pub mod webexport;
mod windowjobs;
use astrot_par as parx;
mod acquisition_ui;
mod aligncorners;
mod ditherpanel;
mod examples;
mod film;
mod first_steps;
pub mod gpu;
mod opticsview;
pub mod pdfviewer;
mod projectjob;
mod psfpanel;
pub mod qt;
mod recent;
mod recovery;
mod regioncanvas;
pub mod resmon;
pub mod scriptrunner;
mod seqtools;
pub mod session;
pub mod settings;
pub mod snapshot;
mod sortframes;
mod space;
mod spectralview;
pub mod splash;
mod stack_advice;
mod start_panel;
pub mod state;
pub mod states;
pub mod theme;
pub mod tool_guide;
pub mod tstar_dialogs;
pub mod updates_ui;
pub mod widgets;
mod workspace;

pub use app::AstroTApp;
pub use control::{Dispatch, HostRequest, Request, Response};
pub use dialogs::save_file_accept;
pub use snapshot::{Headless, Rgba};

#[cfg(test)]
mod tooltip_probe;
mod window_size_probe;
