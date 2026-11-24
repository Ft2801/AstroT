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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

pub const PALETTES: [&str; 18] = [
    "HHO",
    "HOO",
    "HOS",
    "HSO",
    "HSS",
    "OHH",
    "OHS",
    "OOS",
    "OSH",
    "OSS",
    "SHH",
    "SHO",
    "SOH",
    "SOO",
    "Realistic1",
    "Realistic2",
    "Foraxx",
    "Dynamic Inverse",
];

/// A frame of one channel, width by height samples in `0..=1`.
#[derive(Debug, Clone, Copy)]
pub struct Channel<'a> {
    pub data: &'a [f32],
}

/// The three narrow band frames the palette is built from, any two of them enough.
#[derive(Debug, Clone, Copy, Default)]
pub struct Channels<'a> {
    pub ha: Option<Channel<'a>>,
    pub oiii: Option<Channel<'a>>,
    pub sii: Option<Channel<'a>>,
}

/// The gate of the reference: `x^(1 - x)` over `0..=1`, which stays high through the midtones
/// so the blend of two frames leans towards the frame that is present.
pub fn foraxx_gate(x: f32) -> f32 {
    let x = if x.is_nan() { 0.0 } else { x }.clamp(1e-6, 1.0);
    x.powf(1.0 - x)
}

fn mix(a: &[f32], wa: f32, b: &[f32], wb: f32) -> Vec<f32> {
    a.iter().zip(b).map(|(x, y)| wa * x + wb * y).collect()
}

fn clip01(v: &[f32]) -> Vec<f32> {
    crate::parx::map_collect(v, |x| if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) })
}

/// The three planes a palette asks for, before the final clip.
///
/// The channels are substituted the way the dialog does it: a missing sulphur frame is the
/// hydrogen one and the other way round, and a missing oxygen frame is whichever of the two is
/// left. The real presence of the frames is remembered, because `Foraxx` paints a different
/// picture when the sulphur frame is only the hydrogen one.
pub fn map_channels(name: &str, ch: &Channels<'_>) -> Option<(Vec<f32>, Vec<f32>, Vec<f32>)> {
    let n = [ch.ha, ch.oiii, ch.sii].iter().flatten().map(|c| c.data.len()).next()?;
    let has_real_ha = ch.ha.is_some();
    let has_real_si = ch.sii.is_some();
    let mut ha = ch.ha.map(|c| c.data.to_vec());
    let mut oo = ch.oiii.map(|c| c.data.to_vec());
    let mut si = ch.sii.map(|c| c.data.to_vec());
    if ha.is_none() {
        ha = si.clone();
    }
    if si.is_none() {
        si = ha.clone();
    }
    if oo.is_none() {
        oo = ha.clone().or_else(|| si.clone());
    }
    let h = ha.clone().unwrap_or_else(|| vec![0.0; n]);
    let o = oo.clone().unwrap_or_else(|| vec![0.0; n]);
    let s = si.clone().unwrap_or_else(|| vec![0.0; n]);
    let pal = name.trim();
    let upper = pal.to_ascii_uppercase();
    let basic: Option<(&[f32], &[f32], &[f32])> = match upper.as_str() {
        "SHO" => Some((&s, &h, &o)),
        "HOO" => Some((&h, &o, &o)),
        "HSO" => Some((&h, &s, &o)),
        "HOS" => Some((&h, &o, &s)),
        "OSS" => Some((&o, &s, &s)),
        "OHH" => Some((&o, &h, &h)),
        "OSH" => Some((&o, &s, &h)),
        "OHS" => Some((&o, &h, &s)),
        "HSS" => Some((&h, &s, &s)),
        "SOH" => Some((&s, &o, &h)),
        "SHH" => Some((&s, &h, &h)),
        "SOO" => Some((&s, &o, &o)),
        "HHO" => Some((&h, &h, &o)),
        "OOS" => Some((&o, &o, &s)),
        _ => None,
    };
    if let Some((r, g, b)) = basic {
        return Some((r.to_vec(), g.to_vec(), b.to_vec()));
    }
    match upper.as_str() {
        "REALISTIC1" => {
            let r = mix(&h, 0.5, &s, 0.5);
            let g = mix(&h, 0.3, &o, 0.7);
            let b = mix(&o, 0.9, &h, 0.1);
            Some((r, g, b))
        }
        "REALISTIC2" => {
            let r = mix(&h, 0.7, &s, 0.3);
            let g = mix(&s, 0.3, &o, 0.7);
            Some((r, g, o))
        }
        "FORAXX" => {
            if has_real_ha && ch.oiii.is_some() && !has_real_si {
                // Bicolor: hydrogen in red, oxygen in blue, the gate of their product between.
                let g: Vec<f32> = (0..n)
                    .map(|i| {
                        let t = foraxx_gate(h[i] * o[i]);
                        t * h[i] + (1.0 - t) * o[i]
                    })
                    .collect();
                Some((h.clone(), g, o.clone()))
            } else if has_real_si && ch.oiii.is_some() {
                // Tricolor: sulphur and hydrogen blended in red by the gate of the oxygen.
                let (mut r, mut g) = (vec![0.0; n], vec![0.0; n]);
                crate::parx::each_mut_enum2(&mut r[..n], &mut g[..n], |i, r_at, g_at| {
                    let t = foraxx_gate(o[i]);
                    (*r_at) = t * s[i] + (1.0 - t) * h[i];
                    let t2 = foraxx_gate(h[i] * o[i]);
                    (*g_at) = t2 * h[i] + (1.0 - t2) * o[i];
                });
                Some((r, g, o.clone()))
            } else {
                Some((s, h.clone(), o.clone()))
            }
        }
        "DYNAMIC INVERSE" => {
            // The reference names the three clipped planes S (hydrogen), O (oxygen) and H
            // (sulphur), in that order, through a `nan_to_num` that the frames here never need.
            let plane_s = clip01(&h);
            let plane_o = clip01(&o);
            let plane_h = clip01(&s);
            let mut r = vec![0.0; n];
            let mut g = vec![0.0; n];
            let mut b = vec![0.0; n];
            crate::parx::each_mut_enum3(&mut r[..n], &mut g[..n], &mut b[..n], |i, r_at, g_at, b_at| {
                let t_o = 1.0 - plane_o[i];
                // Sulphur goes to the oxygen voids, hydrogen to the oxygen rich zones.
                (*r_at) = t_o * plane_h[i] + (1.0 - t_o) * plane_s[i];
                let t_h = foraxx_gate(1.0 - plane_h[i]);
                (*g_at) = (1.0 - t_h) * plane_h[i] + t_h * plane_o[i];
                (*b_at) = t_h * plane_o[i] + (1.0 - t_h) * (0.5 * plane_o[i]);
            });
            Some((r, g, b))
        }
        _ => None,
    }
}

/// A palette painted on the frame: three planes of `n` samples each, clipped to `0..=1` and
/// divided by the largest sample of the three.
pub fn render_palette(name: &str, ch: &Channels<'_>) -> Option<Vec<Vec<f32>>> {
    let (r, g, b) = map_channels(name, ch)?;
    let (r, g, b) = (clip01(&r), clip01(&g), clip01(&b));
    let mx = r.iter().chain(&g).chain(&b).fold(0.0f32, |m, v| m.max(*v));
    let scale = if mx == 0.0 { 1.0 } else { mx };
    let div = |v: Vec<f32>| v.into_iter().map(|x| x / scale).collect::<Vec<f32>>();
    Some(vec![div(r), div(g), div(b)])
}

/// The palette as the balancing dialog composes it (`_ppp_balance_compose`), the image pushed once
/// its intensity factors moved: the planes divided by the largest sample of the three as they
/// come (no clip first), then clipped to `0..=1`.
pub fn render_palette_balanced(name: &str, ch: &Channels<'_>) -> Option<Vec<Vec<f32>>> {
    let (r, g, b) = map_channels(name, ch)?;
    let mx = r.iter().chain(&g).chain(&b).fold(f32::NEG_INFINITY, |m, v| m.max(*v));
    let scale = if mx == 0.0 || !mx.is_finite() { 1.0 } else { mx };
    let div = |v: Vec<f32>| crate::parx::map_collect(&v[..], |x| (x / scale).clamp(0.0, 1.0));
    Some(vec![div(r), div(g), div(b)])
}

/// True when the name is one of the nineteen palettes of the gallery, whatever its case.
pub fn is_palette(name: &str) -> bool {
    let up = name.trim().to_ascii_uppercase();
    PALETTES.iter().any(|p| p.to_ascii_uppercase() == up)
}

/// The name of the palette as the gallery writes it, or nothing when the name is unknown.
pub fn canonical_palette(name: &str) -> Option<&'static str> {
    let up = name.trim().to_ascii_uppercase();
    PALETTES.iter().copied().find(|p| p.to_ascii_uppercase() == up)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(n: usize, base: f32) -> Vec<f32> {
        (0..n).map(|i| (base + 0.01 * i as f32).min(1.0)).collect()
    }

    #[test]
    fn the_plain_palettes_are_channel_swaps() {
        let (h, o, s) = (ramp(8, 0.1), ramp(8, 0.2), ramp(8, 0.3));
        let ch = Channels { ha: Some(Channel { data: &h }), oiii: Some(Channel { data: &o }), sii: Some(Channel { data: &s }) };
        let (r, g, b) = map_channels("SHO", &ch).expect("SHO");
        assert_eq!(r, s);
        assert_eq!(g, h);
        assert_eq!(b, o);
        let (r, g, b) = map_channels("HOO", &ch).expect("HOO");
        assert_eq!(r, h);
        assert_eq!(g, o);
        assert_eq!(b, o);
    }

    #[test]
    fn a_missing_sulphur_frame_is_the_hydrogen_one() {
        let (h, o) = (ramp(6, 0.2), ramp(6, 0.4));
        let ch = Channels { ha: Some(Channel { data: &h }), oiii: Some(Channel { data: &o }), sii: None };
        let (r, g, b) = map_channels("SHO", &ch).expect("SHO");
        assert_eq!(r, h);
        assert_eq!(g, h);
        assert_eq!(b, o);
        // With no sulphur frame of its own, Foraxx paints the bicolor gate.
        let (r, g, b) = map_channels("Foraxx", &ch).expect("Foraxx");
        assert_eq!(r, h);
        assert_eq!(b, o);
        let expected: Vec<f32> = (0..6)
            .map(|i| {
                let t = foraxx_gate(h[i] * o[i]);
                t * h[i] + (1.0 - t) * o[i]
            })
            .collect();
        assert_eq!(g, expected);
    }

    #[test]
    fn the_gate_stays_high_in_the_midtones() {
        assert!((foraxx_gate(0.0) - 1e-6f32.powf(1.0 - 1e-6)).abs() < 1e-4);
        assert!(foraxx_gate(0.5) > 0.7);
        assert!((foraxx_gate(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn every_palette_is_painted_and_reaches_one() {
        let (h, o, s) = (ramp(16, 0.05), ramp(16, 0.1), ramp(16, 0.2));
        let ch = Channels { ha: Some(Channel { data: &h }), oiii: Some(Channel { data: &o }), sii: Some(Channel { data: &s }) };
        for name in PALETTES {
            let planes = render_palette(name, &ch).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(planes.len(), 3);
            let mx = planes.iter().flatten().fold(0.0f32, |m, v| m.max(*v));
            assert!((mx - 1.0).abs() < 1e-6, "{name} reaches {mx}");
            assert!(planes.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        }
        assert!(render_palette("Not A Palette", &ch).is_none());
    }

    #[test]
    fn the_names_are_found_whatever_their_case() {
        assert_eq!(canonical_palette("sho"), Some("SHO"));
        assert_eq!(canonical_palette(" dynamic inverse "), Some("Dynamic Inverse"));
        assert!(is_palette("foraxx"));
        assert!(!is_palette("HaOIII"));
    }
}
