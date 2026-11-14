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
pub mod revela;
pub mod silentium;
pub mod starcomposer;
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

    #[test]
    fn test_veralux_alchemy_execution() {
        let mut e = Engine::new();
        e.image = Some(make_test_rgb(32, 32));
        let res = e.exec_json(
            "veralux_alchemy",
            &json!({
                "sensor_profile": "Sony IMX571 (ASI2600/QHY268)",
                "quantum_unmix": true,
                "bg_align": true,
                "auto_fit": true,
                "boost": 1.2,
                "mix_r": 0.0,
                "mix_g": 1.0,
                "mix_b": 1.0
            }),
        );
        assert!(res.is_ok(), "veralux_alchemy failed: {:?}", res.err());
        let img = e.image().unwrap();
        assert_eq!(img.channels(), 3);
        for v in img.data() {
            assert!(v.is_finite());
            assert!(*v >= 0.0 && *v <= 1.0);
        }
    }

    #[test]
    fn test_veralux_curves_execution() {
        let mut e = Engine::new();
        e.image = Some(make_test_rgb(32, 32));
        let res = e.exec_json(
            "veralux_curves",
            &json!({
                "channel": "RGB/K",
                "curve_points": "0.0:0.0;0.5:0.6;1.0:1.0",
                "lum_range_enabled": false,
                "lum_min": 0.0,
                "lum_max": 1.0,
                "feather_sigma": 0.25,
                "contrast": 0.0,
                "brightness": 0.0
            }),
        );
        assert!(res.is_ok(), "veralux_curves failed: {:?}", res.err());
        let img = e.image().unwrap();
        for v in img.data() {
            assert!(v.is_finite());
            assert!(*v >= 0.0 && *v <= 1.0);
        }
    }

    #[test]
    fn test_veralux_hms_execution() {
        let mut e = Engine::new();
        e.image = Some(make_test_rgb(32, 32));
        let res = e.exec_json(
            "veralux_hms",
            &json!({
                "log_d": 2.5,
                "protect_b": 1.0,
                "convergence_power": 1.0,
                "working_space": "Rec.709",
                "mode": "ready_to_use",
                "target_bg": 0.20,
                "color_grip": 1.0,
                "shadow_convergence": 0.0,
                "linear_expansion": 0.0,
                "adaptive_anchor": true
            }),
        );
        assert!(res.is_ok(), "veralux_hms failed: {:?}", res.err());
        let img = e.image().unwrap();
        for v in img.data() {
            assert!(v.is_finite());
            assert!(*v >= 0.0 && *v <= 1.0);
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
                "aggression": 40.0,
                "fwhm": 3.0,
                "mode": "subtraction",
                "automask": true,
                "preserve_background": true
            }),
        );
        assert!(res.is_ok(), "veralux_nox failed: {:?}", res.err());
        let img = e.image().unwrap();
        for v in img.data() {
            assert!(v.is_finite());
            assert!(*v >= 0.0 && *v <= 1.0);
        }
    }

    #[test]
    fn test_veralux_revela_execution() {
        let mut e = Engine::new();
        e.image = Some(make_test_rgb(32, 32));
        let res = e.exec_json(
            "veralux_revela",
            &json!({
                "texture_amt": 0.3,
                "structure_amt": 0.2,
                "shadow_auth": 50.0,
                "protect_stars": true,
                "return_mask": false
            }),
        );
        assert!(res.is_ok(), "veralux_revela failed: {:?}", res.err());
        let img = e.image().unwrap();
        for v in img.data() {
            assert!(v.is_finite());
            assert!(*v >= 0.0 && *v <= 1.0);
        }
    }

    #[test]
    fn test_veralux_silentium_execution() {
        let mut e = Engine::new();
        e.image = Some(make_test_rgb(32, 32));
        let res = e.exec_json(
            "veralux_silentium",
            &json!({
                "intensity": 40.0,
                "detail_guard": 50.0,
                "adaptive_noise": true,
                "enable_chroma": true,
                "chroma_strength": 50.0,
                "deep_smooth": 10.0
            }),
        );
        assert!(res.is_ok(), "veralux_silentium failed: {:?}", res.err());
        let img = e.image().unwrap();
        for v in img.data() {
            assert!(v.is_finite());
            assert!(*v >= 0.0 && *v <= 1.0);
        }
    }

    #[test]
    fn test_veralux_starcomposer_execution() {
        let mut e = Engine::new();
        e.image = Some(make_test_rgb(32, 32));
        let res = e.exec_json(
            "veralux_starcomposer",
            &json!({
                "log_d": 2.5,
                "b_hardness": 0.5,
                "color_grip": 0.8,
                "shadow_convergence": 0.3,
                "star_reduction": 0.2,
                "optical_healing": 1.0,
                "large_structure_rejection": 0.1,
                "adaptive_anchor": true
            }),
        );
        assert!(res.is_ok(), "veralux_starcomposer failed: {:?}", res.err());
        let img = e.image().unwrap();
        for v in img.data() {
            assert!(v.is_finite());
            assert!(*v >= 0.0 && *v <= 1.0);
        }
    }

    #[test]
    fn test_veralux_vectra_execution() {
        let mut e = Engine::new();
        e.image = Some(make_test_rgb(32, 32));
        let res = e.exec_json(
            "veralux_vectra",
            &json!({
                "shadow_auth": 50.0,
                "protect_stars": true,
                "hue_red": 5.0,
                "sat_red": 0.2,
                "hue_yellow": 0.0,
                "sat_yellow": 0.0,
                "hue_green": 0.0,
                "sat_green": 0.0,
                "hue_cyan": -10.0,
                "sat_cyan": 0.3,
                "hue_blue": 0.0,
                "sat_blue": 0.0,
                "hue_magenta": 0.0,
                "sat_magenta": 0.0
            }),
        );
        assert!(res.is_ok(), "veralux_vectra failed: {:?}", res.err());
        let img = e.image().unwrap();
        for v in img.data() {
            assert!(v.is_finite());
            assert!(*v >= 0.0 && *v <= 1.0);
        }
    }
}
