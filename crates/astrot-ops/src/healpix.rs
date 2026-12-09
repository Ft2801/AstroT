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
// This file implements the tessellation and the indexing scheme of K. M. Gorski
// et al., "HEALPix: A Framework for High-Resolution Discretization and Fast
// Analysis of Data Distributed on the Sphere", ApJ 622, 759 (2005), sections 4
// and 5, the projection equations of C. Calabretta and E. Greisen,
// "Representations of celestial coordinates in FITS", A&A 395, 1077 (2002),
// section 5, and the rotation between the equatorial and the galactic system of
// the Hipparcos catalogue (ESA, 1997), volume 1, section 1.5.3.  Only published
// equations are used; no source code of another implementation is copied.
// Written by Ft2801 in 2026.
// -----------------------------------------------------------------------------

//! The tessellation of the sphere of a HEALPix map and the projection of a map onto an image.
//!
//! A map of `nside` divides the sphere into `12 nside^2` cells of equal area. The cells can be
//! numbered along rings of constant latitude ([`Order::Ring`], equations 4-9 of the paper) or
//! inside the twelve base cells with a Z order ([`Order::Nested`], equations 13-18). Both
//! numberings are read here, converted one into the other, and rendered onto a grid.
//!
//! The centre of the output pixel is the point of the whole design. Sampling the corners of a
//! pixel instead produces an image that is an artefact of the sampling: the sky shifts by half a
//! pixel against the grid and the borders of the field fold. Every test below compares a rendered
//! pixel with the analytic value of the sky at that exact direction, and the layer that turns a
//! direction into a cell is checked against `tests/data/healpix_reference.txt`, a table of every
//! ring and nested cell centre of the three smallest maps together with both index permutations.
//!
//! All the angles are radians. Longitudes are reduced to `[0, 2 pi)`, latitudes to `[-pi/2, pi/2]`.

use std::f64::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

/// The rotation of the J2000 equatorial unit vectors into the galactic system: the galactic
/// centre and the north galactic pole are the two fixed points, as in the Hipparcos catalogue.
const EQUATORIAL_TO_GALACTIC: [[f64; 3]; 3] = [
    [-0.0548755604, -0.8734370902, -0.4838350155],
    [0.4941094279, -0.4448296300, 0.7469822445],
    [-0.8676661490, -0.1980763734, 0.4559837762],
];

/// One direction of the sky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    /// Longitude, in `[0, 2 pi)`.
    pub lon: f64,
    /// Latitude, in `[-pi/2, pi/2]`.
    pub lat: f64,
}

impl Sky {
    /// A direction, with the longitude reduced to `[0, 2 pi)` and the latitude clamped.
    pub fn new(lon: f64, lat: f64) -> Self {
        Self { lon: lon.rem_euclid(TAU), lat: lat.clamp(-FRAC_PI_2, FRAC_PI_2) }
    }

    /// The unit vector of the direction.
    pub fn unit(&self) -> [f64; 3] {
        let (sl, cl) = self.lat.sin_cos();
        let (so, co) = self.lon.sin_cos();
        [cl * co, cl * so, sl]
    }

    /// The direction of a unit vector.
    pub fn from_unit(v: [f64; 3]) -> Self {
        Self::new(v[1].atan2(v[0]), v[2].atan2(v[0].hypot(v[1])))
    }

    /// The angular distance to another direction, in radians.
    pub fn distance(&self, other: &Self) -> f64 {
        let (a, b) = (self.unit(), other.unit());
        let cross = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        cross[0].hypot(cross[1]).hypot(cross[2]).atan2(a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
    }

    /// The same direction in the galactic system.
    pub fn to_galactic(&self) -> Self {
        Self::from_unit(rotate(&EQUATORIAL_TO_GALACTIC, self.unit()))
    }

    /// The same direction in the equatorial system.
    pub fn to_equatorial(&self) -> Self {
        Self::from_unit(rotate(&transpose(&EQUATORIAL_TO_GALACTIC), self.unit()))
    }
}

/// A matrix applied to a vector.
fn rotate(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// The transpose of a matrix.
fn transpose(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [[m[0][0], m[1][0], m[2][0]], [m[0][1], m[1][1], m[2][1]], [m[0][2], m[1][2], m[2][2]]]
}

/// The layout of the cells of a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Cells ordered along rings of constant latitude.
    Ring,
    /// Cells ordered in the Z curve of the twelve base cells.
    Nested,
}

impl Order {
    /// Read the `ORDERING` keyword: `RING` or `NESTED`, in any case.
    pub fn parse(text: &str) -> Option<Self> {
        let t = text.trim();
        if t.eq_ignore_ascii_case("ring") {
            Some(Self::Ring)
        } else if t.eq_ignore_ascii_case("nested") || t.eq_ignore_ascii_case("nest") {
            Some(Self::Nested)
        } else {
            None
        }
    }

    /// The word the keyword of a file holds.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ring => "RING",
            Self::Nested => "NESTED",
        }
    }
}

/// The system of the coordinates of a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// Equatorial: right ascension as longitude, declination as latitude.
    Equatorial,
    /// Galactic: galactic longitude and latitude.
    Galactic,
}

impl Frame {
    /// Read the `COORDSYS` keyword: `C` or `EQ` for equatorial, `G` for galactic.
    pub fn parse(text: &str) -> Option<Self> {
        let t = text.trim();
        if t.eq_ignore_ascii_case("c") || t.eq_ignore_ascii_case("eq") || t.eq_ignore_ascii_case("equatorial") {
            Some(Self::Equatorial)
        } else if t.eq_ignore_ascii_case("g") || t.eq_ignore_ascii_case("gal") || t.eq_ignore_ascii_case("galactic") {
            Some(Self::Galactic)
        } else {
            None
        }
    }

    /// The word the keyword of a file holds.
    pub fn name(self) -> &'static str {
        match self {
            Self::Equatorial => "C",
            Self::Galactic => "G",
        }
    }
}

/// One ring of a map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    /// Index of the ring, from `0` at the north pole.
    pub index: u64,
    /// Index of the first cell of the ring in the map.
    pub start: u64,
    /// Number of cells of the ring.
    pub cells: u64,
    /// Latitude of the centres of the ring.
    pub lat: f64,
    /// Offset of the first cell, as a fraction of the step between two cells: `0` or `0.5`.
    pub phase: f64,
}

/// The geometry of a map with `nside` cells along the side of a base cell.
#[derive(Debug, Clone, PartialEq)]
pub struct Healpix {
    /// Number of cells along a side of a base cell.
    pub nside: u64,
    rings: Vec<Ring>,
}

impl Healpix {
    /// The geometry of a map, with the rings built once.
    ///
    /// `nside` must be positive. The tessellation works for any value; the reader of a map checks
    /// the power of two that the standard requires.
    pub fn new(nside: u64) -> Option<Self> {
        if nside == 0 || nside > 1 << 30 {
            return None;
        }
        let n = nside as f64;
        let mut rings = Vec::with_capacity((4 * nside - 1) as usize);
        let mut start = 0u64;
        // North cap: ring `i` (0 based) holds `4 (i + 1)` cells at z = 1 - (i+1)^2 / (3 nside^2).
        for i in 0..nside {
            let k = (i + 1) as f64;
            let z = 1.0 - k * k / (3.0 * n * n);
            rings.push(Ring { index: i, start, cells: 4 * (i + 1), lat: z.clamp(-1.0, 1.0).asin(), phase: 0.5 });
            start += 4 * (i + 1);
        }
        // Equatorial belt: `2 nside` rings of `4 nside` cells at a constant step of z. The
        // longitudes alternate between the two phases, which is the twist of equation 9.
        for i in nside..3 * nside {
            let z = (2.0 * n - (i + 1) as f64) * 2.0 / (3.0 * n);
            let phase = if (i - nside).is_multiple_of(2) { 0.0 } else { 0.5 };
            rings.push(Ring { index: i, start, cells: 4 * nside, lat: z.clamp(-1.0, 1.0).asin(), phase });
            start += 4 * nside;
        }
        // South cap: the mirror of the north one.
        for i in 3 * nside..4 * nside - 1 {
            let k = 4 * nside - 1 - i;
            let z = -1.0 + (k * k) as f64 / (3.0 * n * n);
            rings.push(Ring { index: i, start, cells: 4 * k, lat: z.clamp(-1.0, 1.0).asin(), phase: 0.5 });
            start += 4 * k;
        }
        Some(Self { nside, rings })
    }

    /// Number of cells of the map: `12 nside^2`.
    pub fn npix(&self) -> u64 {
        12 * self.nside * self.nside
    }

    /// Number of rings of the map: `4 nside - 1`.
    pub fn nrings(&self) -> u64 {
        self.rings.len() as u64
    }

    /// The rings of the map, from the north pole down.
    pub fn rings(&self) -> &[Ring] {
        &self.rings
    }

    /// The angular size of a cell, `sqrt(4 pi / npix)`.
    pub fn cell_size(&self) -> f64 {
        (4.0 * PI / self.npix() as f64).sqrt()
    }

    /// The ring with the given one based index, as the equations of the paper number them.
    fn ring_at(&self, number: u64) -> Option<&Ring> {
        self.rings.get(number.checked_sub(1)? as usize)
    }

    /// The ring that holds a cell.
    pub fn ring_of_pixel(&self, ipix: u64) -> Option<Ring> {
        if ipix >= self.npix() {
            return None;
        }
        let k = self.rings.partition_point(|r| r.start + r.cells <= ipix);
        self.rings.get(k).copied()
    }

    /// The direction of the centre of a cell of a ring ordered map.
    pub fn pix2ang_ring(&self, ipix: u64) -> Option<Sky> {
        let ring = self.ring_of_pixel(ipix)?;
        Some(Self::ring_centre(&ring, ipix - ring.start))
    }

    /// The centre of the cell `j` (0 based) of a ring.
    fn ring_centre(ring: &Ring, j: u64) -> Sky {
        Sky::new((j as f64 + ring.phase) * TAU / ring.cells as f64, ring.lat)
    }

    /// The cell of a ring ordered map whose centre is nearest a direction.
    pub fn ang2pix_ring(&self, s: Sky) -> u64 {
        let (ring, j) = self.ring_cell_of(s);
        ring.start + j
    }

    /// The ring nearest a latitude and the cell of that ring nearest a longitude.
    fn ring_cell_of(&self, s: Sky) -> (Ring, u64) {
        let ring = self.nearest_ring(s.lat);
        let step = TAU / ring.cells as f64;
        let wanted = s.lon / step - ring.phase;
        let j = wanted.round().rem_euclid(ring.cells as f64);
        (ring, (j as u64).min(ring.cells - 1))
    }

    /// The ring nearest a latitude.
    fn nearest_ring(&self, lat: f64) -> Ring {
        // The rings are sorted by latitude, from the north pole down.
        let k = self.rings.partition_point(|r| r.lat >= lat).min(self.rings.len() - 1);
        if k == 0 {
            return self.rings[0];
        }
        let (a, b) = (self.rings[k - 1], self.rings[k]);
        if (lat - a.lat).abs() <= (b.lat - lat).abs() { a } else { b }
    }

    /// The direction of the centre of a cell of a nested map.
    pub fn pix2ang_nest(&self, ipix: u64) -> Option<Sky> {
        let ring = self.nested_to_ring(ipix)?;
        self.pix2ang_ring(ring)
    }

    /// The cell of a nested map whose centre is nearest a direction.
    pub fn ang2pix_nest(&self, s: Sky) -> Option<u64> {
        self.ring_to_nested(self.ang2pix_ring(s))
    }

    /// The ring index of a nested index: equation 17 and 18 of the paper, with the twelve ways of
    /// placing the base cells tried in turn.
    pub fn nested_to_ring(&self, ipix: u64) -> Option<u64> {
        let n = self.nside;
        let per_face = n * n;
        let face = ipix / per_face;
        if face >= 12 {
            return None;
        }
        let sub = ipix % per_face;
        let x = gather_even_bits(sub);
        let y = gather_odd_bits(sub);
        let v = x + y;
        let h = x as i64 - y as i64;
        let number = self.face_corner(face).checked_sub(v)?;
        let ring = *self.ring_at(number)?;
        let c = self.face_offset(&ring, face);
        if (h + c) % 2 != 0 {
            return None;
        }
        let j = ((h + c) / 2 - 1).rem_euclid(ring.cells as i64) as u64 + 1;
        Some(ring.start + j - 1)
    }

    /// The nested index of a ring index: the inverse of [`Healpix::nested_to_ring`].
    pub fn ring_to_nested(&self, ipix: u64) -> Option<u64> {
        let ring = self.ring_of_pixel(ipix)?;
        let number = ring.index + 1;
        let j = (ipix - ring.start + 1) as i64;
        let n = self.nside as i64;
        let cells = ring.cells as i64;
        for face in 0..12u64 {
            let v = match self.face_corner(face).checked_sub(number) {
                Some(v) => v as i64,
                None => continue,
            };
            if v > 2 * n - 2 {
                continue;
            }
            let c = self.face_offset(&ring, face);
            let h0 = (2 * j - c).rem_euclid(2 * cells);
            for h in [h0, h0 - 2 * cells] {
                if h.abs() > v || (v + h) % 2 != 0 {
                    continue;
                }
                let (x, y) = ((v + h) / 2, (v - h) / 2);
                if x < 0 || y < 0 || x >= n || y >= n {
                    continue;
                }
                let nested = face * self.nside * self.nside + interleave_bits(x as u64, y as u64);
                debug_assert_eq!(self.nested_to_ring(nested), Some(ipix));
                return Some(nested);
            }
        }
        None
    }

    /// The ring number of the southernmost corner of a base cell: `F1` of equation 11.
    fn face_corner(&self, face: u64) -> u64 {
        let n = self.nside;
        match face / 4 {
            0 => 2 * n - 1,
            1 => 3 * n - 1,
            _ => 4 * n - 1,
        }
    }

    /// The offset of the in-ring index of a base cell: `F2 Nside + s` of equation 18, with the
    /// quarter turn of the base cell along the ring and the shift of the equatorial row.
    fn face_offset(&self, ring: &Ring, face: u64) -> i64 {
        let quarter = (ring.cells / 4) as i64;
        let twist = if ring.phase > 0.25 { 1 } else { 0 };
        let mut c = quarter + 2 - twist;
        c += 2 * (face % 4) as i64 * quarter;
        if face / 4 == 1 {
            c -= quarter;
        }
        c
    }
}

/// The bits of a word taken two at a time: the even ones.
fn gather_even_bits(mut v: u64) -> u64 {
    let mut out = 0u64;
    let mut b = 0;
    while v != 0 {
        out |= (v & 1) << b;
        v >>= 2;
        b += 1;
    }
    out
}

/// The bits of a word taken two at a time: the odd ones.
fn gather_odd_bits(v: u64) -> u64 {
    gather_even_bits(v >> 1)
}

/// Two words woven together, low bits first.
fn interleave_bits(x: u64, y: u64) -> u64 {
    let (mut x, mut y) = (x, y);
    let mut out = 0u64;
    let mut b = 0;
    while x != 0 || y != 0 {
        out |= ((x & 1) << (2 * b)) | ((y & 1) << (2 * b + 1));
        x >>= 1;
        y >>= 1;
        b += 1;
    }
    out
}

/// The projections a map can be rendered into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Projection {
    /// Gnomonic: the tangent plane of a field, which is the projection of a plate solved frame.
    Gnomonic,
    /// Hammer-Aitoff equal area: the whole sky in one ellipse.
    Aitoff,
    /// Mollweide equal area: the whole sky in one ellipse.
    Mollweide,
    /// Cylindrical equidistant: the whole sky in a rectangle.
    Carree,
}

impl Projection {
    /// Read the `-proj=` value of the command.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "tan" | "gnomonic" => Some(Self::Gnomonic),
            "aitoff" | "hammer" => Some(Self::Aitoff),
            "mollweide" | "mol" => Some(Self::Mollweide),
            "car" | "carree" | "equirectangular" | "plate" => Some(Self::Carree),
            _ => None,
        }
    }

    /// The word the command line uses.
    pub fn name(self) -> &'static str {
        match self {
            Self::Gnomonic => "tan",
            Self::Aitoff => "aitoff",
            Self::Mollweide => "mollweide",
            Self::Carree => "car",
        }
    }

    /// True when the projection covers the whole sky, so the grid comes from its size alone.
    pub fn is_all_sky(self) -> bool {
        !matches!(self, Self::Gnomonic)
    }
}

/// How the value of a direction is read from the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpolation {
    /// The value of the cell whose centre is nearest.
    Nearest,
    /// The weighted value of the six nearest cell centres.
    Bilinear,
}

impl Interpolation {
    /// Read the `-interp=` value of the command.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "nearest" | "near" => Some(Self::Nearest),
            "bilinear" | "linear" => Some(Self::Bilinear),
            _ => None,
        }
    }

    /// The word the command line uses.
    pub fn name(self) -> &'static str {
        match self {
            Self::Nearest => "nearest",
            Self::Bilinear => "bilinear",
        }
    }
}

/// A map in memory: one value per cell.
#[derive(Debug, Clone, PartialEq)]
pub struct Map {
    /// The geometry of the map.
    pub healpix: Healpix,
    /// The layout of the cells.
    pub order: Order,
    /// The system of the coordinates of the map.
    pub frame: Frame,
    /// One value per cell, in the order of the file.
    pub values: Vec<f32>,
}

impl Map {
    /// A map from its parts. The number of values must be `12 nside^2`.
    pub fn new(nside: u64, order: Order, frame: Frame, values: Vec<f32>) -> Option<Self> {
        let healpix = Healpix::new(nside)?;
        if values.len() as u64 != healpix.npix() {
            return None;
        }
        Some(Self { healpix, order, frame, values })
    }

    /// The index of the cell nearest a direction.
    pub fn cell_of(&self, s: Sky) -> Option<u64> {
        match self.order {
            Order::Ring => Some(self.healpix.ang2pix_ring(s)),
            Order::Nested => self.healpix.ang2pix_nest(s),
        }
    }

    /// The cell held by a direction, read as a value of the map.
    pub fn value_at(&self, index: u64) -> f32 {
        self.values.get(index as usize).copied().unwrap_or(0.0)
    }

    /// The value of the cell that holds a direction, by nearest centre.
    pub fn sample_nearest(&self, s: Sky) -> f32 {
        self.cell_of(s).map(|i| self.value_at(i)).unwrap_or(0.0)
    }

    /// The value of a direction from the nearest cell centres.
    ///
    /// The cell under the direction and the eight cells found a cell size away surround it; each
    /// weighs `(1 - d / 3 dmin)^4`, where `d` is its distance to the direction and `dmin` the
    /// distance to the nearest centre, so the cell under the direction weighs about one and the
    /// weight of the others falls away with their distance. The result is smooth across the
    /// borders of the cells and always stays inside the range of the values it mixes.
    pub fn sample_bilinear(&self, s: Sky) -> f32 {
        let mut cells = [u64::MAX; 9];
        let mut count = 0usize;
        if let Some(first) = self.cell_of(s) {
            cells[0] = first;
            count = 1;
        }
        let step = self.healpix.cell_size();
        for k in 0..8 {
            let bearing = k as f64 * FRAC_PI_2 * 0.5;
            if let Some(probe) = self.cell_of(advance(s, bearing, step))
                && !cells[..count].contains(&probe)
                && count < cells.len()
            {
                cells[count] = probe;
                count += 1;
            }
        }
        if count == 0 {
            return 0.0;
        }
        let mut nearest = f64::INFINITY;
        let mut centres = [(0.0f64, 0.0f32); 9];
        for (slot, index) in centres.iter_mut().zip(cells[..count].iter()) {
            let distance = match self.cell_centre(*index) {
                Some(c) => c.distance(&s),
                None => f64::INFINITY,
            };
            nearest = nearest.min(distance);
            *slot = (distance, self.value_at(*index));
        }
        let span = nearest * 3.0;
        let (mut sum, mut total) = (0.0f64, 0.0f64);
        for (distance, value) in centres[..count].iter() {
            let w = if span > 0.0 {
                (1.0 - (distance / span).min(1.0)).powi(4)
            } else if *distance <= 0.0 {
                1.0
            } else {
                0.0
            };
            sum += w * f64::from(*value);
            total += w;
        }
        if total > 0.0 { (sum / total) as f32 } else { self.sample_nearest(s) }
    }

    /// The centre of a cell, whatever the order of the map.
    fn cell_centre(&self, index: u64) -> Option<Sky> {
        match self.order {
            Order::Ring => self.healpix.pix2ang_ring(index),
            Order::Nested => self.healpix.pix2ang_nest(index),
        }
    }

    /// Render the map on a grid, reading the directions of the grid in `grid_frame`.
    ///
    /// The result holds `width * height` values in row major order, counted from the top row; a
    /// pixel that falls outside the figure of the projection is `f32::NAN`.
    pub fn render(&self, grid: &Grid, interpolation: Interpolation, grid_frame: Frame) -> Vec<f32> {
        let mut out = vec![f32::NAN; grid.width * grid.height];
        if grid.width == 0 || grid.height == 0 {
            return out;
        }
        crate::parx::chunks_exact_mut_enum(&mut out, grid.width, |y, row| {
            for (x, slot) in row.iter_mut().enumerate() {
                let Some(direction) = grid.direction(x, y) else { continue };
                let direction = if grid_frame == self.frame {
                    direction
                } else if grid_frame == Frame::Galactic {
                    direction.to_equatorial()
                } else {
                    direction.to_galactic()
                };
                *slot = match interpolation {
                    Interpolation::Nearest => self.sample_nearest(direction),
                    Interpolation::Bilinear => self.sample_bilinear(direction),
                };
            }
        });
        out
    }
}

/// The point reached from a direction by walking `distance` along a great circle.
fn advance(from: Sky, bearing: f64, distance: f64) -> Sky {
    let (sin_lat, cos_lat) = from.lat.sin_cos();
    let (sin_d, cos_d) = distance.sin_cos();
    let cos_b = bearing.cos();
    if cos_lat.abs() < 1.0e-12 {
        // At a pole every bearing is the same meridian: the walk only changes the latitude.
        let sign = if from.lat > 0.0 { -1.0 } else { 1.0 };
        return Sky::new(from.lon + bearing, from.lat + sign * distance);
    }
    let lat = (sin_lat * cos_d + cos_lat * sin_d * cos_b).clamp(-1.0, 1.0).asin();
    let dlon = (bearing.sin() * sin_d * cos_lat).atan2(cos_d - sin_lat * lat.sin());
    Sky::new(from.lon + dlon, lat)
}

/// The geometry of the output image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// Number of columns.
    pub width: usize,
    /// Number of rows.
    pub height: usize,
    /// Centre of the field: the tangent point of the gnomonic projection and the middle meridian
    /// of the all-sky ones.
    pub centre: Sky,
    /// Angular size of a pixel, in radians. It is used by the gnomonic and cylindrical
    /// projections; the two equal-area ones take their shape from the size of the image alone.
    pub scale: f64,
    /// The projection.
    pub projection: Projection,
}

impl Grid {
    /// The grid of a gnomonic field of `width` by `height` pixels of `scale` radians.
    pub fn tangent(centre: Sky, scale: f64, width: usize, height: usize) -> Self {
        Self { width, height, centre, scale, projection: Projection::Gnomonic }
    }

    /// The grid of a whole-sky projection `width` pixels wide and `height` pixels high.
    pub fn all_sky(projection: Projection, centre: Sky, width: usize, height: usize) -> Self {
        Self { width, height, centre, scale: TAU / width.max(1) as f64, projection }
    }

    /// The direction of the centre of the pixel at column `x` and row `y`, with the row counted
    /// from the top of the image. The left of the image is east, the top is north, as on the sky.
    /// `None` where the pixel falls outside the figure of the projection.
    pub fn direction(&self, x: usize, y: usize) -> Option<Sky> {
        if self.width == 0 || self.height == 0 || self.scale <= 0.0 {
            return None;
        }
        let right = 2.0 * (x as f64 + 0.5) / self.width as f64 - 1.0;
        let up = 1.0 - 2.0 * (y as f64 + 0.5) / self.height as f64;
        match self.projection {
            Projection::Gnomonic => {
                let xi = -right * self.width as f64 * 0.5 * self.scale;
                let eta = up * self.height as f64 * 0.5 * self.scale;
                let rho = xi.hypot(eta);
                if rho >= FRAC_PI_2 {
                    return None;
                }
                if rho == 0.0 {
                    return Some(self.centre);
                }
                let (sin_lat, cos_lat) = self.centre.lat.sin_cos();
                // The angular distance from the tangent point is the arctangent of the radius.
                let (sin_c, cos_c) = rho.atan().sin_cos();
                let lat = (cos_c * sin_lat + eta * sin_c * cos_lat / rho).clamp(-1.0, 1.0).asin();
                let lon = self.centre.lon + (xi * sin_c).atan2(rho * cos_lat * cos_c - eta * sin_lat * sin_c);
                Some(Sky::new(lon, lat))
            }
            Projection::Carree => Some(Sky::new(self.centre.lon - right * PI, up * FRAC_PI_2)),
            Projection::Mollweide => {
                let theta = up.clamp(-1.0, 1.0).asin();
                let lat = ((2.0 * theta + (2.0 * theta).sin()) / PI).clamp(-1.0, 1.0).asin();
                let cos_theta = theta.cos();
                // The figure of the projection is the ellipse that inscribes the rectangle.
                if right.abs() > cos_theta {
                    return None;
                }
                if cos_theta.abs() < 1.0e-12 {
                    return Some(Sky::new(self.centre.lon, lat));
                }
                let lon = self.centre.lon - PI * right / cos_theta;
                Some(Sky::new(lon, lat))
            }
            Projection::Aitoff => {
                // The figure of the projection is the unit circle in the coordinates of the image.
                if right * right + up * up > 1.0 {
                    return None;
                }
                let z2 = 1.0 - 0.5 * right * right - 0.5 * up * up;
                let z = z2.sqrt();
                // The half longitude comes from the pair (cos half, sin half) of the projection:
                // the arctangent of the two has to be used, because past the middle of the figure
                // the cosine is negative and a plain arctangent would fold the far hemisphere.
                let lon = self.centre.lon - 2.0 * (SQRT_2 * z * right).atan2(2.0 * z2 - 1.0);
                let lat = (SQRT_2 * z * up).clamp(-1.0, 1.0).asin();
                Some(Sky::new(lon, lat))
            }
        }
    }

    /// The position of a direction on the grid, counted from the top left corner of the image:
    /// the inverse of [`Grid::direction`].
    pub fn position_of(&self, s: Sky) -> Option<(f64, f64)> {
        if self.width == 0 || self.height == 0 || self.scale <= 0.0 {
            return None;
        }
        let delta = {
            let d = (s.lon - self.centre.lon).rem_euclid(TAU);
            if d > PI { d - TAU } else { d }
        };
        let (right, up) = match self.projection {
            Projection::Gnomonic => {
                let (sin_lat, cos_lat) = self.centre.lat.sin_cos();
                let (sin_p, cos_p) = s.lat.sin_cos();
                let cos_c = sin_p * sin_lat + cos_p * cos_lat * delta.cos();
                if cos_c <= 0.0 {
                    return None;
                }
                let xi = cos_p * delta.sin() / cos_c;
                let eta = (sin_p * cos_lat - cos_p * sin_lat * delta.cos()) / cos_c;
                (-xi / (self.width as f64 * 0.5 * self.scale), eta / (self.height as f64 * 0.5 * self.scale))
            }
            Projection::Carree => (-delta / PI, s.lat / FRAC_PI_2),
            Projection::Mollweide => {
                let theta = mollweide_theta(s.lat);
                (-delta * theta.cos() / PI, theta.sin())
            }
            Projection::Aitoff => {
                let denominator = (1.0 + s.lat.cos() * (delta / 2.0).cos()).sqrt();
                (-s.lat.cos() * (delta / 2.0).sin() / denominator, s.lat.sin() / denominator)
            }
        };
        let px = (right + 1.0) * 0.5 * self.width as f64;
        let py = (1.0 - up) * 0.5 * self.height as f64;
        if !(-1.0..=self.width as f64 + 1.0).contains(&px) || !(-1.0..=self.height as f64 + 1.0).contains(&py) {
            return None;
        }
        Some((px, py))
    }
}

/// The auxiliary angle of the Mollweide projection for a latitude: `2 t + sin 2 t = pi sin lat`,
/// solved by bisection, which cannot leave the branch of the solution.
fn mollweide_theta(lat: f64) -> f64 {
    let target = PI * lat.sin();
    let (mut low, mut high) = (-FRAC_PI_2, FRAC_PI_2);
    for _ in 0..80 {
        let mid = 0.5 * (low + high);
        if 2.0 * mid + (2.0 * mid).sin() < target {
            low = mid;
        } else {
            high = mid;
        }
    }
    0.5 * (low + high)
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm3(v: [f64; 3]) -> [f64; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 0.0 { [v[0] / len, v[1] / len, v[2] / len] } else { [0.0, 0.0, 1.0] }
}

type PolyEdge = ([f64; 3], [f64; 3], [f64; 3]);

/// Oriented great-circle edges `(a, b, inward_normal)` of a convex spherical polygon.
fn poly_edges(vertices: &[Sky]) -> Option<Vec<PolyEdge>> {
    if vertices.len() < 3 {
        return None;
    }
    let pts: Vec<[f64; 3]> = vertices.iter().map(Sky::unit).collect();
    let mut sum = [0.0, 0.0, 0.0];
    for p in &pts {
        sum[0] += p[0];
        sum[1] += p[1];
        sum[2] += p[2];
    }
    let interior = norm3(sum);
    let mut edges = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let c = cross3(a, b);
        let len = dot3(c, c).sqrt();
        if len <= 1e-14 {
            continue;
        }
        let n = [c[0] / len, c[1] / len, c[2] / len];
        if dot3(n, interior) >= 0.0 {
            edges.push((a, b, n));
        } else {
            edges.push((b, a, [-n[0], -n[1], -n[2]]));
        }
    }
    (!edges.is_empty()).then_some(edges)
}

/// Minimum spherical angular distance (radians) from unit vector `p` to a convex spherical polygon.
fn dist_to_poly(p: [f64; 3], edges: &[([f64; 3], [f64; 3], [f64; 3])]) -> f64 {
    if edges.iter().all(|(_, _, n)| dot3(*n, p) >= -1e-12) {
        return 0.0;
    }
    let mut best = PI;
    for &(a, b, n) in edges {
        let d_a = dot3(p, a).clamp(-1.0, 1.0).acos();
        let d_b = dot3(p, b).clamp(-1.0, 1.0).acos();
        best = best.min(d_a).min(d_b);
        let side = dot3(p, n);
        let proj = [p[0] - side * n[0], p[1] - side * n[1], p[2] - side * n[2]];
        let plen = dot3(proj, proj).sqrt();
        if plen > 1e-12 {
            let u = [proj[0] / plen, proj[1] / plen, proj[2] / plen];
            if dot3(cross3(a, u), n) >= 0.0 && dot3(cross3(u, b), n) >= 0.0 {
                best = best.min(side.abs().clamp(0.0, 1.0).asin());
            }
        }
    }
    best
}

/// Level 1 (`nside = 2`) and level 8 (`nside = 256`) NESTED HEALPix pixels overlapping a convex
/// spherical footprint polygon (inclusive).
pub fn footprint_nest_pixels(vertices: &[Sky]) -> Option<(Vec<u64>, Vec<u64>)> {
    let edges = poly_edges(vertices)?;
    let mut levels: Vec<Healpix> = Vec::with_capacity(8);
    for l in 1..=8u32 {
        levels.push(Healpix::new(1u64 << l)?);
    }
    let hp_low = &levels[0];
    let hp_high = &levels[7];
    // Conservative bounding radius for pruning at each hierarchy level (1..=8).
    let prune_r = |lvl_idx: usize| -> f64 {
        let cs = levels[lvl_idx].cell_size();
        if lvl_idx == 0 { 0.85 } else { 1.50 * cs }
    };
    let leaf_r = 1.15 * hp_high.cell_size();

    let mut low_set = std::collections::BTreeSet::new();
    let mut high_set = std::collections::BTreeSet::new();

    // Seed with exact vertices, edge midpoints and polygon interior.
    let mut seeds: Vec<Sky> = vertices.to_vec();
    for i in 0..vertices.len() {
        let a = vertices[i].unit();
        let b = vertices[(i + 1) % vertices.len()].unit();
        seeds.push(Sky::from_unit(norm3([a[0] + b[0], a[1] + b[1], a[2] + b[2]])));
    }
    let mut center = [0.0, 0.0, 0.0];
    for v in vertices {
        let u = v.unit();
        center[0] += u[0];
        center[1] += u[1];
        center[2] += u[2];
    }
    seeds.push(Sky::from_unit(norm3(center)));
    for s in seeds {
        if let Some(p) = hp_low.ang2pix_nest(s) {
            low_set.insert(p);
        }
        if let Some(p) = hp_high.ang2pix_nest(s) {
            high_set.insert(p);
        }
    }

    // Hierarchical traversal from level 1 (index 0, 48 cells) down to level 8 (index 7).
    // Note: `prune_r(0)` is a generous search bound for descending into finer children, so we do
    // NOT add unrefined candidates directly to `low_set`; `low_set` receives seeds + parents of
    // matched level-8 pixels (`p8 >> 14`).
    let mut queue: Vec<(usize, u64)> = Vec::new();
    for p1 in 0..hp_low.npix() {
        if let Some(c) = hp_low.pix2ang_nest(p1)
            && dist_to_poly(c.unit(), &edges) <= prune_r(0)
        {
            queue.push((0, p1));
        }
    }
    while let Some((lvl_idx, pix)) = queue.pop() {
        let next_idx = lvl_idx + 1;
        let next_hp = &levels[next_idx];
        let limit = if next_idx == 7 { leaf_r } else { prune_r(next_idx) };
        for child in 0..4u64 {
            let npix = pix * 4 + child;
            if let Some(c) = next_hp.pix2ang_nest(npix)
                && dist_to_poly(c.unit(), &edges) <= limit
            {
                if next_idx == 7 {
                    high_set.insert(npix);
                } else {
                    queue.push((next_idx, npix));
                }
            }
        }
    }
    // Every level-8 parent is also present in level-1.
    for &p8 in &high_set {
        low_set.insert(p8 >> 14);
    }
    Some((low_set.into_iter().collect(), high_set.into_iter().collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference table of every centre and both index permutations of the three smallest maps.
    const REFERENCE: &str = include_str!("../tests/data/healpix_reference.txt");

    fn centres(kind: &str) -> Vec<(u64, u64, f64, f64)> {
        REFERENCE
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut it = l.split_whitespace();
                if it.next()? != kind {
                    return None;
                }
                Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?))
            })
            .collect()
    }

    fn permutation(kind: &str) -> Vec<(u64, u64, u64)> {
        REFERENCE
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut it = l.split_whitespace();
                if it.next()? != kind {
                    return None;
                }
                Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?))
            })
            .collect()
    }

    /// The angular difference of two latitudes and longitudes, in degrees.
    fn angle_gap(a: f64, b: f64) -> f64 {
        let d = (a - b).abs() % 360.0;
        d.min(360.0 - d)
    }

    #[test]
    fn a_map_holds_twelve_nside_squared_cells_in_four_nside_minus_one_rings() {
        for nside in [1u64, 2, 4, 8, 16, 64, 128] {
            let h = Healpix::new(nside).expect("nside");
            assert_eq!(h.npix(), 12 * nside * nside, "nside {nside}");
            assert_eq!(h.nrings(), 4 * nside - 1, "nside {nside}");
            let total: u64 = h.rings().iter().map(|r| r.cells).sum();
            assert_eq!(total, h.npix(), "the rings cover the map, nside {nside}");
            let mut expected = 0;
            for r in h.rings() {
                assert_eq!(r.start, expected, "nside {nside}, ring {}", r.index);
                assert!(matches!(r.phase, p if p == 0.0 || p == 0.5), "nside {nside}, ring {}", r.index);
                expected += r.cells;
            }
        }
        assert!(Healpix::new(0).is_none());
    }

    #[test]
    fn the_cells_of_the_belt_are_rectangles_of_equal_area() {
        // The cells of the equatorial belt are bounded by iso-latitude lines at the mid planes of
        // the rings and by meridians: each one is a rectangle of `2 / (3 nside)` by `2 pi / 4 nside`
        // of solid angle, which is exactly the area of the map divided by the number of cells.
        for nside in [1u64, 2, 3, 8, 32] {
            let h = Healpix::new(nside).expect("nside");
            let rings = h.rings();
            let target = 4.0 * PI / h.npix() as f64;
            // The belt is the rows between the two rings that carry the corners of the base
            // cells, that is the rows that lie strictly between z = -2/3 and z = 2/3.
            let belt = (nside as usize)..(3 * nside as usize - 1);
            for i in belt.clone() {
                let r = rings[i];
                assert_eq!(r.cells, 4 * nside, "nside {nside}, ring {}", r.index);
                let z_hi = 0.5 * (r.lat.sin() + rings[i - 1].lat.sin());
                let z_lo = 0.5 * (r.lat.sin() + rings[i + 1].lat.sin());
                let solid = (TAU / r.cells as f64) * (z_hi - z_lo);
                assert!((solid - target).abs() / target < 1.0e-12, "nside {nside}, ring {}: {solid} against {target}", r.index);
            }
            // The two caps hold the area the belt leaves, which the equal area construction turns
            // into the same surface for each of their cells.
            let belt_cells = belt.len() as f64 * 4.0 * nside as f64;
            let cap_cells = h.npix() as f64 - belt_cells;
            let cap_area = 4.0 * PI - belt_cells * target;
            assert!((cap_area / cap_cells - target).abs() / target < 1.0e-12, "nside {nside}: {cap_area} over {cap_cells}");
            assert_eq!(cap_cells, 4.0 * (nside * nside + nside) as f64, "nside {nside}");
        }
    }

    #[test]
    fn the_smallest_map_matches_the_published_layout() {
        // nside 1: three rings of four cells, at z = 2/3, 0 and -2/3, the first at 45 degrees.
        let h = Healpix::new(1).expect("nside 1");
        let centres: Vec<Sky> = (0..12).filter_map(|i| h.pix2ang_ring(i)).collect();
        assert_eq!(centres.len(), 12);
        for k in 0..4 {
            assert!((centres[k].lat.sin() - 2.0 / 3.0).abs() < 1e-15, "row one, cell {k}");
            assert!(centres[4 + k].lat.sin().abs() < 1e-15, "row two, cell {k}");
            assert!((centres[8 + k].lat.sin() + 2.0 / 3.0).abs() < 1e-15, "row three, cell {k}");
        }
        for k in 0..4 {
            assert!((centres[k].lon - (k as f64 + 0.5) * FRAC_PI_2).abs() < 1e-15);
            assert!((centres[4 + k].lon - k as f64 * FRAC_PI_2).abs() < 1e-15);
        }
    }

    #[test]
    fn the_second_map_puts_its_first_cell_where_the_published_tables_do() {
        // nside 2: the first cell sits at z = 1 - 1/12 and longitude 45 degrees, and the last one
        // mirrors it in the south.
        let h = Healpix::new(2).expect("nside 2");
        let s = h.pix2ang_ring(0).expect("cell 0");
        assert!((s.lat.sin() - (1.0 - 1.0 / 12.0)).abs() < 1e-15, "{}", s.lat.sin());
        assert!((s.lon - PI / 4.0).abs() < 1e-15, "{}", s.lon);
        let last = h.pix2ang_ring(h.npix() - 1).expect("last cell");
        assert!((last.lat.sin() + (1.0 - 1.0 / 12.0)).abs() < 1e-15, "{}", last.lat.sin());
    }

    #[test]
    fn the_centres_match_the_reference_table() {
        for kind in ["ring", "nest"] {
            let rows = centres(kind);
            assert!(rows.len() >= 250, "{kind}: only {} rows", rows.len());
            for (nside, ipix, lat_deg, lon_deg) in rows {
                let h = Healpix::new(nside).expect("nside");
                let s = if kind == "ring" { h.pix2ang_ring(ipix) } else { h.pix2ang_nest(ipix) }.expect("cell");
                let (lat, lon) = (s.lat.to_degrees(), s.lon.to_degrees());
                assert!(angle_gap(lat, lat_deg) < 1.0e-8, "{kind} nside {nside} cell {ipix}: latitude {lat} against {lat_deg}");
                assert!(angle_gap(lon, lon_deg) < 1.0e-8, "{kind} nside {nside} cell {ipix}: longitude {lon} against {lon_deg}");
            }
        }
    }

    #[test]
    fn the_two_orderings_are_the_published_permutation_of_each_other() {
        for kind in ["ring2nest", "nest2ring"] {
            let rows = permutation(kind);
            assert_eq!(rows.len(), 12 + 48 + 192, "{kind}");
            for (nside, ipix, target) in rows {
                let h = Healpix::new(nside).expect("nside");
                let got = if kind == "ring2nest" { h.ring_to_nested(ipix) } else { h.nested_to_ring(ipix) };
                assert_eq!(got, Some(target), "{kind} nside {nside} cell {ipix}");
            }
        }
    }

    #[test]
    fn every_cell_centre_finds_its_own_cell_back() {
        for nside in [1u64, 2, 3, 4, 8, 16, 64] {
            let h = Healpix::new(nside).expect("nside");
            for i in 0..h.npix() {
                let sky = h.pix2ang_ring(i).expect("cell");
                assert_eq!(h.ang2pix_ring(sky), i, "ring, nside {nside}, cell {i}");
            }
        }
        for nside in [1u64, 2, 4, 8, 16, 64] {
            let h = Healpix::new(nside).expect("nside");
            for i in 0..h.npix() {
                let sky = h.pix2ang_nest(i).expect("cell");
                assert_eq!(h.ang2pix_nest(sky), Some(i), "nested, nside {nside}, cell {i}");
            }
        }
    }

    #[test]
    fn the_two_orderings_cover_the_same_cells_of_the_sphere() {
        for nside in [1u64, 2, 4, 8, 32] {
            let h = Healpix::new(nside).expect("nside");
            let mut ring_centres: Vec<(i64, i64)> = (0..h.npix())
                .map(|i| {
                    let s = h.pix2ang_ring(i).expect("cell");
                    ((s.lat.sin() * 1e12) as i64, (s.lon * 1e10) as i64)
                })
                .collect();
            let mut nest_centres: Vec<(i64, i64)> = (0..h.npix())
                .map(|i| {
                    let s = h.pix2ang_nest(i).expect("cell");
                    ((s.lat.sin() * 1e12) as i64, (s.lon * 1e10) as i64)
                })
                .collect();
            ring_centres.sort_unstable();
            nest_centres.sort_unstable();
            assert_eq!(ring_centres, nest_centres, "nside {nside}");
        }
    }

    #[test]
    fn every_cell_of_a_map_is_reachable_from_the_sky() {
        let h = Healpix::new(4).expect("nside");
        let mut seen = std::collections::HashSet::new();
        for i in 0..=180 {
            let lat = -FRAC_PI_2 + PI * i as f64 / 180.0;
            for j in 0..96 {
                let index = h.ang2pix_ring(Sky::new(TAU * j as f64 / 96.0, lat));
                assert!(index < h.npix());
                seen.insert(index);
            }
        }
        assert_eq!(seen.len() as u64, h.npix(), "every cell is reachable");
    }

    /// A smooth analytic sky, used to measure what the rendering writes.
    fn sky_value(s: Sky) -> f64 {
        0.5 + 0.5 * (2.0 * s.lon).cos() * s.lat.cos()
    }

    fn map_of(nside: u64, order: Order) -> Map {
        let h = Healpix::new(nside).expect("nside");
        let values: Vec<f32> = (0..h.npix())
            .map(|i| {
                let s = if order == Order::Ring { h.pix2ang_ring(i) } else { h.pix2ang_nest(i) }.expect("cell");
                sky_value(s) as f32
            })
            .collect();
        Map::new(nside, order, Frame::Equatorial, values).expect("map")
    }

    #[test]
    fn the_rendered_pixel_is_the_centre_of_the_sky_it_covers() {
        // A map fine against the grid: what a pixel gets has to be the sky at its centre, and the
        // error of the sampling has to stay inside the size of a cell of the map.
        for order in [Order::Ring, Order::Nested] {
            let map = map_of(512, order);
            let cell = map.healpix.cell_size();
            let grid = Grid::tangent(Sky::new(1.2, 0.4), TAU / 360.0, 41, 41);
            let (mut worst_bilinear, mut worst_nearest) = (0.0f64, 0.0f64);
            for y in (0..41).step_by(10) {
                for x in (0..41).step_by(10) {
                    let centre = grid.direction(x, y).expect("inside the field");
                    let truth = sky_value(centre);
                    worst_bilinear = worst_bilinear.max((f64::from(map.sample_bilinear(centre)) - truth).abs());
                    worst_nearest = worst_nearest.max((f64::from(map.sample_nearest(centre)) - truth).abs());
                }
            }
            // The sky function moves by at most one unit of value per radian and a cell of nside
            // 512 is 2 milliradians across, so a whole cell cannot move the value by more.
            assert!(worst_bilinear < 0.006, "{order:?}: bilinear error {worst_bilinear}, cell {cell}");
            assert!(worst_nearest < 0.006, "{order:?}: nearest error {worst_nearest}, cell {cell}");
        }
    }

    #[test]
    fn the_centre_of_a_pixel_beats_the_corner_of_the_same_pixel() {
        // The regression this module exists for: a corner sample is off by half a pixel of sky.
        let map = map_of(512, Order::Ring);
        let scale = TAU / 360.0;
        let grid = Grid::tangent(Sky::new(0.7, 0.1), scale, 21, 21);
        let (mut centre_error, mut corner_error) = (0.0f64, 0.0f64);
        for y in 0..21 {
            for x in 0..21 {
                let centre = grid.direction(x, y).expect("inside");
                let truth = sky_value(centre);
                centre_error += (f64::from(map.sample_bilinear(centre)) - truth).abs();
                // The corner of the pixel, half a pixel away in each direction.
                let corner = Sky::new(centre.lon - 0.5 * scale / centre.lat.cos().max(1e-6), centre.lat + 0.5 * scale);
                corner_error += (f64::from(map.sample_bilinear(corner)) - truth).abs();
            }
        }
        assert!(centre_error < corner_error, "centre {centre_error} against corner {corner_error}");
    }

    #[test]
    fn the_pole_of_a_map_renders_as_the_value_of_the_pole() {
        for order in [Order::Ring, Order::Nested] {
            let map = map_of(64, order);
            let grid = Grid::tangent(Sky::new(0.0, FRAC_PI_2), TAU / 360.0, 21, 21);
            let centre = grid.direction(10, 10).expect("the pole is inside");
            let value = f64::from(map.sample_nearest(centre));
            assert!((value - sky_value(centre)).abs() < 0.02, "{order:?}: {value}");
        }
    }

    #[test]
    fn the_samples_stay_inside_the_range_of_the_values_they_mix() {
        let map = map_of(16, Order::Ring);
        let low = map.values.iter().copied().fold(f32::INFINITY, f32::min);
        let high = map.values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        for i in 0..500 {
            let s = Sky::new(TAU * i as f64 / 137.0, -FRAC_PI_2 + PI * (i % 71) as f64 / 71.0);
            let v = map.sample_bilinear(s);
            assert!(v >= low - 1e-6 && v <= high + 1e-6, "sample {i}: {v} outside [{low}, {high}]");
        }
    }

    #[test]
    fn the_projections_are_invertible() {
        let cases = [
            (Projection::Gnomonic, Sky::new(3.4, 0.2), 200usize, 120usize, 0.004),
            (Projection::Carree, Sky::new(0.0, 0.0), 200, 100, 0.05),
            (Projection::Mollweide, Sky::new(0.0, 0.0), 200, 100, 0.05),
            (Projection::Aitoff, Sky::new(0.0, 0.0), 200, 100, 0.05),
        ];
        for (projection, centre, width, height, scale) in cases {
            let grid = if projection.is_all_sky() {
                Grid::all_sky(projection, centre, width, height)
            } else {
                Grid::tangent(centre, scale, width, height)
            };
            let mut checked = 0;
            for y in (0..height).step_by(3) {
                for x in (0..width).step_by(3) {
                    let Some(sky) = grid.direction(x, y) else { continue };
                    let Some((px, py)) = grid.position_of(sky) else {
                        panic!("{projection:?}: the direction of ({x},{y}) falls outside the grid");
                    };
                    assert!(
                        (px - (x as f64 + 0.5)).abs() < 1e-6 && (py - (y as f64 + 0.5)).abs() < 1e-6,
                        "{projection:?} at ({x},{y}) comes back at ({px},{py})"
                    );
                    checked += 1;
                }
            }
            assert!(checked > 100, "{projection:?}: only {checked} pixels checked");
        }
    }

    #[test]
    fn the_all_sky_projections_put_the_centre_of_the_figure_in_the_middle() {
        for projection in [Projection::Mollweide, Projection::Aitoff, Projection::Carree] {
            let grid = Grid::all_sky(projection, Sky::new(0.3, 0.0), 200, 100);
            let (px, py) = grid.position_of(Sky::new(0.3, 0.0)).expect("the centre of the map");
            assert!((px - 100.0).abs() < 1e-9 && (py - 50.0).abs() < 1e-9, "{projection:?}: ({px},{py})");
            // The rows on either side of the middle line are at opposite latitudes.
            let above = grid.direction(100, 49).expect("above the middle");
            let below = grid.direction(100, 50).expect("below the middle");
            assert!((above.lat + below.lat).abs() < 1e-9, "{projection:?}: {} {}", above.lat, below.lat);
            // East is to the left of the image, as on the sky.
            let east = grid.direction(80, 50).expect("left of the middle");
            let west = grid.direction(120, 50).expect("right of the middle");
            let east_delta = (east.lon - 0.3).rem_euclid(TAU);
            let west_delta = (west.lon - 0.3).rem_euclid(TAU);
            assert!(east_delta < PI && west_delta > PI, "{projection:?}: {east_delta} {west_delta}");
        }
    }

    #[test]
    fn the_frame_rotation_puts_the_galactic_centre_at_zero() {
        // The galactic centre and the north galactic pole, as the rotation defines them.
        let centre = Sky::new(266.405_f64.to_radians(), (-28.936_f64).to_radians()).to_galactic();
        assert!(Sky::new(0.0, 0.0).distance(&centre) < 1e-5, "galactic centre at {} {}", centre.lon, centre.lat);
        let pole = Sky::new(192.85948_f64.to_radians(), 27.12825_f64.to_radians()).to_galactic();
        assert!(Sky::new(0.0, FRAC_PI_2).distance(&pole) < 1e-5, "north galactic pole at {} {}", pole.lon, pole.lat);
        // The rotation is a rotation: it preserves the distance between two directions, to the
        // precision of the published matrix.
        let (a, b) = (Sky::new(1.0, 0.5), Sky::new(2.5, -0.3));
        assert!((a.distance(&b) - a.to_galactic().distance(&b.to_galactic())).abs() < 1e-9);
        // And it comes back.
        let back = a.to_galactic().to_equatorial();
        assert!(back.distance(&a) < 1e-9, "{}", back.distance(&a));
    }

    #[test]
    fn footprint_nest_pixels_covers_small_quad_with_level1_and_level8_parents() {
        let corners = [
            Sky::new(44.5_f64.to_radians(), 41.3_f64.to_radians()),
            Sky::new(45.5_f64.to_radians(), 41.3_f64.to_radians()),
            Sky::new(45.5_f64.to_radians(), 42.3_f64.to_radians()),
            Sky::new(44.5_f64.to_radians(), 42.3_f64.to_radians()),
        ];
        let (low, high) = footprint_nest_pixels(&corners).expect("footprint");
        assert!(!low.is_empty() && low.len() <= 4, "level 1: {low:?}");
        assert!(!high.is_empty(), "level 8 must be non-empty");
        let hp8 = Healpix::new(256).expect("256");
        for &c in &corners {
            let p8 = hp8.ang2pix_nest(c).expect("corner pixel");
            assert!(high.contains(&p8), "corner pixel {p8} missing");
        }
        for &p8 in &high {
            assert!(low.contains(&(p8 >> 14)), "parent of {p8} missing in {low:?}");
        }
        // Check wraparound across RA = 0 deg.
        let wrap = [
            Sky::new(359.5_f64.to_radians(), -0.5_f64.to_radians()),
            Sky::new(0.5_f64.to_radians(), -0.5_f64.to_radians()),
            Sky::new(0.5_f64.to_radians(), 0.5_f64.to_radians()),
            Sky::new(359.5_f64.to_radians(), 0.5_f64.to_radians()),
        ];
        let (w_low, w_high) = footprint_nest_pixels(&wrap).expect("wrap footprint");
        assert!(!w_low.is_empty() && !w_high.is_empty() && w_high.len() < 200);
    }
}
