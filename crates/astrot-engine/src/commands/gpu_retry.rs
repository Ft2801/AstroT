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

/// Both errors are retained when an accelerator attempt and a CPU retry fail.
#[derive(Debug)]
pub(super) enum Failure<E> {
    Single(E),
    Both { gpu: E, cpu: E },
}

/// Run once on the requested device, then at most once on CPU. The caller is
/// responsible for clearing partial output and for reporting a successful retry. An error that is
/// the `stop` of the user ends it there.
pub(super) fn attempt<T, E>(
    gpu: bool,
    stop: impl Fn(&E) -> bool,
    mut run: impl FnMut(bool) -> Result<T, E>,
) -> Result<(T, Option<E>), Failure<E>> {
    if !gpu {
        return run(false).map(|value| (value, None)).map_err(Failure::Single);
    }
    match run(true) {
        Ok(value) => Ok((value, None)),
        Err(first) if stop(&first) => Err(Failure::Single(first)),
        Err(first) => match run(false) {
            Ok(value) => Ok((value, Some(first))),
            Err(second) => Err(Failure::Both { gpu: first, cpu: second }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{Failure, attempt};

    #[test]
    fn gpu_success_does_not_run_cpu() {
        let mut calls = Vec::new();
        let result = attempt(
            true,
            |_| false,
            |gpu| {
                calls.push(gpu);
                Ok::<_, &'static str>("done")
            },
        );
        assert_eq!(result.unwrap(), ("done", None));
        assert_eq!(calls, [true]);
    }

    #[test]
    fn failed_gpu_restarts_once_on_cpu_and_keeps_warning() {
        let mut calls = Vec::new();
        let result = attempt(
            true,
            |_| false,
            |gpu| {
                calls.push(gpu);
                if gpu { Err("GPU crashed") } else { Ok("CPU output") }
            },
        );
        assert_eq!(result.unwrap(), ("CPU output", Some("GPU crashed")));
        assert_eq!(calls, [true, false]);
    }

    #[test]
    fn a_stop_is_not_retried_on_cpu() {
        let mut calls = Vec::new();
        let result = attempt::<(), _>(
            true,
            |e| *e == "stopped",
            |gpu| {
                calls.push(gpu);
                Err("stopped")
            },
        );
        assert!(matches!(result, Err(Failure::Single("stopped"))));
        assert_eq!(calls, [true]);
    }

    #[test]
    fn both_errors_are_available() {
        let result = attempt::<(), _>(true, |_| false, |gpu| Err(if gpu { "GPU crash" } else { "bad CPU model" }));
        assert!(matches!(result, Err(Failure::Both { gpu: "GPU crash", cpu: "bad CPU model" })));
    }

    #[test]
    fn explicit_cpu_is_never_retried_on_gpu() {
        let mut calls = Vec::new();
        let result = attempt::<(), _>(
            false,
            |_| false,
            |gpu| {
                calls.push(gpu);
                Err("bad CPU model")
            },
        );
        assert!(matches!(result, Err(Failure::Single("bad CPU model"))));
        assert_eq!(calls, [false]);
    }
}
