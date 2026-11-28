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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! panic_hunt: every registered command, random/hostile arguments, degenerate images.
//! Errors are fine; a panic is a bug. Deterministic (seeded) so failures reproduce.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use astrot_core::Image;
use astrot_engine::Engine;

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick<'a>(&mut self, v: &[&'a str]) -> &'a str {
        v[(self.next() as usize) % v.len()]
    }
    fn f(&mut self) -> f32 {
        (self.next() % 10_000) as f32 / 10_000.0
    }
}

const TOKENS: &[&str] = &[
    "0",
    "1",
    "-1",
    "0.5",
    "2",
    "3",
    "10",
    "15",
    "16",
    "90",
    "180",
    "270",
    "45",
    "1e9",
    "-1e9",
    "NaN",
    "inf",
    "-0",
    "0.2",
    "5",
    "R",
    "G",
    "B",
    "RGB",
    "GB",
    "X",
    "-D=2",
    "-D=0",
    "-D=11",
    "-D=NaN",
    "-B=3",
    "-B=-1",
    "-B=20",
    "-SP=0.1",
    "-SP=2",
    "-LP=0.5",
    "-HP=0.05",
    "-HP=1",
    "-BP=0.1",
    "-BP=1",
    "-clipmode=clip",
    "-clipmode=rescale",
    "-clipmode=globalrescale",
    "-clipmode=x",
    "-human",
    "-even",
    "-indep",
    "-sat",
    "-linked",
    "-sum",
    "-nopreserve",
    "-interp=cubic",
    "-interp=area",
    "-interp=nearest",
    "-interp=lanczos",
    "-width=0",
    "-width=7",
    "-height=3",
    "-noclamp",
    "-nocrop",
    "-target=0.3",
    "-target=2",
    "-unlinked",
    "-normalize",
    "-curves=0.5",
    "-hdr=0.7",
    "-luma",
    "-highrange",
    "-bpsigma=-1",
    "-noblackclip",
    "-mode=linear",
    "-color=sat",
    "-codec=lz4",
    "-shuffle",
    "-format=16",
    "nofile",
    "main",
    "-cfa",
    "\"\"",
];

fn images(rng: &mut Lcg) -> Vec<Image> {
    let mut v = Vec::new();
    for &(w, h, c) in &[(1, 1, 1), (1, 1, 3), (2, 3, 1), (5, 4, 3), (17, 9, 1), (16, 16, 3), (3, 40, 3)] {
        let n = w * h * c;
        let data: Vec<f32> = (0..n)
            .map(|i| match rng.next() % 23 {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => -0.5,
                3 => 1.5,
                4 => 0.0,
                _ => rng.f() * (1.0 + (i % 3) as f32 * 0.1),
            })
            .collect();
        v.push(Image::from_planar(w, h, c, data).unwrap());
        v.push(Image::filled(w, h, c, 0.0).unwrap());
    }
    v
}

/// Commands whose exec performs network transfers: out of scope of the fuzz.
const NETWORK_COMMANDS: [&str; 3] = ["download_models", "download_astap", "download_rar"];

#[test]
fn no_command_panics_on_hostile_input() {
    // The hunt executes every command, including the model/catalogue downloaders: disable the
    // network so the fuzz cannot trigger multi-hundred-MB transfers; the download commands stay
    // exercisable through their own parse/unit tests.
    let dir = std::env::temp_dir().join(format!("astrot-panic-hunt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut rng = Lcg(0x5eed);
    let names: Vec<&'static str> = Engine::new().commands().iter().map(|c| c.name).collect();
    // The model/catalogue downloaders would perform real multi-hundred-MB transfers inside the
    // hostile fuzz, so they are skipped here and covered by their own suite (downloads.rs); an
    // external ASTROT_NO_NETWORK=1 additionally disables the network in astrot-net for runners
    // that cannot prune the list.
    let names: Vec<&'static str> = names.into_iter().filter(|n| !NETWORK_COMMANDS.contains(n)).collect();
    let imgs = images(&mut rng);
    let mut runs = 0usize;
    for name in &names {
        // One directory per command: the commands that resolve a sequence scan the whole
        // working directory (`check_seq`), and a single shared directory grows by thousands of
        // files over the run, which turns that scan into the dominant cost of the hunt.
        let dir = dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for img in &imgs {
            for _ in 0..12 {
                let nargs = (rng.next() % 6) as usize;
                let mut words = vec![(*name).to_string()];
                for _ in 0..nargs {
                    words.push(rng.pick(TOKENS).to_string());
                }
                let mut e = Engine::new();
                e.cwd = dir.clone();
                // the projects the commands write go to the scratch folder, not to the user's project root
                e.prefs.insert("paths/project_root".into(), dir.join("projects").display().to_string());
                e.image = Some(img.clone());
                let w2 = words.clone();
                let r = catch_unwind(AssertUnwindSafe(move || {
                    let _ = e.exec_words(&w2);
                }));
                assert!(r.is_ok(), "PANIC: {}", words.join(" "));
                runs += 1;
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
    std::fs::remove_dir_all(&dir).ok();
    assert!(runs > 5000, "{runs}");
}

#[test]
fn json_params_garbage_does_not_panic() {
    let mut rng = Lcg(42);
    let names: Vec<&'static str> = Engine::new().commands().iter().map(|c| c.name).collect();
    let names: Vec<&'static str> = names.into_iter().filter(|n| !NETWORK_COMMANDS.contains(n)).collect();
    let garbage = [
        serde_json::json!(null),
        serde_json::json!(1),
        serde_json::json!({"x": -5, "y": 1e30, "w": 0, "h": 3}),
        serde_json::json!({"beta": -1, "offset": 2, "clip_mode": "Nope"}),
        serde_json::json!({"factor": 0, "degrees": 45, "adu": "x"}),
        serde_json::json!({"d": f64::MAX, "b": -100, "sp": 0.5, "lp": 0.9, "hp": 0.1, "stretch": "Linear", "bp": 1.0}),
    ];
    for name in &names {
        for g in &garbage {
            let mut e = Engine::new();
            e.cwd = std::env::temp_dir();
            // the projects the commands write go to the scratch folder, not to the user's project root
            e.prefs.insert("paths/project_root".into(), std::env::temp_dir().join("astrot-panic-hunt-projects").display().to_string());
            e.image = Some(Image::filled(4, 3, 3, rng.f()).unwrap());
            let g2 = g.clone();
            let n = name.to_string();
            let r = catch_unwind(AssertUnwindSafe(move || {
                let _ = e.exec_json(&n, &g2);
            }));
            assert!(r.is_ok(), "PANIC in {name} with {g:?}");
        }
    }
}
