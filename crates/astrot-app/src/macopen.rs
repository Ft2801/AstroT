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
//! The files macOS hands to AstroT: a double click in the Finder, Open With, a file dropped on the
//! icon in the Dock.
//!
//! macOS sends them to the delegate of the application, which the window toolkit owns and which
//! answers only the start and the end of the application. Just before the launch finishes (before
//! the first files arrive), `application:openURLs:` is added to the class of that delegate; the
//! paths wait in a queue until the window takes them, whether the application was already running
//! or was started by the file.

use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};

use block2::RcBlock;
use eframe::egui;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplication, NSApplicationWillFinishLaunchingNotification};
use objc2_foundation::{NSArray, NSNotification, NSNotificationCenter, NSURL};

static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The files of the command line: AppKit hands them to `application:openURLs:` as well, and the
/// application already opens them from its arguments.
static ARGUMENTS: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();

/// Watch for the launch of the application; call it before the event loop runs, with the files
/// of the command line.
pub fn install(files: &[String]) {
    if let Ok(mut args) = ARGUMENTS.lock() {
        *args = files.iter().filter_map(|f| std::fs::canonicalize(f).ok()).collect();
    }
    let block = RcBlock::new(|_note: NonNull<NSNotification>| add_open_urls());
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the name is the AppKit constant, no object filters the notification, and the block
    // runs on the main thread that posts it. The observer lives as long as the application.
    #[allow(unsafe_code)]
    let observer = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(NSApplicationWillFinishLaunchingNotification), None, None, &block)
    };
    std::mem::forget(observer);
}

/// The context of the window, repainted when files arrive while AstroT runs.
pub fn set_context(ctx: egui::Context) {
    let _ = CONTEXT.set(ctx);
}

/// The files that arrived since the last call.
pub fn take() -> Vec<String> {
    OPENED.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
}

fn add_open_urls() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(delegate) = NSApplication::sharedApplication(mtm).delegate() else { return };
    // SAFETY: a protocol object is an Objective-C object.
    #[allow(unsafe_code)]
    let object: &AnyObject = unsafe { &*(objc2::rc::Retained::as_ptr(&delegate).cast::<AnyObject>()) };
    let class: *const AnyClass = object.class();
    let method = open_urls as unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut NSArray<NSURL>);
    // SAFETY: the function has the signature of `application:openURLs:` ("v@:@@": no result, the
    // receiver, the selector, the application and the array of URLs). `class_addMethod` leaves a
    // method the class already has untouched.
    #[allow(unsafe_code)]
    unsafe {
        let imp: Imp =
            std::mem::transmute::<unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut NSArray<NSURL>), Imp>(method);
        objc2::ffi::class_addMethod(class.cast_mut(), sel!(application:openURLs:), imp, c"v@:@@".as_ptr());
    }
}

#[allow(unsafe_code)]
unsafe extern "C-unwind" fn open_urls(_this: *mut AnyObject, _cmd: Sel, _app: *mut AnyObject, urls: *mut NSArray<NSURL>) {
    // SAFETY: AppKit passes a valid array of URLs, alive for the duration of the call.
    let Some(urls) = (unsafe { urls.as_ref() }) else { return };
    let mut paths: Vec<String> = (0..urls.count()).filter_map(|i| urls.objectAtIndex(i).path()).map(|p| p.to_string()).collect();
    // a file of the command line is opened once, by the application; the same file opened again
    // later (from the Finder) passes, as its argument is used up here
    if let Ok(mut args) = ARGUMENTS.lock() {
        paths.retain(|p| {
            let Ok(c) = std::fs::canonicalize(p) else { return true };
            let Some(at) = args.iter().position(|a| *a == c) else { return true };
            args.remove(at);
            false
        });
    }
    if let Ok(mut queue) = OPENED.lock() {
        queue.extend(paths);
    }
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}
