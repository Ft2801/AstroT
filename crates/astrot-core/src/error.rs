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
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use std::path::PathBuf;

/// Result alias used by all the AstroT crates.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// The single error type of the AstroT engine.
///
/// Every variant carries enough context to be shown to the user verbatim:
/// the UI and the script runner never need to inspect anything else.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid image dimensions {width}x{height}x{channels}: {reason}")]
    InvalidDimensions { width: usize, height: usize, channels: usize, reason: &'static str },

    #[error("invalid parameter `{name}`: {reason}")]
    InvalidParameter { name: String, reason: String },

    #[error("operation `{op}` is not supported for this image: {reason}")]
    Unsupported { op: String, reason: String },

    #[error("I/O error on {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },

    #[error("I/O error: {0}")]
    IoBare(#[from] std::io::Error),

    #[error("malformed {format} data: {reason}")]
    Format { format: &'static str, reason: String },

    #[error("unknown command `{0}`")]
    UnknownCommand(String),

    #[error("script error at line {line}: {reason}")]
    Script { line: usize, reason: String },

    #[error("no image is loaded")]
    NoImage,

    #[error("operation cancelled")]
    Cancelled,

    /// A panic was caught at a command or import/export boundary (bug: please report).
    #[error("internal error in `{op}` (recovered, the image was not modified): {message}")]
    Internal { op: String, message: String },

    /// A failure whose text is its whole explanation, as the reference application logs it
    /// (used where the reference aborts with a message and no argument or I/O context).
    #[error("{0}")]
    Message(String),
}

/// Run `f`, converting a panic into [`Error::Internal`] (the "never crash" boundary used
/// around command dispatch and file import/export).
pub fn catch_panic<T>(op: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(payload) if payload.is::<crate::stop::Stopped>() => Err(Error::Cancelled),
        Err(payload) => {
            let message = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic".to_string());
            Err(Error::Internal { op: op.to_string(), message })
        }
    }
}

impl Error {
    /// Convenience constructor for parameter validation errors.
    pub fn param(name: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::InvalidParameter { name: name.into(), reason: crate::paths::in_line(&reason.into()).into_owned() }
    }

    /// Convenience constructor for a failure that is explained by its message alone.
    pub fn message(text: impl Into<String>) -> Self {
        Self::Message(crate::paths::in_line(&text.into()).into_owned())
    }

    /// Convenience constructor for malformed-file errors.
    pub fn format(format: &'static str, reason: impl Into<String>) -> Self {
        Self::Format { format, reason: reason.into() }
    }

    /// Convenience constructor for unsupported-operation errors.
    pub fn unsupported(op: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::Unsupported { op: op.into(), reason: reason.into() }
    }

    /// Attach a path to an I/O error.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: crate::paths::native(&path.into()), source }
    }
}
