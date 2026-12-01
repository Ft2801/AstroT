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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

use rayon::prelude::*;

use crate::border::bayerborder_demosaic;
use crate::{CfArray, Error, Rgb, cmin, fc, sqr, validate_bayer_cfa};

const TS: isize = 224;

#[cfg(target_arch = "x86_64")]
fn rcp4(x: [f32; 4]) -> [f32; 4] {
    safe_arch::reciprocal_m128(safe_arch::m128::from_array(x)).to_array()
}

/// Demosaic `raw` (values in [0, 65535]) with the fast demosaicer; `init_gain` scales the clip
/// point (the engine passes 1).
pub fn bayerfast_demosaic(width: usize, height: usize, raw: &[f32], cfarray: &CfArray, init_gain: f64) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(3, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let bord: isize = 5;
    let (w, h) = (width as isize, height as isize);
    let clip_pt = (262_140.0 * init_gain) as f32;
    let mut out = Rgb::new(width, height);
    bayerborder_demosaic(width, height, bord as usize, raw, &mut out, cfarray)?;

    let u = |i: isize| i as usize;
    let r = |i: isize, j: isize| raw[u(i * w + j)];
    let tsz = u(TS * TS) + 16;

    // Exact weight of the scalar loop: INVGRAD((a + b + c)) = 16 / SQR(4 + (a + b + c)).
    let invgrad = |s: f32| 16.0f32 / sqr(4.0 + s);
    let scalar_green = |i: isize, j: isize| -> f32 {
        let wtu = invgrad((r(i + 1, j) - r(i - 1, j)).abs() + (r(i, j) - r(i - 2, j)).abs() + (r(i - 1, j) - r(i - 3, j)).abs());
        let wtd = invgrad((r(i - 1, j) - r(i + 1, j)).abs() + (r(i, j) - r(i + 2, j)).abs() + (r(i + 1, j) - r(i + 3, j)).abs());
        let wtl = invgrad((r(i, j + 1) - r(i, j - 1)).abs() + (r(i, j) - r(i, j - 2)).abs() + (r(i, j - 1) - r(i, j - 3)).abs());
        let wtr = invgrad((r(i, j - 1) - r(i, j + 1)).abs() + (r(i, j) - r(i, j + 2)).abs() + (r(i, j + 1) - r(i, j + 3)).abs());
        (wtu * r(i - 1, j) + wtd * r(i + 1, j) + wtl * r(i, j - 1) + wtr * r(i, j + 1)) / (wtu + wtd + wtl + wtr)
    };

    if h <= 2 * bord || w <= 2 * bord {
        return Ok(out);
    }
    let first_row = u(bord);
    let last_row = u(h - bord);
    let strip_rows = u(TS - 4);
    let chunk = strip_rows * width;
    let (red_body, green_body, blue_body) = (
        &mut out.red[first_row * width..last_row * width],
        &mut out.green[first_row * width..last_row * width],
        &mut out.blue[first_row * width..last_row * width],
    );
    red_body.par_chunks_mut(chunk).zip(green_body.par_chunks_mut(chunk)).zip(blue_body.par_chunks_mut(chunk)).enumerate().for_each_init(
        || (vec![0.0f32; tsz], vec![0.0f32; tsz], vec![0.0f32; tsz]),
        |(greentile, redtile, bluetile), (strip_idx, ((red_strip, green_strip), blue_strip))| {
            let top = (bord - 2) + (strip_idx as isize) * (TS - 4);
            let bottom = (top + TS).min(h - bord + 2);
            let strip_first_row = top + 2;
            let mut left = bord - 2;
            while left < w - bord + 2 {
                let right = (left + TS).min(w - bord + 2);

                // Green using gradient weights.
                for (rr, i) in (top..bottom).enumerate() {
                    let rr = rr as isize;
                    let mut j = left;
                    let mut cc: isize = 0;
                    #[cfg(target_arch = "x86_64")]
                    while j < right - 3 {
                        // INVGRADV(absv + |..| + |..|) = 16 * rcp(SQRV(4 + absv + |..| + |..|)):
                        // the macro argument is not parenthesised, so the sum starts at 4.
                        let mut den = [[0.0f32; 4]; 4];
                        for k in 0..4 {
                            let jj = j + k as isize;
                            let temp = r(i, jj);
                            let absv = (r(i - 1, jj) - r(i + 1, jj)).abs();
                            let abs2v = (r(i, jj - 1) - r(i, jj + 1)).abs();
                            den[0][k] = sqr(4.0 + absv + (temp - r(i - 2, jj)).abs() + (r(i - 1, jj) - r(i - 3, jj)).abs());
                            den[1][k] = sqr(4.0 + absv + (temp - r(i + 2, jj)).abs() + (r(i + 1, jj) - r(i + 3, jj)).abs());
                            den[2][k] = sqr(4.0 + abs2v + (temp - r(i, jj - 2)).abs() + (r(i, jj - 1) - r(i, jj - 3)).abs());
                            den[3][k] = sqr(4.0 + abs2v + (temp - r(i, jj + 2)).abs() + (r(i, jj + 1) - r(i, jj + 3)).abs());
                        }
                        let [wu, wd, wl, wr] = den.map(rcp4);
                        for k in 0..4 {
                            let jj = j + k as isize;
                            let idx = u(rr * TS + cc) + k;
                            let temp = r(i, jj);
                            greentile[idx] = if fc(cfarray, i, jj) == 1 {
                                temp
                            } else {
                                let (wtu, wtd, wtl, wtr) = (16.0 * wu[k], 16.0 * wd[k], 16.0 * wl[k], 16.0 * wr[k]);
                                (wtu * r(i - 1, jj) + wtd * r(i + 1, jj) + wtl * r(i, jj - 1) + wtr * r(i, jj + 1))
                                    / (wtu + wtd + wtl + wtr)
                            };
                            redtile[idx] = temp;
                            bluetile[idx] = temp;
                        }
                        j += 4;
                        cc += 4;
                    }
                    while j < right {
                        let idx = u(rr * TS + cc);
                        greentile[idx] = if fc(cfarray, i, j) == 1 { r(i, j) } else { scalar_green(i, j) };
                        redtile[idx] = r(i, j);
                        bluetile[idx] = r(i, j);
                        j += 1;
                        cc += 1;
                    }
                }

                // Blue at the red sites and red at the blue sites.
                for i in top + 1..bottom - 1 {
                    let rr = i - top;
                    let blue_at_red = fc(cfarray, i, left + (fc(cfarray, i, 2) & 1) as isize + 1) == 0;
                    let tile = if blue_at_red { &mut *bluetile } else { &mut *redtile };
                    let mut cc = (fc(cfarray, i, 2) & 1) as isize + 1;
                    let mut j = left + cc;
                    while j < right - 1 {
                        let g = |dr: isize, dc: isize| greentile[u((rr + dr) * TS + cc + dc)];
                        let gsum = g(-1, -1) + g(-1, 1) + g(1, 1) + g(1, -1);
                        let rsum = r(i - 1, j - 1) + r(i - 1, j + 1) + r(i + 1, j + 1) + r(i + 1, j - 1);
                        tile[u(rr * TS + cc)] = g(0, 0) - 0.25 * (gsum - cmin(clip_pt, rsum));
                        j += 2;
                        cc += 2;
                    }
                }

                // Red and blue at the green sites from colour differences.
                for i in top + 2..bottom - 2 {
                    let rr = i - top;
                    let mut cc = 2 + (fc(cfarray, i, 2) & 1) as isize;
                    let mut j = left + cc;
                    while j < right - 2 {
                        let at = |t: &[f32], dr: isize, dc: isize| t[u((rr + dr) * TS + cc + dc)];
                        let green = at(greentile, 0, 0);
                        let idx = u(rr * TS + cc);
                        #[cfg(target_arch = "x86_64")]
                        {
                            let greensum = at(greentile, -1, 0) + at(greentile, 1, 0) + at(greentile, 0, -1) + at(greentile, 0, 1);
                            let rv =
                                green - 0.25 * (greensum - at(redtile, -1, 0) - at(redtile, 1, 0) - at(redtile, 0, -1) - at(redtile, 0, 1));
                            let bv = green
                                - 0.25 * (greensum - at(bluetile, -1, 0) - at(bluetile, 1, 0) - at(bluetile, 0, -1) - at(bluetile, 0, 1));
                            redtile[idx] = rv;
                            bluetile[idx] = bv;
                        }
                        #[cfg(not(target_arch = "x86_64"))]
                        {
                            let diff = |t: &[f32]| {
                                (at(greentile, -1, 0) - at(t, -1, 0))
                                    + (at(greentile, 1, 0) - at(t, 1, 0))
                                    + (at(greentile, 0, -1) - at(t, 0, -1))
                                    + (at(greentile, 0, 1) - at(t, 0, 1))
                            };
                            let rv = green - 0.25 * diff(redtile);
                            redtile[idx] = rv;
                            let bv = green - 0.25 * diff(bluetile);
                            bluetile[idx] = bv;
                        }
                        j += 2;
                        cc += 2;
                    }
                }

                for i in top + 2..bottom - 2 {
                    let rr = i - top;
                    let local_row = u(i - strip_first_row);
                    for j in left + 2..right - 2 {
                        let cc = j - left;
                        let k = local_row * width + u(j);
                        let t = u(rr * TS + cc);
                        red_strip[k] = redtile[t];
                        green_strip[k] = greentile[t];
                        blue_strip[k] = bluetile[t];
                    }
                }
                left += TS - 4;
            }
        },
    );
    Ok(out)
}
