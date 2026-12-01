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

use crate::border::bayerborder_demosaic;
use crate::{CfArray, Error, Rgb, cmax, cmin, fc, intp, lim, validate_bayer_cfa};

const TILESIZE: isize = 192;
const TILEBORDER: isize = 10;
const CACHESIZE: isize = TILESIZE + 2 * TILEBORDER;
const CS2: usize = (CACHESIZE * CACHESIZE) as usize;

struct Limits {
    row_min: isize,
    col_min: isize,
    row_max: isize,
    col_max: isize,
}

fn tile_limits(w: isize, h: isize, x0: isize, y0: isize, border: isize) -> Limits {
    let mut l = Limits { row_min: border, col_min: border, row_max: CACHESIZE - border, col_max: CACHESIZE - border };
    if y0 == 0 {
        l.row_min = TILEBORDER + border;
    }
    if x0 == 0 {
        l.col_min = TILEBORDER + border;
    }
    if y0 + TILESIZE + TILEBORDER >= h - border {
        l.row_max = (TILEBORDER + h - border - y0).min(l.row_max);
    }
    if x0 + TILESIZE + TILEBORDER >= w - border {
        l.col_max = (TILEBORDER + w - border - x0).min(l.col_max);
    }
    l
}

/// The tile cache `float (*image)[3]` with `CACHESIZE * CACHESIZE` pixels.
struct Tile {
    v: Vec<f32>,
}

impl Tile {
    #[inline]
    fn g(&self, i: isize, c: usize) -> f32 {
        self.v[i as usize * 3 + c]
    }
    #[inline]
    fn s(&mut self, i: isize, c: usize, x: f32) {
        self.v[i as usize * 3 + c] = x;
    }
}

struct Ctx<'a> {
    w: isize,
    h: isize,
    x0: isize,
    y0: isize,
    cfa: &'a CfArray,
}

impl Ctx<'_> {
    /// Filter of cache cell (row, col).
    fn fc(&self, row: isize, col: isize) -> usize {
        fc(self.cfa, self.y0 - TILEBORDER + row, self.x0 - TILEBORDER + col) as usize
    }
    fn limits(&self, border: isize) -> Limits {
        tile_limits(self.w, self.h, self.x0, self.y0, border)
    }
}

fn fill_raw(cx: &Ctx, t: &mut Tile, raw: &[f32]) {
    let l = cx.limits(0);
    let mut y = cx.y0 - TILEBORDER + l.row_min;
    for row in l.row_min..l.row_max {
        let mut x = cx.x0 - TILEBORDER + l.col_min;
        for col in l.col_min..l.col_max {
            let indx = row * CACHESIZE + col;
            t.s(indx, fc(cx.cfa, y, x) as usize, raw[(y * cx.w + x) as usize]);
            x += 1;
        }
        y += 1;
    }
}

fn fill_border(cx: &Ctx, t: &mut Tile, border: isize) {
    let (w, h, x0, y0) = (cx.w, cx.h, cx.x0, cx.y0);
    let mut row = y0;
    while row < y0 + TILESIZE + TILEBORDER && row < h {
        let mut col = x0;
        while col < x0 + TILESIZE + TILEBORDER && col < w {
            if col >= border && col < w - border && row >= border && row < h - border {
                col = w - border;
                if col >= x0 + TILESIZE + TILEBORDER {
                    break;
                }
            }
            let mut sum = [0.0f32; 8];
            for y in row - 1..row + 2 {
                for x in col - 1..col + 2 {
                    if y < h && y < y0 + TILESIZE + TILEBORDER && x < w && x < x0 + TILESIZE + TILEBORDER {
                        let f = fc(cx.cfa, y, x) as usize;
                        sum[f] += t.g((y - y0 + TILEBORDER) * CACHESIZE + TILEBORDER + x - x0, f);
                        sum[f + 4] += 1.0;
                    }
                }
            }
            let f = fc(cx.cfa, row, col) as usize;
            for c in 0..3usize {
                if c != f && sum[c + 4] > 0.0 {
                    t.s((row - y0 + TILEBORDER) * CACHESIZE + TILEBORDER + col - x0, c, sum[c] / sum[c + 4]);
                }
            }
            col += 1;
        }
        row += 1;
    }
}

fn dcb_hid(cx: &Ctx, t: &mut Tile) {
    let u = CACHESIZE;
    let l = cx.limits(2);
    for row in l.row_min..l.row_max {
        let mut col = l.col_min + (cx.fc(row, l.col_min) & 1) as isize;
        while col < l.col_max {
            let indx = row * CACHESIZE + col;
            let v = 0.25 * (t.g(indx - 1, 1) + t.g(indx + 1, 1) + t.g(indx - u, 1) + t.g(indx + u, 1));
            t.s(indx, 1, v);
            col += 2;
        }
    }
}

fn dcb_color(cx: &Ctx, t: &mut Tile) {
    let u = CACHESIZE;
    let l = cx.limits(1);
    for row in l.row_min..l.row_max {
        let mut col = l.col_min + (cx.fc(row, l.col_min) & 1) as isize;
        let c = 2 - cx.fc(row, col);
        while col < l.col_max {
            let indx = row * CACHESIZE + col;
            let v = t.g(indx, 1)
                + (t.g(indx + u + 1, c) + t.g(indx + u - 1, c) + t.g(indx - u + 1, c) + t.g(indx - u - 1, c)
                    - (t.g(indx + u + 1, 1) + t.g(indx + u - 1, 1) + t.g(indx - u + 1, 1) + t.g(indx - u - 1, 1)))
                    * 0.25;
            t.s(indx, c, v);
            col += 2;
        }
    }
    for row in l.row_min..l.row_max {
        let mut col = l.col_min + (cx.fc(row, l.col_min + 1) & 1) as isize;
        let c = cx.fc(row, col + 1);
        let d = 2 - c;
        while col < l.col_max {
            let indx = row * CACHESIZE + col;
            let vc = t.g(indx, 1) + (t.g(indx + 1, c) + t.g(indx - 1, c) - (t.g(indx + 1, 1) + t.g(indx - 1, 1))) * 0.5;
            t.s(indx, c, vc);
            let vd = t.g(indx, 1) + (t.g(indx + u, d) + t.g(indx - u, d) - (t.g(indx + u, 1) + t.g(indx - u, 1))) * 0.5;
            t.s(indx, d, vd);
            col += 2;
        }
    }
}

fn dcb_hid2(cx: &Ctx, t: &mut Tile) {
    let v = 2 * CACHESIZE;
    let l = cx.limits(2);
    for row in l.row_min..l.row_max {
        let mut col = l.col_min + (cx.fc(row, l.col_min) & 1) as isize;
        let c = cx.fc(row, col);
        while col < l.col_max {
            let indx = row * CACHESIZE + col;
            let x = t.g(indx, c)
                + (t.g(indx + v, 1) + t.g(indx - v, 1) + t.g(indx - 2, 1) + t.g(indx + 2, 1)
                    - (t.g(indx + v, c) + t.g(indx - v, c) + t.g(indx - 2, c) + t.g(indx + 2, c)))
                    * 0.25;
            t.s(indx, 1, x);
            col += 2;
        }
    }
}

fn dcb_map(cx: &Ctx, t: &Tile, map: &mut [u8]) {
    let l = cx.limits(2);
    let u = CACHESIZE;
    for row in l.row_min..l.row_max {
        for col in l.col_min..l.col_max {
            let indx = row * CACHESIZE + col;
            let p = t.g(indx, 1);
            let (l3, r3, mu, pu) = (t.g(indx - 1, 1), t.g(indx + 1, 1), t.g(indx - u, 1), t.g(indx + u, 1));
            map[indx as usize] = if 4.0 * p > ((l3 + r3) + (mu + pu)) {
                u8::from((cmin(l3, r3) + (l3 + r3)) < (cmin(mu, pu) + (mu + pu)))
            } else {
                u8::from((cmax(l3, r3) + (l3 + r3)) > (cmax(mu, pu) + (mu + pu)))
            };
        }
    }
}

fn map_current(map: &[u8], indx: isize) -> f32 {
    let u = CACHESIZE;
    let v = 2 * CACHESIZE;
    let m = |k: isize| i32::from(map[k as usize]);
    (4 * m(indx) + 2 * (m(indx + u) + m(indx - u) + m(indx + 1) + m(indx - 1)) + m(indx + v) + m(indx - v) + m(indx + 2) + m(indx - 2))
        as f32
}

fn dcb_correction(cx: &Ctx, t: &mut Tile, map: &[u8]) {
    let u = CACHESIZE;
    let l = cx.limits(2);
    for row in l.row_min..l.row_max {
        let mut indx = row * CACHESIZE + l.col_min + (cx.fc(row, l.col_min) & 1) as isize;
        while indx < row * CACHESIZE + l.col_max {
            let current = map_current(map, indx);
            let x = ((16.0 - current) * (t.g(indx - 1, 1) + t.g(indx + 1, 1)) + current * (t.g(indx - u, 1) + t.g(indx + u, 1))) * 0.031_25;
            t.s(indx, 1, x);
            indx += 2;
        }
    }
}

fn dcb_pp(cx: &Ctx, t: &mut Tile) {
    let u = CACHESIZE;
    let l = cx.limits(2);
    for row in l.row_min..l.row_max {
        for col in l.col_min..l.col_max {
            let indx = row * CACHESIZE + col;
            let mut sums = [0.0f32; 3];
            for (k, off) in [-u - 1, -u, -u + 1, -1, 1, u - 1, u, u + 1].into_iter().enumerate() {
                for (c, s) in sums.iter_mut().enumerate() {
                    if k == 0 {
                        *s = t.g(indx + off, c);
                    } else {
                        *s += t.g(indx + off, c);
                    }
                }
            }
            let [mut r1, mut g1, mut b1] = sums;
            r1 *= 0.125;
            g1 *= 0.125;
            b1 *= 0.125;
            r1 += t.g(indx, 1) - g1;
            b1 += t.g(indx, 1) - g1;
            t.s(indx, 0, r1);
            t.s(indx, 2, b1);
        }
    }
}

fn dcb_correction2(cx: &Ctx, t: &mut Tile, map: &[u8]) {
    let u = CACHESIZE;
    let v = 2 * CACHESIZE;
    let l = cx.limits(4);
    for row in l.row_min..l.row_max {
        let start = l.col_min + (cx.fc(row, l.col_min) & 1) as isize;
        let c = cx.fc(row, start);
        let mut indx = row * CACHESIZE + start;
        while indx < row * CACHESIZE + l.col_max {
            let current = map_current(map, indx);
            let x = t.g(indx, c)
                + ((16.0 - current) * (t.g(indx - 1, 1) + t.g(indx + 1, 1) - (t.g(indx + 2, c) + t.g(indx - 2, c)))
                    + current * (t.g(indx - u, 1) + t.g(indx + u, 1) - (t.g(indx + v, c) + t.g(indx - v, c))))
                    * 0.031_25;
            t.s(indx, 1, x);
            indx += 2;
        }
    }
}

fn dcb_refinement(cx: &Ctx, t: &mut Tile, map: &[u8]) {
    let u = CACHESIZE;
    let v = 2 * CACHESIZE;
    let l = cx.limits(4);
    for row in l.row_min..l.row_max {
        let mut col = l.col_min + (cx.fc(row, l.col_min) & 1) as isize;
        let c = cx.fc(row, col);
        while col < l.col_max {
            let indx = row * CACHESIZE + col;
            let current = map_current(map, indx);
            let mut curr_pix = t.g(indx, c);
            let f0 = (t.g(indx - u, 1) + t.g(indx + u, 1)) / (1.0 + 2.0 * curr_pix);
            let f1 = 2.0 * t.g(indx - u, 1) / (1.0 + t.g(indx - v, c) + curr_pix);
            let f2 = 2.0 * t.g(indx + u, 1) / (1.0 + t.g(indx + v, c) + curr_pix);
            let g1 = f0 + f1 + f2;
            let h0 = (t.g(indx - 1, 1) + t.g(indx + 1, 1)) / (1.0 + 2.0 * curr_pix);
            let h1 = 2.0 * t.g(indx - 1, 1) / (1.0 + t.g(indx - 2, c) + curr_pix);
            let h2 = 2.0 * t.g(indx + 1, 1) / (1.0 + t.g(indx + 2, c) + curr_pix);
            let g2 = h0 + h1 + h2;
            curr_pix *= (current * g1 + (16.0 - current) * g2) / 48.0;
            let (a, b, cc, d) = (t.g(indx - 1, 1), t.g(indx + 1, 1), t.g(indx - u, 1), t.g(indx + u, 1));
            let min_val = cmin(a, cmin(b, cmin(cc, d)));
            let max_val = cmax(a, cmax(b, cmax(cc, d)));
            t.s(indx, 1, lim(curr_pix, min_val, max_val));
            col += 2;
        }
    }
}

fn dcb_color_full(cx: &Ctx, t: &mut Tile, chroma: &mut [f32]) {
    let u = CACHESIZE;
    let w = 3 * CACHESIZE;
    let l = cx.limits(3);
    let ch = |chroma: &[f32], i: isize, c: usize| chroma[i as usize * 2 + c];
    for row in 1..CACHESIZE - 1 {
        let mut col = 1 + (cx.fc(row, 1) & 1) as isize;
        let c = cx.fc(row, col);
        let d = c / 2;
        while col < CACHESIZE - 1 {
            let indx = row * CACHESIZE + col;
            chroma[indx as usize * 2 + d] = t.g(indx, c) - t.g(indx, 1);
            col += 2;
        }
    }
    for row in l.row_min..l.row_max {
        let mut col = l.col_min + (cx.fc(row, l.col_min) & 1) as isize;
        let c = 1 - cx.fc(row, col) / 2;
        while col < l.col_max {
            let indx = row * CACHESIZE + col;
            let q = |k: isize| ch(chroma, indx + k, c);
            let f = [
                1.0 / (1.0 + (q(-u - 1) - q(u + 1)).abs() + (q(-u - 1) - q(-w - 3)).abs() + (q(u + 1) - q(-w - 3)).abs()),
                1.0 / (1.0 + (q(-u + 1) - q(u - 1)).abs() + (q(-u + 1) - q(-w + 3)).abs() + (q(u - 1) - q(-w + 3)).abs()),
                1.0 / (1.0 + (q(u - 1) - q(-u + 1)).abs() + (q(u - 1) - q(w + 3)).abs() + (q(-u + 1) - q(w - 3)).abs()),
                1.0 / (1.0 + (q(u + 1) - q(-u - 1)).abs() + (q(u + 1) - q(w - 3)).abs() + (q(-u - 1) - q(w + 3)).abs()),
            ];
            let g = [
                1.325 * q(-u - 1) - 0.175 * q(-w - 3) - 0.075 * (q(-w - 1) + q(-u - 3)),
                1.325 * q(-u + 1) - 0.175 * q(-w + 3) - 0.075 * (q(-w + 1) + q(-u + 3)),
                1.325 * q(u - 1) - 0.175 * q(w - 3) - 0.075 * (q(w - 1) + q(u - 3)),
                1.325 * q(u + 1) - 0.175 * q(w + 3) - 0.075 * (q(w + 1) + q(u + 3)),
            ];
            let x = (f[0] * g[0] + f[1] * g[1] + f[2] * g[2] + f[3] * g[3]) / (f[0] + f[1] + f[2] + f[3]);
            chroma[indx as usize * 2 + c] = x;
            col += 2;
        }
    }
    for row in l.row_min..l.row_max {
        let mut col = l.col_min + (cx.fc(row, l.col_min + 1) & 1) as isize;
        let c0 = cx.fc(row, col + 1) / 2;
        while col < l.col_max {
            let indx = row * CACHESIZE + col;
            let mut c = c0;
            for _d in 0..=1 {
                let q = |k: isize| ch(chroma, indx + k, c);
                let f = [
                    1.0 / (1.0 + (q(-u) - q(u)).abs() + (q(-u) - q(-w)).abs() + (q(u) - q(-w)).abs()),
                    1.0 / (1.0 + (q(1) - q(-1)).abs() + (q(1) - q(3)).abs() + (q(-1) - q(3)).abs()),
                    1.0 / (1.0 + (q(-1) - q(1)).abs() + (q(-1) - q(-3)).abs() + (q(1) - q(-3)).abs()),
                    1.0 / (1.0 + (q(u) - q(-u)).abs() + (q(u) - q(w)).abs() + (q(-u) - q(w)).abs()),
                ];
                let g = [intp(0.875, q(-u), q(-w)), intp(0.875, q(1), q(3)), intp(0.875, q(-1), q(-3)), intp(0.875, q(u), q(w))];
                let x = (f[0] * g[0] + f[1] * g[1] + f[2] * g[2] + f[3] * g[3]) / (f[0] + f[1] + f[2] + f[3]);
                chroma[indx as usize * 2 + c] = x;
                c = 1 - c;
            }
            col += 2;
        }
    }
    for row in l.row_min..l.row_max {
        for col in l.col_min..l.col_max {
            let indx = row * CACHESIZE + col;
            let g = t.g(indx, 1);
            t.s(indx, 0, ch(chroma, indx, 0) + g);
            t.s(indx, 2, ch(chroma, indx, 1) + g);
        }
    }
}

/// Demosaic `raw` (values in [0, 65535]) with DCB (the engine: one iteration, enhancement on).
pub fn dcb_demosaic(width: usize, height: usize, raw: &[f32], cfarray: &CfArray, iterations: i32, dcb_enhance: bool) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(3, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let (w, h) = (width as isize, height as isize);
    let w_tiles = w / TILESIZE + isize::from(w % TILESIZE != 0);
    let h_tiles = h / TILESIZE + isize::from(h % TILESIZE != 0);
    let mut out = Rgb::new(width, height);
    if width > 0 && height > 0 {
        use rayon::prelude::*;
        let strip_len = (TILESIZE as usize) * width;
        out.red
            .par_chunks_mut(strip_len)
            .zip(out.green.par_chunks_mut(strip_len))
            .zip(out.blue.par_chunks_mut(strip_len))
            .enumerate()
            .for_each_init(
                || (Tile { v: vec![0.0; CS2 * 3] }, vec![0.0f32; CS2 * 2], vec![0u8; CS2]),
                |(t, buffer, map), (yt_u, ((red_strip, green_strip), blue_strip))| {
                    let y_tile = yt_u as isize;
                    for x_tile in 0..w_tiles {
                        let cx = Ctx { w, h, x0: x_tile * TILESIZE, y0: y_tile * TILESIZE, cfa: cfarray };
                        t.v.fill(0.0);
                        map.fill(0);
                        fill_raw(&cx, t, raw);
                        if x_tile == 0 || y_tile == 0 || x_tile == w_tiles - 1 || y_tile == h_tiles - 1 {
                            fill_border(&cx, t, 6);
                        }
                        for i in 0..CS2 {
                            buffer[i * 2] = t.v[i * 3];
                            buffer[i * 2 + 1] = t.v[i * 3 + 2];
                        }
                        dcb_hid(&cx, t);
                        for _ in 0..iterations.max(0) {
                            dcb_hid2(&cx, t);
                            dcb_hid2(&cx, t);
                            dcb_hid2(&cx, t);
                            dcb_map(&cx, t, map);
                            dcb_correction(&cx, t, map);
                        }
                        dcb_color(&cx, t);
                        dcb_pp(&cx, t);
                        dcb_map(&cx, t, map);
                        dcb_correction2(&cx, t, map);
                        dcb_map(&cx, t, map);
                        dcb_correction(&cx, t, map);
                        dcb_color(&cx, t);
                        dcb_map(&cx, t, map);
                        dcb_correction(&cx, t, map);
                        dcb_map(&cx, t, map);
                        dcb_correction(&cx, t, map);
                        dcb_map(&cx, t, map);
                        for i in 0..CS2 {
                            t.v[i * 3] = buffer[i * 2];
                            t.v[i * 3 + 2] = buffer[i * 2 + 1];
                        }
                        if dcb_enhance {
                            // `chrm` reuses the `buffer` memory, cleared before use.
                            buffer.fill(0.0);
                            dcb_refinement(&cx, t, map);
                            dcb_color_full(&cx, t, buffer);
                        } else {
                            dcb_color(&cx, t);
                        }
                        let mut y = 0;
                        while y < TILESIZE && cx.y0 + y < h {
                            let mut j = 0;
                            while j < TILESIZE && cx.x0 + j < w {
                                let src = ((y + TILEBORDER) * CACHESIZE + TILEBORDER + j) as usize * 3;
                                let k = (y as usize) * width + (cx.x0 + j) as usize;
                                red_strip[k] = t.v[src];
                                green_strip[k] = t.v[src + 1];
                                blue_strip[k] = t.v[src + 2];
                                j += 1;
                            }
                            y += 1;
                        }
                    }
                },
            );
    }
    bayerborder_demosaic(width, height, 1, raw, &mut out, cfarray)?;
    Ok(out)
}
