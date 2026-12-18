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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------
//! The Edit menu of macOS while a file dialog is open.
//!
//! Select All, Copy, Paste and the other editing keys of a file panel are the key equivalents of
//! the menu bar: without an Edit menu Command-A reaches nothing. The menu is there only while the
//! panel is open, so that in the window of AstroT the same keys keep their own meaning.

use objc2::runtime::Sel;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

/// Marks the item of the menu bar, to find it again when the panel closes.
const TAG: isize = 0x0045_4449;

/// Adds the Edit menu to the menu bar (`open`), or takes it away.
pub fn panel(open: bool) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let Some(bar) = app.mainMenu() else { return };
    if let Some(item) = bar.itemWithTag(TAG) {
        bar.removeItem(&item);
    }
    if !open {
        return;
    }
    let t = astrot_ui::l10n::t;
    let menu = NSMenu::new(mtm);
    menu.setTitle(&NSString::from_str(t("Edit")));
    let command = NSEventModifierFlags::Command;
    let rows: [(&str, Sel, &str, NSEventModifierFlags); 6] = [
        ("Undo", sel!(undo:), "z", command),
        ("Redo", sel!(redo:), "z", command | NSEventModifierFlags::Shift),
        ("Cut", sel!(cut:), "x", command),
        ("Copy", sel!(copy:), "c", command),
        ("Paste", sel!(paste:), "v", command),
        ("Select All", sel!(selectAll:), "a", command),
    ];
    for (title, action, key, flags) in rows {
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(t(title)));
        item.setKeyEquivalent(&NSString::from_str(key));
        item.setKeyEquivalentModifierMask(flags);
        // Without a target the action goes to the view that has the focus, in the panel.
        // SAFETY: the selectors are the standard editing actions of AppKit, which take the
        // sender as their only argument.
        #[allow(unsafe_code)]
        unsafe {
            item.setAction(Some(action));
        }
        menu.addItem(&item);
    }
    let item = NSMenuItem::new(mtm);
    item.setTag(TAG);
    item.setSubmenu(Some(&menu));
    bar.addItem(&item);
}
