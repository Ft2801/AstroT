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
// This module and its components are derived from VeraLux Suite
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

pub mod alchemy;
pub mod curves;
pub mod hypermetric;
pub mod nox;
pub(crate) mod np;
pub mod revela;
pub mod silentium;
pub mod starcomposer;
pub(crate) mod swt;
pub mod vectra;

use crate::registry::CommandSpec;

/// Specs of all VeraLux tools.
pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![
        alchemy::spec(),
        curves::spec(),
        hypermetric::spec(),
        nox::spec(),
        revela::spec(),
        silentium::spec(),
        starcomposer::spec(),
        vectra::spec(),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use crate::Engine;
    use astrot_core::Image;
    use serde_json::json;

    fn make_test_rgb(w: usize, h: usize) -> Image {
        let n = w * h;
        let mut data = vec![0.0f32; n * 3];
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                let fx = x as f32 / w as f32;
                let fy = y as f32 / h as f32;
                data[idx] = (fx * 0.4 + 0.05) + if x == w / 2 && y == h / 2 { 0.8 } else { 0.0 };
                data[n + idx] = (fy * 0.3 + 0.05) + if x == w / 2 && y == h / 2 { 0.7 } else { 0.0 };
                data[2 * n + idx] = ((fx * fx + fy * fy).sqrt() * 0.2 + 0.05) + if x == w / 2 && y == h / 2 { 0.9 } else { 0.0 };
            }
        }
        Image::from_planar(w, h, 3, data).unwrap()
    }

    /// Every VeraLux tool runs with the values of its window on an RGB frame and a mono one and
    /// leaves finite samples in [0, 1]. Their bits are checked against the scripts by the parity
    /// bench (`local/veralux/compare.py`).
    #[test]
    fn every_veralux_tool_runs_on_rgb_and_mono() {
        let cases = [
            (
                "veralux_alchemy",
                json!({"quantum_unmix": true, "sensor_profile": "Sony IMX571", "boost": 120, "mix_r": 0, "mix_g": 100, "mix_b": 100}),
            ),
            (
                "veralux_curves",
                json!({"rgbk": "0:0;0.5:0.6;1:1", "l": "0:0;0.4:0.5;1:1", "range_l": "0.1,0.9,0.25", "s": "0:0;0.3:0.4;1:1"}),
            ),
            ("veralux_hms", json!({"log_d": 2.5, "protect_b": 6.0, "unified": 30, "auto_log_d": true})),
            (
                "veralux_hms",
                json!({"mode": "scientific", "color_grip": 0.6, "shadow_convergence": 0.4, "linear_expansion": 0.5, "adaptive_anchor": true}),
            ),
            ("veralux_revela", json!({"texture": 30, "structure": 20, "shadow_auth": 33})),
            (
                "veralux_starcomposer",
                json!({"log_d": 3.0, "b_hardness": 60.0, "color_grip": 50, "shadow_convergence": 0.5, "lsr": 20, "reduction": 30, "healing": 2}),
            ),
            ("veralux_vectra", json!({"shadow_auth": 20, "hue_red": 5, "sat_red": 20, "hue_cyan": -10, "sat_cyan": 30})),
        ];
        for (cmd, params) in cases {
            for channels in [3usize, 1] {
                let mut e = Engine::new();
                let img = make_test_rgb(32, 32);
                e.image = Some(if channels == 3 { img } else { Image::from_planar(32, 32, 1, img.data()[..32 * 32].to_vec()).unwrap() });
                let res = e.exec_json(cmd, &params);
                assert!(res.is_ok(), "{cmd} ({channels} ch) failed: {:?}", res.err());
                // StarComposer leaves the rounding of its YCrCb round trip unclipped, as the script.
                for v in e.image().unwrap().data() {
                    assert!(v.is_finite() && (-1e-6..=1.0 + 1e-6).contains(v), "{cmd} ({channels} ch) gave {v}");
                }
            }
        }
    }

    #[test]
    fn test_veralux_nox_execution() {
        let mut e = Engine::new();
        e.image = Some(make_test_rgb(32, 32));
        let res = e.exec_json(
            "veralux_nox",
            &json!({
                "stiffness": 2.0,
                "aggression": 40,
                "automask": false
            }),
        );
        assert!(res.is_ok(), "veralux_nox failed: {:?}", res.err());
        for v in e.image().unwrap().data() {
            assert!(v.is_finite() && (-1e-6..=1.0 + 1e-6).contains(v), "{v}");
        }
    }

    #[test]
    fn test_veralux_silentium_execution() {
        let mut e = Engine::new();
        e.image = Some(make_test_rgb(32, 32));
        let res = e.exec_json(
            "veralux_silentium",
            &json!({
                "intensity": 40,
                "detail_guard": 50,
                "adaptive_noise": true,
                "enable_chroma": true,
                "chroma_strength": 50,
                "deep_smooth": 10,
                "use_stars": false
            }),
        );
        assert!(res.is_ok(), "veralux_silentium failed: {:?}", res.err());
        for v in e.image().unwrap().data() {
            assert!(v.is_finite() && (-1e-6..=1.0 + 1e-6).contains(v), "{v}");
        }
    }
}
