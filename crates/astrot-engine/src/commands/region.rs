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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! A region of the frame drawn with the mouse: a box, an ellipse or a freehand outline, as the
//! text a window writes (`x,y,w,h`, `ellipse:x,y,w,h`, `path:x1,y1;x2,y2;...`).

use astrot_core::{Error, Result};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Region {
    Box([i64; 4]),
    Ellipse([f64; 4]),
    Path(Vec<[f64; 2]>),
}

impl Region {
    /// `None` for an empty text.
    pub(super) fn parse(cmd: &str, text: &str) -> Result<Option<Region>> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let bad = || Error::param(cmd, "a region is given as x,y,width,height");
        let numbers = |s: &str| -> Result<Vec<f64>> {
            s.split(',').map(|p| p.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(bad)).collect()
        };
        if let Some(rest) = text.strip_prefix("path:") {
            let points: Vec<[f64; 2]> = rest
                .split(';')
                .filter(|p| !p.trim().is_empty())
                .map(|p| numbers(p).and_then(|v| <[f64; 2]>::try_from(v).map_err(|_| bad())))
                .collect::<Result<_>>()?;
            return Ok((points.len() >= 3).then_some(Region::Path(points)));
        }
        let (ellipse, rest) = text.strip_prefix("ellipse:").map_or((false, text), |r| (true, r));
        let v = <[f64; 4]>::try_from(numbers(rest)?).map_err(|_| bad())?;
        if v[2] <= 0.0 || v[3] <= 0.0 {
            return Ok(None);
        }
        Ok(Some(if ellipse { Region::Ellipse(v) } else { Region::Box(v.map(|x| x as i64)) }))
    }

    /// The region on a frame of `h` rows turned over.
    pub(super) fn turned(&self, h: usize) -> Region {
        let hf = h as f64;
        match self {
            Region::Box([x, y, w, rh]) => Region::Box([*x, h as i64 - y - rh, *w, *rh]),
            Region::Ellipse([x, y, w, rh]) => Region::Ellipse([*x, hf - y - rh, *w, *rh]),
            Region::Path(p) => Region::Path(p.iter().map(|q| [q[0], hf - q[1]]).collect()),
        }
    }

    /// The samples inside the region, row by row.
    pub(super) fn samples(&self, w: usize, h: usize) -> Vec<usize> {
        let (wi, hi) = (w as i64, h as i64);
        // what `row` finds in each row from the first to the last, in their order
        let rows = |first: i64, last: i64, width: i64, row: &(dyn Fn(i64, &mut Vec<usize>) + Sync)| {
            crate::parx::gather_rows((last - first).max(0) as usize, width.max(1) as usize, |k, out| row(first + k as i64, out))
        };
        match self {
            Region::Box([x, y, rw, rh]) => {
                let (x0, x1) = ((*x).clamp(0, wi), (x + rw).clamp(0, wi));
                let (y0, y1) = ((*y).clamp(0, hi), (y + rh).clamp(0, hi));
                rows(y0, y1, x1 - x0, &|r, out| out.extend((x0..x1).map(|c| (r * wi + c) as usize)))
            }
            Region::Ellipse([x, y, rw, rh]) => {
                let (rx, ry) = (rw / 2.0, rh / 2.0);
                let (cx, cy) = (x + rx, y + ry);
                let (y0, y1) = ((y.floor() as i64).clamp(0, hi), ((y + rh).ceil() as i64).clamp(0, hi));
                let (x0, x1) = ((x.floor() as i64).clamp(0, wi), ((x + rw).ceil() as i64).clamp(0, wi));
                rows(y0, y1, x1 - x0, &|r, out| {
                    let inside = |c: &i64| {
                        let (dx, dy) = ((*c as f64 + 0.5 - cx) / rx, (r as f64 + 0.5 - cy) / ry);
                        dx * dx + dy * dy <= 1.0
                    };
                    out.extend((x0..x1).filter(inside).map(|c| (r * wi + c) as usize));
                })
            }
            Region::Path(p) => {
                let lo = p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min).floor().max(0.0) as i64;
                let hi = (p.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max).ceil() as i64).min(hi);
                rows(lo, hi, wi, &|r, out| {
                    // the crossings of the outline with the centres of the row, odd-even
                    let yc = r as f64 + 0.5;
                    let mut xs: Vec<f64> = (0..p.len())
                        .filter_map(|i| {
                            let (a, b) = (p[i], p[(i + 1) % p.len()]);
                            ((a[1] <= yc) != (b[1] <= yc)).then(|| a[0] + (yc - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
                        })
                        .collect();
                    xs.sort_by(f64::total_cmp);
                    for pair in xs.as_chunks::<2>().0 {
                        let c0 = ((pair[0] - 0.5).ceil() as i64).clamp(0, wi);
                        let c1 = ((pair[1] - 0.5).ceil() as i64).clamp(0, wi);
                        out.extend((c0..c1).map(|c| (r * wi + c) as usize));
                    }
                })
            }
        }
    }

    /// The corners of the outline; the sides of a box are cut in sixteen, so that they follow the
    /// sky when they are placed on it.
    pub(super) fn outline(&self) -> Vec<[f64; 2]> {
        match self {
            Region::Box(v) => {
                let [x, y, w, h] = v.map(|n| n as f64);
                let c = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
                (0..64)
                    .map(|k| {
                        let (a, b, t) = (c[k / 16], c[(k / 16 + 1) % 4], (k % 16) as f64 / 16.0);
                        [a[0] * (1.0 - t) + b[0] * t, a[1] * (1.0 - t) + b[1] * t]
                    })
                    .collect()
            }
            Region::Ellipse([x, y, w, h]) => (0..96)
                .map(|k| {
                    let t = k as f64 * std::f64::consts::TAU / 96.0;
                    [x + w / 2.0 * (1.0 + t.cos()), y + h / 2.0 * (1.0 + t.sin())]
                })
                .collect(),
            Region::Path(p) => p.clone(),
        }
    }

    pub(super) fn text(&self) -> String {
        match self {
            Region::Box(v) => format!("{},{},{},{}", v[0], v[1], v[2], v[3]),
            Region::Ellipse(v) => format!("ellipse:{},{},{},{}", v[0], v[1], v[2], v[3]),
            Region::Path(p) => {
                format!("path:{}", p.iter().map(|q| format!("{:.1},{:.1}", q[0], q[1])).collect::<Vec<_>>().join(";"))
            }
        }
    }
}

impl Serialize for Region {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.text())
    }
}

/// A region as its text, as four numbers, or nothing.
pub(super) fn any_region<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Region>, D::Error> {
    use serde::de::Error as _;
    match Value::deserialize(d)? {
        Value::Null => Ok(None),
        Value::String(s) => Region::parse("region", &s).map_err(D::Error::custom),
        Value::Array(a) if a.is_empty() => Ok(None),
        Value::Array(a) => {
            let text: Vec<String> = a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN).to_string()).collect();
            Region::parse("region", &text.join(",")).map_err(D::Error::custom)
        }
        _ => Err(D::Error::custom("a region takes x, y, width and height")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(t: &str) -> Region {
        Region::parse("t", t).expect("reads").expect("a region")
    }

    #[test]
    fn the_shapes_cover_their_samples() {
        assert_eq!(region("1,2,3,2").samples(10, 10), vec![21, 22, 23, 31, 32, 33]);
        assert_eq!(region("8,8,5,5").samples(10, 10).len(), 4, "clipped to the frame");
        let e = region("ellipse:10,10,40,20").samples(100, 100).len() as f64;
        assert!((e - std::f64::consts::PI * 20.0 * 10.0).abs() < 12.0, "{e}");
        assert_eq!(region("path:0,0;4,0;4,4;0,4").samples(10, 10), region("0,0,4,4").samples(10, 10));
        let t = region("path:0,0;20,0;0,20").samples(50, 50).len() as f64;
        assert!((t - 200.0).abs() < 15.0, "{t}");
    }

    #[test]
    fn a_region_turns_over_with_the_frame() {
        let r = region("2,0,3,2");
        assert_eq!(r.turned(10), region("2,8,3,2"));
        assert_eq!(r.turned(10).turned(10), r);
        let p = region("path:1,1;5,1;5,4");
        let count = p.samples(10, 10).len();
        assert_eq!(p.turned(10).samples(10, 10).len(), count);
    }

    #[test]
    fn the_text_reads_back() {
        for t in ["1,2,3,4", "ellipse:1,2,30,4", "path:1.0,2.0;3.0,4.0;5.5,6.0"] {
            assert_eq!(region(&region(t).text()), region(t));
        }
        assert!(Region::parse("t", "").expect("reads").is_none());
        assert!(Region::parse("t", "0,0,0,0").expect("reads").is_none());
        assert!(Region::parse("t", "1,2,3").is_err());
        assert!(Region::parse("t", "a,b,c,d").is_err());
    }
}
