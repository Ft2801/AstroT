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
//
// This file follows the ArtCraft method as recorded by Fabio Tempera (Ft2801),
// Copyright (C) 2026, licensed under GPL-3.0.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The policy above is about TStar: a test that cannot fail loudly is not a test,
// so the unit tests of this crate may unwrap, expect, panic and mark unreachable arms.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable, clippy::approx_constant))]

pub mod about;
pub mod app;
pub mod assets;
pub mod bgcanvas;
pub mod control;
pub mod darkmask;
pub mod defectcanvas;
pub mod dialogs;
pub mod distplot;
pub mod ghsdialog;
pub mod jsconsole;
pub mod jsconsole_data;
pub mod l10n;
mod l10n_extra;
pub(crate) mod l10n_tables;
pub mod maskcanvas;
pub mod mdi;
pub mod menus;
pub mod pdfviewer;
pub mod peekerpanel;
pub mod resmon;
pub mod seqtools;
pub mod session;
pub mod settings;
pub mod snapshot;
pub mod spikecanvas;
pub mod splash;
pub mod state;
pub mod theme;
pub mod updates_ui;
pub mod widgets;

pub use app::AstroTApp;
pub use control::{Dispatch, HostRequest, Request, Response};
pub use dialogs::save_file_accept;
pub use snapshot::{Headless, Rgba};
