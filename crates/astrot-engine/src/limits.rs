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
// -----------------------------------------------------------------------------
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------

//! The time limits of the long operations: the external AI and solver processes and the large
//! downloads (models, star databases, updates). The limits are on by default, with deadlines
//! chosen to be generous for a slow computer or a slow connection; the preference
//! `core.no_time_limits` set to `1` removes them for the person who wants to wait without a
//! deadline. The engine publishes the preference before every command, the runners read it here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The engine preference: `1` / `true` / `on` / `yes` removes the limits; absent or anything
/// else keeps them.
pub const PREF: &str = "core.no_time_limits";

/// The default before the preference is published: the limits are on, so a command that hangs
/// cannot hold the process (and the interface behind it) without a deadline.
static NO_LIMITS: AtomicBool = AtomicBool::new(false);

/// The whole-transfer limit of a download without limits (the connection itself keeps its own
/// short limit, so a server that does not answer is still reported at once).
const UNLIMITED_TRANSFER: Duration = Duration::from_secs(24 * 3600);

/// Whether a value of [`PREF`] removes the limits.
pub fn removes_limits(value: Option<&str>) -> bool {
    matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("1" | "true" | "on" | "yes"))
}

/// Publishes the preference of an engine (called before every command).
pub fn publish(prefs: &std::collections::BTreeMap<String, String>) {
    NO_LIMITS.store(removes_limits(prefs.get(PREF).map(String::as_str)), Ordering::Relaxed);
}

/// Whether the long operations run without a time limit.
pub fn no_time_limits() -> bool {
    NO_LIMITS.load(Ordering::Relaxed)
}

/// The deadline of a process that may run `limit`: `None` when the limits are removed, and
/// never shorter than [`FLOOR`] otherwise.
pub fn process_limit(limit: Duration) -> Option<Duration> {
    (!no_time_limits()).then(|| FLOOR.max(limit))
}

/// The whole-transfer limit of a download that may take `limit`.
pub fn transfer_limit(limit: Duration) -> Duration {
    if no_time_limits() { UNLIMITED_TRANSFER.max(limit) } else { FLOOR.max(limit) }
}

/// The shortest deadline a long operation ever gets while the limits are on: the per-operation
/// values of the runners are tuned for a fast machine, and a slow one legitimately needs more.
/// A command that wants a shorter deadline (a probe, a handshake) does not go through
/// [`process_limit`] at all.
pub const FLOOR: Duration = Duration::from_secs(30 * 60);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preference_and_the_limits_agree() {
        // The parser alone: the limits stay unless the value says yes.
        assert!(!removes_limits(None));
        for v in ["0", "false", "OFF", " no ", ""] {
            assert!(!removes_limits(Some(v)), "{v}");
        }
        for v in ["1", "true", "ON", " yes "] {
            assert!(removes_limits(Some(v)), "{v}");
        }
        // The published state (one test, so the static is never flipped under another test that
        // reads it): the default keeps the limits, the preference set to 1 removes them.
        publish(&std::collections::BTreeMap::new());
        assert!(!no_time_limits(), "an absent preference must keep the limits");
        // The per-operation values stay, but never below the floor of a long operation.
        assert_eq!(process_limit(Duration::from_secs(5)), Some(FLOOR));
        assert_eq!(process_limit(Duration::from_secs(3600)), Some(Duration::from_secs(3600)));
        assert_eq!(transfer_limit(Duration::from_secs(5)), FLOOR);
        assert_eq!(transfer_limit(Duration::from_secs(3600)), Duration::from_secs(3600));
        let mut prefs = std::collections::BTreeMap::new();
        prefs.insert(PREF.to_string(), "1".to_string());
        publish(&prefs);
        assert!(no_time_limits());
        assert!(process_limit(Duration::from_secs(5)).is_none());
        assert_eq!(transfer_limit(Duration::from_secs(5)), UNLIMITED_TRANSFER.max(Duration::from_secs(5)));
        // Leave the static as it was found, for the other tests of the crate.
        publish(&std::collections::BTreeMap::new());
    }
}
