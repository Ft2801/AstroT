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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera).
// -----------------------------------------------------------------------------

//! The opacity of the whole window, title bar and borders of the system included, as
//! `QWidget::setWindowOpacity` sets it: on Windows the window becomes a layered window and its
//! alpha is set, and the style is dropped again at full opacity. Elsewhere nothing is done and
//! the caller fades what it paints instead, from transparent and back to it.

use raw_window_handle::HasWindowHandle;

/// Sets the opacity (0 to 1) of the window of `handle`; false when the platform has no window
/// opacity, so the caller fades the painted content itself.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn set_window_opacity(handle: &impl HasWindowHandle, opacity: f32) -> bool {
    use raw_window_handle::RawWindowHandle;
    type Hwnd = *mut core::ffi::c_void;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_LAYERED: isize = 0x0008_0000;
    const LWA_ALPHA: u32 = 0x2;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongPtrW(window: Hwnd, index: i32) -> isize;
        fn SetWindowLongPtrW(window: Hwnd, index: i32, value: isize) -> isize;
        fn SetLayeredWindowAttributes(window: Hwnd, key: u32, alpha: u8, flags: u32) -> i32;
    }
    let Ok(h) = handle.window_handle() else { return false };
    let RawWindowHandle::Win32(w) = h.as_raw() else { return false };
    let hwnd = w.hwnd.get() as Hwnd;
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    // SAFETY: `hwnd` is the live window of this frame, given by the windowing layer; the calls
    // only read and set its extended style and its layered alpha.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        // A window back to full opacity drops the layered style, so it is composed as before.
        if alpha == u8::MAX {
            if style & WS_EX_LAYERED != 0 {
                SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !WS_EX_LAYERED);
            }
            return true;
        }
        if style & WS_EX_LAYERED == 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED);
        }
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA) != 0
    }
}

/// Sets the opacity (0 to 1) of the window of `handle`; false when the platform has no window
/// opacity, so the caller fades the painted content itself.
#[cfg(not(windows))]
pub fn set_window_opacity(_handle: &impl HasWindowHandle, _opacity: f32) -> bool {
    false
}
