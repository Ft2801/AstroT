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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------

//! The time limits of the long operations: the external AI and solver processes and the large
//! downloads (models, star databases, updates). A slow computer or a slow connection can need
//! far more than any fixed limit, so by default there is none; the preference
//! `core.no_time_limits` set to `0` brings the limits back. The engine publishes the preference
//! before every command, the runners read it here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The engine preference: absent or anything but `0` / `false` / `off` / `no` means no limit.
pub const PREF: &str = "core.no_time_limits";

static NO_LIMITS: AtomicBool = AtomicBool::new(true);

/// The whole-transfer limit of a download without limits (the connection itself keeps its own
/// short limit, so a server that does not answer is still reported at once).
const UNLIMITED_TRANSFER: Duration = Duration::from_secs(24 * 3600);

/// Whether a value of [`PREF`] removes the limits.
pub fn removes_limits(value: Option<&str>) -> bool {
    !matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "false" | "off" | "no"))
}

/// Publishes the preference of an engine (called before every command).
pub fn publish(prefs: &std::collections::BTreeMap<String, String>) {
    NO_LIMITS.store(removes_limits(prefs.get(PREF).map(String::as_str)), Ordering::Relaxed);
}

/// Whether the long operations run without a time limit.
pub fn no_time_limits() -> bool {
    NO_LIMITS.load(Ordering::Relaxed)
}

/// The deadline of a process that may run `limit`: `None` when the limits are removed.
pub fn process_limit(limit: Duration) -> Option<Duration> {
    (!no_time_limits()).then_some(limit)
}

/// The whole-transfer limit of a download that may take `limit`.
pub fn transfer_limit(limit: Duration) -> Duration {
    if no_time_limits() { UNLIMITED_TRANSFER.max(limit) } else { limit }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preference_removes_the_limits_unless_it_says_no() {
        assert!(removes_limits(None));
        assert!(removes_limits(Some("1")));
        assert!(removes_limits(Some("true")));
        for v in ["0", "false", "OFF", " no "] {
            assert!(!removes_limits(Some(v)), "{v}");
        }
    }
}
