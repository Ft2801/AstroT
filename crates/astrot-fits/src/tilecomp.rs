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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Card, CardValue, Error, Result};

use crate::Hdu;
use crate::card::format_card;
use crate::source::Source;

const BLOCK: usize = 2880;

/// Default RICE block size (`ZVAL1`).
pub const DEFAULT_NBLOCK: usize = 32;

/// Compression algorithm, as named by `ZCMPTYPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressType {
    Rice1,
    GZip1,
    GZip2,
    /// FITS HCOMPRESS_1 (integer H-transform; float tiles are quantized first).
    HCompress,
}

impl CompressType {
    pub fn zcmptype(self) -> &'static str {
        match self {
            Self::Rice1 => "RICE_1",
            Self::GZip1 => "GZIP_1",
            Self::GZip2 => "GZIP_2",
            Self::HCompress => "HCOMPRESS_1",
        }
    }
}

// ---------------------------------------------------------------------------
// RICE codec (port of CFITSIO ricecomp.c)
// ---------------------------------------------------------------------------

/// `(fsbits, fsmax)` per storage depth, from `fits_rcomp*`: 1 byte -> 3/6,
/// 2 bytes -> 4/14, 4 bytes -> 5/25.
fn rice_params(bytepix: usize) -> Result<(i32, i32)> {
    match bytepix {
        1 => Ok((3, 6)),
        2 => Ok((4, 14)),
        4 => Ok((5, 25)),
        other => Err(Error::format("FITS", format!("RICE invalid BYTEPIX {other}"))),
    }
}

struct BitWriter {
    out: Vec<u8>,
    bitbuffer: u32,
    bits_to_go: i32,
}

impl BitWriter {
    fn new() -> Self {
        Self { out: Vec::new(), bitbuffer: 0, bits_to_go: 8 }
    }

    /// CFITSIO `putcbuf`.
    #[inline]
    fn putcbuf(&mut self, c: u8) {
        self.out.push(c);
    }

    /// CFITSIO `output_nbits` (R. White bit_output.c): appends the low `n`
    /// bits of `bits` to the MSB-first bit stream; `n` in 1..=32.
    fn output_nbits(&mut self, bits: u32, n: i32) {
        static MASK: [u32; 33] = {
            let mut m = [0u32; 33];
            let mut i = 1usize;
            while i < 33 {
                m[i] = if i >= 32 { u32::MAX } else { (1u32 << i) - 1 };
                i += 1;
            }
            m
        };
        if n <= 0 {
            return;
        }
        let mut lbitbuffer = self.bitbuffer;
        let mut lbits_to_go = self.bits_to_go;
        let mut n = n;
        if lbits_to_go + n > 32 {
            // Put out the top `lbits_to_go` bits first (0 < lbits_to_go <= 8).
            lbitbuffer <<= lbits_to_go;
            lbitbuffer |= (bits >> (n - lbits_to_go)) & MASK[lbits_to_go as usize];
            self.putcbuf((lbitbuffer & 0xff) as u8);
            n -= lbits_to_go;
            lbits_to_go = 8;
        }
        lbitbuffer <<= n;
        lbitbuffer |= bits & MASK[n as usize];
        lbits_to_go -= n;
        while lbits_to_go <= 0 {
            // Bit buffer full: put out the top 8 bits.
            self.putcbuf(((lbitbuffer >> (-lbits_to_go)) & 0xff) as u8);
            lbits_to_go += 8;
        }
        self.bitbuffer = lbitbuffer;
        self.bits_to_go = lbits_to_go;
    }

    /// CFITSIO `done_outputing_bits`: flush the pending partial byte.
    fn finish(mut self) -> Vec<u8> {
        if self.bits_to_go != 8 {
            let shifted = (self.bitbuffer << self.bits_to_go) as u8;
            self.putcbuf(shifted);
        }
        self.out
    }
}

/// Port of CFITSIO `fits_rcomp_byte` / `fits_rcomp_short` / `fits_rcomp`.
///
/// `samples` holds one storage-width value per pixel, bit-cast into u32
/// (unsigned bytes for 8-bit, unsigned shorts for 16-bit, raw bits for
/// 32-bit).  The difference arithmetic wraps inside `bytepix` bytes exactly
/// like the C version wraps in char/short/int temporaries.
pub fn rice_compress(samples: &[u32], bytepix: usize, nblock: usize) -> Vec<u8> {
    if samples.is_empty() {
        return Vec::new();
    }
    let (fsbits, fsmax) = rice_params(bytepix).unwrap_or((5, 25));
    let bbits = 1i32 << fsbits;
    let width = (bytepix * 8) as u32;
    let mask_width: u32 = if width >= 32 { u32::MAX } else { (1u32 << width) - 1 };
    let n = samples.len();
    let nblock = nblock.max(1);
    let mut w = BitWriter::new();

    // First sample written raw (big-endian bit order of output_nbits).
    w.output_nbits(samples[0] & mask_width, width as i32);
    let mut lastpix = samples[0];

    let mut i = 0usize;
    while i < n {
        let thisblock = (n - i).min(nblock);
        let mut diff = vec![0u32; thisblock];
        let mut pixelsum = 0.0f64;
        for (j, d) in diff.iter_mut().enumerate() {
            let nextpix = samples[i + j];
            let delta = nextpix.wrapping_sub(lastpix) & mask_width;
            // Interpret the wrapped difference as signed at the storage width.
            let signed: i64 = match bytepix {
                1 => delta as u8 as i8 as i64,
                2 => delta as u16 as i16 as i64,
                _ => delta as i32 as i64,
            };
            let mapped: i64 = if signed < 0 { !(signed << 1) } else { signed << 1 };
            *d = mapped as u64 as u32;
            pixelsum += f64::from(*d);
            lastpix = nextpix;
        }
        // Number of bits to split from the block sum; cfitsio truncates the
        // double to the sample-sized unsigned type before shifting right.
        let mut dpsum = (pixelsum - (thisblock / 2) as f64 - 1.0) / thisblock as f64;
        if dpsum < 0.0 {
            dpsum = 0.0;
        }
        let mut psum: u32 = match bytepix {
            1 => u32::from(dpsum as u8) >> 1,
            2 => u32::from(dpsum as u16) >> 1,
            _ => (dpsum as u32) >> 1,
        };
        let mut fs = 0i32;
        while psum > 0 {
            fs += 1;
            psum >>= 1;
        }

        if fs >= fsmax {
            // Special high entropy case: raw differences, no Rice coding.
            w.output_nbits((fsmax + 1) as u32, fsbits);
            for d in &diff {
                w.output_nbits(*d, bbits);
            }
        } else if fs == 0 && pixelsum == 0.0 {
            // Special low entropy case: a lone zero ID.
            w.output_nbits(0, fsbits);
        } else {
            w.output_nbits((fs + 1) as u32, fsbits);
            let fsu = fs as u32;
            let fsmask: u32 = if fsu >= 32 { u32::MAX } else { (1u32 << fsu) - 1 };
            for &v in &diff {
                let top: u32 = if fsu >= 32 { 0 } else { v >> fsu };
                // Unary: `top` zeros then a one.
                if w.bits_to_go > top as i32 {
                    w.bitbuffer = (w.bitbuffer << (top + 1)) | 1;
                    w.bits_to_go -= top as i32 + 1;
                } else {
                    w.bitbuffer <<= w.bits_to_go;
                    let byte = (w.bitbuffer & 0xff) as u8;
                    w.putcbuf(byte);
                    // Faithful port: `for (top -= lbits_to_go; top >= 8; top -= 8)`
                    // then the single terminating one-bit.
                    let mut remaining = top as i32 - w.bits_to_go;
                    while remaining >= 8 {
                        w.putcbuf(0);
                        remaining -= 8;
                    }
                    w.bitbuffer = 1;
                    w.bits_to_go = 7 - remaining;
                }
                if fs > 0 {
                    w.bitbuffer <<= fsu;
                    w.bitbuffer |= v & fsmask;
                    w.bits_to_go -= fs;
                    while w.bits_to_go <= 0 {
                        let byte = (w.bitbuffer >> (-w.bits_to_go)) as u8;
                        w.putcbuf(byte);
                        w.bits_to_go += 8;
                    }
                }
            }
        }
        i += nblock;
    }
    w.finish()
}

/// `nonzero_count` table of CFITSIO: position (1-based from LSB side count of
/// used bits) of the most significant set bit; index 0 is unreachable in
/// decoding because the caller loops until the buffer byte is non-zero.
const fn build_nonzero_count() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 1usize;
    while i < 256 {
        let mut b = i as u32;
        let mut c = 0u32;
        while b > 0 {
            c += 1;
            b >>= 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}
static NONZERO_COUNT: [u32; 256] = build_nonzero_count();

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    b: u32,
    nbits: i32,
}

impl<'a> BitReader<'a> {
    /// CFITSIO `safe_read_byte`.
    #[inline]
    fn safe_read_byte(&mut self) -> Option<u32> {
        let v = u32::from(*self.data.get(self.pos)?);
        self.pos += 1;
        Some(v)
    }
}

/// Port of CFITSIO `fits_rdecomp_byte` / `fits_rdecomp_short` / `fits_rdecomp`.
pub fn rice_decompress(input: &[u8], nx: usize, bytepix: usize, nblock: usize) -> Result<Vec<u32>> {
    let err = || Error::format("FITS", "RICE decompression error: malformed compressed stream");
    if nx == 0 {
        return Ok(Vec::new());
    }
    let nblock = nblock.max(1);
    let (fsbits, fsmax) = rice_params(bytepix)?;
    let bbits = (1i32 << fsbits) as u32;
    let width = bytepix * 8;
    let mask_width: u32 = if width >= 32 { u32::MAX } else { (1u32 << width) - 1 };
    if input.len() < bytepix {
        return Err(err());
    }
    // First sample: big-endian raw bytes.
    let mut first: u32 = 0;
    for &c in &input[..bytepix.min(input.len())] {
        first = (first << 8) | u32::from(c);
    }
    let mut r = BitReader { data: input, pos: bytepix, b: 0, nbits: 8 };
    r.b = r.safe_read_byte().ok_or_else(err)?;

    let mut out = Vec::with_capacity(nx);
    let mut lastpix = first;
    let mut i = 0usize;
    while i < nx {
        // Read the fsbits ID bits.
        r.nbits -= fsbits;
        while r.nbits < 0 {
            let byte = r.safe_read_byte().ok_or_else(err)?;
            r.b = (r.b << 8) | byte;
            r.nbits += 8;
        }
        let fs = ((r.b >> r.nbits) as i32) - 1;
        r.b &= if r.nbits >= 32 { u32::MAX } else { (1u32 << r.nbits) - 1 };

        let imax = (i + nblock).min(nx);
        if fs < 0 {
            while i < imax {
                out.push(lastpix);
                i += 1;
            }
        } else if fs == fsmax {
            while i < imax {
                let k: i32 = bbits as i32 - r.nbits;
                let mut diff: u32 = if k >= 32 { 0 } else { r.b << k };
                let mut kk = k - 8;
                while kk >= 0 {
                    r.b = r.safe_read_byte().ok_or_else(err)?;
                    diff |= r.b << kk;
                    kk -= 8;
                }
                if r.nbits > 0 {
                    r.b = r.safe_read_byte().ok_or_else(err)?;
                    diff |= r.b >> (-kk);
                    r.b &= if r.nbits >= 32 { u32::MAX } else { (1u32 << r.nbits) - 1 };
                } else {
                    r.b = 0;
                }
                let value = if diff & 1 == 0 { diff >> 1 } else { !(diff >> 1) };
                let t = value.wrapping_add(lastpix) & mask_width;
                out.push(t);
                lastpix = t;
                i += 1;
            }
        } else {
            let fsu = fs as u32;
            while i < imax {
                while r.b == 0 {
                    r.nbits += 8;
                    r.b = r.safe_read_byte().ok_or_else(err)?;
                }
                let nzero = (r.nbits as u32).wrapping_sub(NONZERO_COUNT[(r.b & 0xff) as usize]);
                r.nbits -= nzero as i32 + 1;
                if r.nbits < 0 {
                    return Err(err());
                }
                r.b ^= 1u32 << r.nbits;
                r.nbits -= fs;
                while r.nbits < 0 {
                    let byte = r.safe_read_byte().ok_or_else(err)?;
                    r.b = (r.b << 8) | byte;
                    r.nbits += 8;
                }
                let diff = (nzero << fsu) | (r.b >> r.nbits);
                r.b &= if r.nbits >= 32 { u32::MAX } else { (1u32 << r.nbits) - 1 };
                let value = if diff & 1 == 0 { diff >> 1 } else { !(diff >> 1) };
                let t = value.wrapping_add(lastpix) & mask_width;
                out.push(t);
                lastpix = t;
                i += 1;
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// GZIP helpers (fits_shuffle_* / unshuffle_* of CFITSIO for GZIP_2)
// ---------------------------------------------------------------------------

/// GZIP_2 byte-plane shuffle: `out[i * n + j] = input[j * esize + i]`
/// mirrored by `fits_shuffle_*bytes` in CFITSIO.
pub fn gzip_shuffle(input: &[u8], esize: usize) -> Vec<u8> {
    if esize <= 1 {
        return input.to_vec();
    }
    let n = input.len() / esize;
    let mut out = vec![0u8; input.len()];
    for j in 0..n {
        crate::parx::chunks_mut_enum(&mut (out)[..], n, |i, row_out| {
            if i >= esize {
                return;
            }
            row_out[j] = input[j * esize + i];
        });
    }
    // Trailing partial element (when the tile row is not a multiple of esize,
    // which never happens for whole tiles of scalar samples, kept for safety).
    out.extend_from_slice(&input[n * esize..]);
    out
}

/// Inverse of [`gzip_shuffle`].
pub fn gzip_unshuffle(input: &[u8], esize: usize) -> Vec<u8> {
    gzip_shuffle(input, n_unshuffle(input, esize))
}

fn n_unshuffle(input: &[u8], esize: usize) -> usize {
    if esize <= 1 || input.is_empty() {
        return 1;
    }
    input.len() / esize
}

/// gzip (RFC1952) compress; the FITS convention requires the gzip wrapper.
pub fn gzip_compress(data: &[u8]) -> Result<Vec<u8>> {
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Write;
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data).map_err(|e| Error::format("FITS", format!("gzip compress failed: {e}")))?;
    enc.finish().map_err(|e| Error::format("FITS", format!("gzip compress failed: {e}")))
}

/// gzip decompress, tolerant of the zlib/raw deflate streams produced by some
/// older writers of the convention.
pub fn gzip_decompress(data: &[u8]) -> Result<Vec<u8>> {
    use std::io::Read;
    let fz = || Error::format("FITS", "gzip decompress failed");
    let mut out = Vec::new();
    let mut gz = flate2::read::GzDecoder::new(data);
    if gz.read_to_end(&mut out).is_ok() {
        return Ok(out);
    }
    let mut zl = flate2::read::ZlibDecoder::new(data);
    out.clear();
    if zl.read_to_end(&mut out).is_ok() {
        return Ok(out);
    }
    let mut df = flate2::read::DeflateDecoder::new(data);
    out.clear();
    if df.read_to_end(&mut out).is_ok() {
        return Ok(out);
    }
    Err(fz())
}

// ---------------------------------------------------------------------------
// Floating point quantization (port of CFITSIO quantize.c, write NO_DITHER)
// ---------------------------------------------------------------------------

/// NULL sentinel written to quantized integer tiles (`NULL_VALUE` in C).
const NULL_VALUE_I32: i32 = -2_147_483_647;
/// Zero-valued float sentinel under `SUBTRACTIVE_DITHER_2` (`ZERO_VALUE` in C).
const ZERO_VALUE_I32: i32 = -2_147_483_646;
const N_RESERVED_VALUES: f64 = 10.0;
/// Length of the CFITSIO random number table (\`N_RANDOM\`).
pub const N_RANDOM: usize = 10000;

/// Port of CFITSIO `fits_init_randoms` (imcompress.c): the portable sequence
/// of `seed = 16807 * seed mod 2147483647` floats, starting from seed 1; the
/// 10000th seed must be 1043618065. The table is built once, like the C one.
pub fn fits_rand_value() -> &'static [f32; N_RANDOM] {
    use std::sync::OnceLock;
    static R: OnceLock<[f32; N_RANDOM]> = OnceLock::new();
    R.get_or_init(|| {
        let a = 16807.0f64;
        let m = 2147483647.0f64;
        let mut seed: f64 = 1.0;
        let mut out = [0f32; N_RANDOM];
        #[allow(clippy::needless_range_loop)]
        for ii in 0..N_RANDOM {
            let temp = a * seed;
            seed = temp - m * (temp / m) as i64 as f64;
            out[ii] = (seed / m) as f32;
        }
        assert_eq!(seed as i64, 1043618065, "CFITSIO random sequence checksum");
        out
    })
}

/// Dithering method for float quantization (`dither_method` in cfitsio).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DitherMethod {
    /// Deterministic quantization (cfitsio `NO_DITHER`).
    NoDither,
    /// Subtractively dithered, zero-valued pixels preserved exactly
    /// (`SUBTRACTIVE_DITHER_2`, the method the engine forces in
    /// `fits_compress` to avoid border artifacts in stacking).
    Subtractive2,
    /// CFITSIO subtractive dithering without the zero-preserving sentinel.
    Subtractive1,
}

#[inline]
fn nint(x: f64) -> i32 {
    if x >= 0.0 { (x + 0.5) as i32 } else { (x - 0.5) as i32 }
}

/// Classic Wirth quickselect returning the lower median, ported from CFITSIO
/// `quick_select_float` (median position `(n - 1) / 2` of the sorted array).
fn quick_select_f32(arr: &mut [f32]) -> f32 {
    let n = arr.len();
    let low = 0isize;
    let high = n as isize - 1;
    let median = (n as isize - 1) / 2;
    let (mut low, mut high) = (low, high);
    loop {
        if high <= low {
            return arr[median as usize];
        }
        if high == low + 1 {
            if arr[low as usize] > arr[high as usize] {
                arr.swap(low as usize, high as usize);
            }
            return arr[median as usize];
        }
        let middle = (low + high) / 2;
        if arr[middle as usize] > arr[high as usize] {
            arr.swap(middle as usize, high as usize);
        }
        if arr[low as usize] > arr[high as usize] {
            arr.swap(low as usize, high as usize);
        }
        if arr[middle as usize] < arr[low as usize] {
            arr.swap(middle as usize, low as usize);
        }
        arr.swap(middle as usize, (low + 1) as usize);
        let mut ll = low + 1;
        let mut hh = high;
        loop {
            loop {
                ll += 1;
                if arr[low as usize].partial_cmp(&arr[ll as usize]) != Some(std::cmp::Ordering::Greater) {
                    break;
                }
            }
            loop {
                hh -= 1;
                if arr[hh as usize].partial_cmp(&arr[low as usize]) != Some(std::cmp::Ordering::Greater) {
                    break;
                }
            }
            if hh < ll {
                break;
            }
            arr.swap(ll as usize, hh as usize);
        }
        arr.swap(low as usize, hh as usize);
        if hh <= median {
            low = ll;
        }
        if hh >= median {
            high = hh - 1;
        }
    }
}

/// Median of a row of difference values, per `FnNoise{3,5}`: quickselect for
/// n > 1, plain value otherwise.
fn select_median(values: &mut [f32]) -> f64 {
    match values.len() {
        0 => 0.0,
        _ => f64::from(quick_select_f32(values)),
    }
}

/// Sorted-mean centre of a values list, mirroring the `qsort` + midpoint half
/// of `FnNoise5` on the per-row median arrays.
fn centre_median(values: &mut [f64]) -> f64 {
    let n = values.len();
    if n == 0 {
        return 0.0;
    }
    let (lo, hi) = crate::parx::mid_pair_total64(values).unwrap_or((0.0, 0.0));
    (lo + hi) / 2.0
}

/// Port of CFITSIO `FnNoise5_float`: returns
/// `(ngood, min, max, noise2, noise3, noise5)` estimate over image rows; no
/// null pixels (AstroT frames are fully defined at this layer).
fn fn_noise5(array: &[f32], nx: usize, ny: usize) -> (usize, f32, f32, f64, f64, f64) {
    let (mut nx, mut ny) = (nx, ny);
    let mut ngoodpix = 0usize;
    let (mut xmin, mut xmax) = (f32::MAX, -f32::MAX);
    if nx < 9 {
        nx *= ny;
        ny = 1;
    }
    if nx < 9 {
        for &v in &array[..nx.min(array.len())] {
            if v < xmin {
                xmin = v;
            }
            if v > xmax {
                xmax = v;
            }
            ngoodpix += 1;
        }
        return (ngoodpix, xmin, xmax, 0.0, 0.0, 0.0);
    }
    let mut diffs2: Vec<f64> = Vec::with_capacity(ny);
    let mut diffs3: Vec<f64> = Vec::with_capacity(ny);
    let mut diffs5: Vec<f64> = Vec::with_capacity(ny);
    let mut d2: Vec<f32> = Vec::with_capacity(nx);
    let mut d3: Vec<f32> = Vec::with_capacity(nx);
    let mut d5: Vec<f32> = Vec::with_capacity(nx);
    for jj in 0..ny {
        let row = &array[jj * nx..jj * nx + nx];
        let mut v: [f32; 9] = [0.0; 9];
        let mut idx = 0usize;
        // Load the first 8 pixels of the row into v1..v8.
        for slot in v.iter_mut().take(8) {
            *slot = row[idx];
            let val = *slot;
            if val < xmin {
                xmin = val;
            }
            if val > xmax {
                xmax = val;
            }
            idx += 1;
        }
        ngoodpix += 8.min(nx);
        d2.clear();
        d3.clear();
        d5.clear();
        for (ii, &v9) in row.iter().enumerate().skip(8) {
            let _ = ii;
            v[8] = v9;
            if v9 < xmin {
                xmin = v9;
            }
            if v9 > xmax {
                xmax = v9;
            }
            let (v1, v3, v4, v5, v6, v7) = (v[0], v[2], v[3], v[4], v[5], v[6]);
            let v8 = v[7];
            let _ = v8;
            if !(v5 == v6 && v6 == v7) {
                d2.push((v5 - v7).abs());
            }
            if !(v3 == v4 && v4 == v5 && v5 == v6 && v6 == v7) {
                d3.push((2.0 * v5 - v3 - v7).abs());
                d5.push((6.0 * v5 - 4.0 * v3 - 4.0 * v7 + v1 + v9).abs());
            } else {
                ngoodpix += 1;
            }
            v.rotate_left(1);
            idx += 1;
            let _ = idx;
        }
        ngoodpix += d3.len();
        if !d2.is_empty() {
            diffs2.push(select_median(&mut d2));
        }
        if !d3.is_empty() {
            diffs3.push(select_median(&mut d3));
            diffs5.push(select_median(&mut d5));
        }
    }
    let n2 = 1.0483579 * centre_median(&mut diffs2);
    let n3 = 0.6052697 * centre_median(&mut diffs3);
    let n5 = 0.1772048 * centre_median(&mut diffs5);
    (ngoodpix, xmin, xmax, n2, n3, n5)
}

/// Port of CFITSIO `FnNoise3_float` (3rd order, no-nulls at this layer).
fn fn_noise3(array: &[f32], nx: usize, ny: usize) -> (usize, f32, f32, f64) {
    let (mut nx, mut ny) = (nx, ny);
    let mut ngoodpix = 0usize;
    let (mut xmin, mut xmax) = (f32::MAX, -f32::MAX);
    if nx < 5 {
        nx *= ny;
        ny = 1;
    }
    if nx < 5 {
        for &v in &array[..nx.min(array.len())] {
            if v < xmin {
                xmin = v;
            }
            if v > xmax {
                xmax = v;
            }
            ngoodpix += 1;
        }
        return (ngoodpix, xmin, xmax, 0.0);
    }
    let mut diffs: Vec<f64> = Vec::with_capacity(ny);
    for jj in 0..ny {
        let row = &array[jj * nx..jj * nx + nx];
        let mut v: [f32; 5] = [0.0; 5];
        // Load the first four valid pixels, tracking the range.
        for (k, slot) in v.iter_mut().enumerate().take(4) {
            let val = row[k];
            *slot = val;
            if val < xmin {
                xmin = val;
            }
            if val > xmax {
                xmax = val;
            }
        }
        ngoodpix += 4.min(nx);
        let mut dv: Vec<f32> = Vec::with_capacity(nx);
        for &v5 in row.iter().skip(4) {
            v[4] = v5;
            if v5 < xmin {
                xmin = v5;
            }
            if v5 > xmax {
                xmax = v5;
            }
            if !(v[0] == v[1] && v[1] == v[2] && v[2] == v[3] && v[3] == v5) {
                dv.push((2.0 * v[2] - v[0] - v5).abs());
            } else {
                ngoodpix += 1;
            }
            v.rotate_left(1);
        }
        ngoodpix += dv.len() + 4;
        if !dv.is_empty() {
            diffs.push(select_median(&mut dv));
        }
    }
    let noise = 0.6052697 * centre_median(&mut diffs);
    (ngoodpix, xmin, xmax, noise)
}

/// Result of quantizing one tile.
#[derive(Debug)]
pub struct Quantized {
    /// Quantized values (`i32`, for RICE input); each value scales back as
    /// `v = q * bscale + bzero`.
    pub idata: Vec<i32>,
    pub bscale: f64,
    pub bzero: f64,
}

/// Port of CFITSIO `fits_quantize_float` driven with `row = 0` (deterministic
/// quantization, dithering disabled).  Returns `None` when quantization
/// is impossible (zero noise delta or overflowing range) so the caller can
/// fall back to raw storage for that tile, like CFITSIO does.
pub fn quantize_f32(fdata: &[f32], nx: usize, ny: usize, qlevel_in: f64) -> Option<Quantized> {
    quantize_f32_dither(fdata, nx, ny, qlevel_in, 0, 0, DitherMethod::NoDither)
}

/// Port of CFITSIO `fits_quantize_float` driven the way `imcomp_compress_tile`
/// does for the engine's `.fz` writes: the tile row index `tile_row` combined with
/// `dither_seed` gives `irow = tile_row + dither_seed - 1`; with `irow > 0` the
/// quantized integers are dithered against the global CFITSIO random stream
/// (`fits_rand_value`), with `SUBTRACTIVE_DITHER_2` preserving exact zeros.
/// Returns `None` when the tile cannot be quantized (raw-storage fallback).
pub fn quantize_f32_dither(
    fdata: &[f32],
    nx: usize,
    ny: usize,
    qlevel_in: f64,
    tile_row: u64,
    dither_seed: u64,
    method: DitherMethod,
) -> Option<Quantized> {
    // CFITSIO: any method turns dithering on only when irow > 0.
    let irow: u64 = if dither_seed > 0 { tile_row + dither_seed - 1 } else { 0 };
    let dithering = method != DitherMethod::NoDither && irow > 0;

    // An isolated pixel has no noise estimate; writing zero would lose it.
    // Non-finite samples must also take the lossless GZIP fallback.
    if fdata.len() <= 1 || fdata.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let (qlevel, delta_abs) = if qlevel_in < 0.0 { (qlevel_in, -qlevel_in) } else { (qlevel_in, 0.0) };
    let (_ng, minval, maxval, delta) = if qlevel_in >= 0.0 {
        let (_ngood, minv, maxv, n2, n3, n5) = fn_noise5(fdata, nx, ny);
        let mut stdev = n3;
        if n2 != 0.0 && n2 < stdev {
            stdev = n2;
        }
        if n5 != 0.0 && n5 < stdev {
            stdev = n5;
        }
        let delta = if qlevel == 0.0 { stdev / 4.0 } else { stdev / qlevel };
        (_ngood, minv, maxv, delta)
    } else {
        let (_ngood, minv, maxv, _n) = fn_noise3(fdata, nx, ny);
        (_ngood, minv, maxv, delta_abs)
    };
    if delta == 0.0 {
        return None;
    }
    let range = (f64::from(maxval) - f64::from(minval)) / delta;
    if range > 2.0 * 2_147_483_647.0 - N_RESERVED_VALUES {
        return None;
    }
    // Return all-positive values when possible (RICE is more efficient).
    let zeropt = if (f64::from(maxval) - f64::from(minval)) / delta < 2_147_483_647.0 - N_RESERVED_VALUES {
        let mut zp = f64::from(minval);
        // Fudge the zero point to an integer multiple of delta so repeated
        // fpack/funpack cycles scale identically.
        let iqfactor = (zp / delta + 0.5) as i64;
        zp = iqfactor as f64 * delta;
        zp
    } else {
        (f64::from(minval) + f64::from(maxval)) / 2.0
    };
    let idata: Vec<i32> = if !dithering {
        crate::parx::map_collect(fdata, |&v| nint((f64::from(v) - zeropt) / delta))
    } else {
        let rand = fits_rand_value();
        let mut iseed = ((irow - 1) % N_RANDOM as u64) as usize;
        let mut nextrand = (f64::from(rand[iseed]) * 500.0) as usize;
        let mut out = Vec::with_capacity(fdata.len());
        for &v in fdata {
            let q = if method == DitherMethod::Subtractive2 && v == 0.0 {
                // Any pixel with a value of 0.0, dithered or not: the zero
                // values are exactly preserved (CFITSIO ZERO_VALUE sentinel).
                ZERO_VALUE_I32
            } else {
                nint((f64::from(v) - zeropt) / delta + f64::from(rand[nextrand]) - 0.5)
            };
            out.push(q);
            nextrand += 1;
            if nextrand == N_RANDOM {
                iseed += 1;
                if iseed == N_RANDOM {
                    iseed = 0;
                }
                nextrand = (f64::from(rand[iseed]) * 500.0) as usize;
            }
        }
        out
    };
    Some(Quantized { idata, bscale: delta, bzero: zeropt })
}

/// Unquantize (cfitsio `unquantize_i4r4` with the dither stream rewound).
pub fn unquantize(idata: &[u32], bscale: f64, bzero: f64) -> Vec<f32> {
    unquantize_dither(idata, bscale, bzero, 1, DitherMethod::NoDither)
}

/// Unquantize a tile written with subtractive dithering: `row` is the same
/// `irow` (tile row + ZDITHER0 - 1) used when quantizing, PRE-INCREMENTED like
/// the C call (the C reader passes the tile row 1-based) and `method` selects
/// the `SUBTRACTIVE_DITHER_2` zero restoration. The NULL sentinel maps to NaN
/// (the engine reads missing pixels as NaN).
pub fn unquantize_dither(idata: &[u32], bscale: f64, bzero: f64, row: u64, method: DitherMethod) -> Vec<f32> {
    let dithering = method != DitherMethod::NoDither;
    let mut iseed = ((row.wrapping_sub(1)) % N_RANDOM as u64) as usize;
    let rand = fits_rand_value();
    let mut nextrand = (f64::from(rand[iseed]) * 500.0) as usize;
    idata
        .iter()
        .map(|&raw| {
            let v = raw as i32;
            let out = if v == NULL_VALUE_I32 {
                f32::NAN
            } else if method == DitherMethod::Subtractive2 && v == ZERO_VALUE_I32 {
                0.0f32
            } else if dithering {
                ((f64::from(v) - f64::from(rand[nextrand]) + 0.5) * bscale + bzero) as f32
            } else {
                (f64::from(v) * bscale + bzero) as f32
            };
            nextrand += 1;
            if nextrand == N_RANDOM {
                iseed += 1;
                if iseed == N_RANDOM {
                    iseed = 0;
                }
                nextrand = (f64::from(rand[iseed]) * 500.0) as usize;
            }
            out
        })
        .collect()
}

// ---------------------------------------------------------------------------
// ZIMAGE binary-table layer
// ---------------------------------------------------------------------------

/// One variable-length table column (TFORM `1PB`/`1QB`/`1PI`/`1QI` style).
#[derive(Debug, Clone)]
struct Column {
    /// TTYPE name, uppercased.
    name: String,
    /// Kind: descriptor bytes offset within a row, raw byte count per
    /// descriptor (8 = 'P', 16 = 'Q'), or fixed integer row storage.
    kind: ColKind,
}

#[derive(Debug, Clone)]
enum ColKind {
    /// Variable-length descriptor (`P` -> 8 bytes, `Q` -> 16 bytes in-row;
    /// the heap cell holds the payload).
    Descriptor { wide: bool, elem_size: usize },
    /// Fixed-width data inside the row itself (e.g. ZSCALE `1D`,
    /// NULLPIXELMASK single int).
    Fixed { bytes: usize },
}

/// Parse one TFORM string: `1PB(232)`, `1D`, `IB(1)`-legacy etc.
fn parse_tform(tform: &str) -> Option<ColKind> {
    let t = tform.trim().to_ascii_uppercase();
    // Variable-length descriptor: [repeat]P<kind>[(max)] or Q.
    if let Some(p) = t.find(['P', 'Q']) {
        // Make sure it is actually a descriptor: the letter must be followed
        // by a scalar code (B/I/J/E/D...) or end of string.
        let wide = t.as_bytes()[p] == b'Q';
        let after = &t[p + 1..];
        let elem_size = match after.as_bytes().first().copied()? {
            b'B' | b'A' | b'L' => 1,
            b'I' => 2,
            b'J' | b'E' => 4,
            b'K' | b'D' | b'C' => 8,
            b'M' => 16,
            _ => return None,
        };
        return Some(ColKind::Descriptor { wide, elem_size });
    }
    // Fixed: repeat * element size.
    let bytes: &[u8] = t.as_bytes();
    let mut i = 0usize;
    let mut repeat = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        repeat = repeat * 10 + (bytes[i] - b'0') as usize;
        i += 1;
    }
    if repeat == 0 {
        repeat = 1;
    }
    let code = *bytes.get(i)?;
    let elem = match code {
        b'B' | b'L' | b'X' | b'A' => 1,
        b'I' => 2,
        b'J' | b'E' => 4,
        b'D' | b'K' | b'C' => 8,
        b'M' => 16,
        _ => return None,
    };
    Some(ColKind::Fixed { bytes: repeat * elem })
}

/// Layout of one `ZIMAGE` table HDU.
#[derive(Debug)]
struct TiledLayout {
    /// `(width, height, channels)` of the uncompressed image.
    dims: (usize, usize, usize),
    ztile: (usize, usize, usize),
    zbitpix: i64,
    ctype: CompressType,
    bytepix: usize,
    nblock: usize,
    /// Byte length of a table row.
    rowlen: usize,
    /// Row -> column byte offsets, parallel with `cols`.
    columns: Vec<(Column, usize)>,
    /// Quantization dithering requested on write (`ZQUANTIZ` + `ZDITHER0`).
    dither: DitherInfo,
    dither_method: DitherMethod,
    h_smooth: i32,
}

/// Dither information of a compressed HDU (`ZQUANTIZ`, `ZDITHER0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DitherInfo {
    /// `SUBTRACTIVE_DITHER_2`-flavoured quantization (zeros preserved exactly).
    pub sd2: bool,
    /// Non-zero dither seed from `ZDITHER0` (1-based).
    pub seed: u64,
}

fn card_str(hdu: &Hdu, key: &str) -> Option<String> {
    hdu.cards.iter().find(|c| c.key == key).and_then(|c| c.value.as_str()).map(|s| s.trim().to_string())
}

fn card_i64(hdu: &Hdu, key: &str) -> Option<i64> {
    hdu.cards.iter().find(|c| c.key == key).and_then(|c| c.value.as_i64())
}

impl TiledLayout {
    fn parse(hdu: &Hdu) -> Result<Self> {
        let missing = |k: &str| Error::format("FITS", format!("missing {k} in ZIMAGE header"));
        let zbitpix = card_i64(hdu, "ZBITPIX").ok_or_else(|| missing("ZBITPIX"))?;
        let znd = card_i64(hdu, "ZNAXIS").ok_or_else(|| missing("ZNAXIS"))?.max(0) as usize;
        if !(1..=3).contains(&znd) {
            return Err(Error::format("FITS", format!("ZIMAGE with {znd} axes is not supported")));
        }
        let zn = |i: usize| card_i64(hdu, &format!("ZNAXIS{}", i + 1)).ok_or_else(|| missing("ZNAXISn")).map(|v| v.max(1) as usize);
        let (w, h) = (zn(0)?, if znd >= 2 { zn(1)? } else { 1 });
        let c = if znd >= 3 { zn(2)? } else { 1 };
        let zt = |i: usize, def: usize| card_i64(hdu, &format!("ZTILE{}", i + 1)).map(|v| (v.max(1)) as usize).unwrap_or(def);
        let ztile = (zt(0, 100.min(w)), if znd >= 2 { zt(1, 100.min(h)) } else { 1 }, if znd >= 3 { zt(2, 1) } else { 1 });
        let ctype = match card_str(hdu, "ZCMPTYPE").ok_or_else(|| missing("ZCMPTYPE"))?.as_str() {
            "RICE_1" | "RICE_ONE" => CompressType::Rice1,
            "GZIP_1" => CompressType::GZip1,
            "GZIP_2" => CompressType::GZip2,
            "HCOMPRESS_1" => CompressType::HCompress,
            other => {
                return Err(Error::unsupported(
                    "read FITS",
                    format!("unsupported tile compression {other}; supported: RICE_1, GZIP_1, GZIP_2, HCOMPRESS_1"),
                ));
            }
        };
        let parameter = |name: &str| -> Option<&CardValue> {
            (1..=9).find_map(|i| {
                (card_str(hdu, &format!("ZNAME{i}")).as_deref() == Some(name))
                    .then(|| hdu.cards.iter().find(|c| c.key == format!("ZVAL{i}")).map(|c| &c.value))
                    .flatten()
            })
        };
        let bytepix = parameter("BYTEPIX").and_then(CardValue::as_i64).map(|v| v.max(1) as usize).unwrap_or_else(|| match zbitpix.abs() {
            8 => 1,
            16 => 2,
            _ => 4,
        });
        let nblock = parameter("BLOCKSIZE").and_then(CardValue::as_i64).map(|v| v.max(1) as usize).unwrap_or(DEFAULT_NBLOCK);
        let h_smooth = parameter("SMOOTH").map(|v| if v.as_bool() == Some(true) { 1 } else { v.as_i64().unwrap_or(0) as i32 }).unwrap_or(0);
        let rowlen = card_i64(hdu, "NAXIS1").ok_or_else(|| missing("NAXIS1"))?.max(0) as usize;
        let tfields = card_i64(hdu, "TFIELDS").ok_or_else(|| missing("TFIELDS"))?;
        if !(1..=999).contains(&tfields) {
            return Err(Error::format("FITS", "invalid TFIELDS"));
        }
        let tfields = tfields as usize;
        let mut columns = Vec::with_capacity(tfields);
        let mut offset = 0usize;
        for i in 1..=tfields {
            let name = card_str(hdu, &format!("TTYPE{i}")).unwrap_or_default();
            let tform = card_str(hdu, &format!("TFORM{i}")).ok_or_else(|| missing("TFORMn"))?;
            let kind = parse_tform(&tform).ok_or_else(|| Error::format("FITS", format!("bad TFORM{i} {tform}")))?;
            let rowbytes = match &kind {
                ColKind::Descriptor { wide, .. } => {
                    if *wide {
                        16
                    } else {
                        8
                    }
                }
                ColKind::Fixed { bytes } => *bytes,
            };
            columns.push((Column { name, kind }, offset));
            offset = offset.checked_add(rowbytes).ok_or_else(|| Error::format("FITS", "table columns overflow"))?;
        }
        if offset > rowlen {
            return Err(Error::format("FITS", "table columns exceed the declared row length"));
        }
        // `ZQUANTIZ`/`ZDITHER0` tell how float tiles were quantized; the read
        // path undoes the dithering against the same CFITSIO random stream.
        let dither = {
            let q = card_str(hdu, "ZQUANTIZ").unwrap_or_default().to_ascii_uppercase();
            let sd2 = q.trim() == "SUBTRACTIVE_DITHER_2";
            let seed = card_i64(hdu, "ZDITHER0").map(|v| v.max(0) as u64).unwrap_or(0);
            DitherInfo { sd2, seed }
        };
        let dither_method = match card_str(hdu, "ZQUANTIZ").unwrap_or_default().to_ascii_uppercase().as_str() {
            "" | "NONE" | "NO_DITHER" => DitherMethod::NoDither,
            "SUBTRACTIVE_DITHER_1" => DitherMethod::Subtractive1,
            "SUBTRACTIVE_DITHER_2" => DitherMethod::Subtractive2,
            other => return Err(Error::unsupported("read FITS", format!("unknown quantization method {other}"))),
        };
        if dither_method != DitherMethod::NoDither && !(1..=N_RANDOM as u64).contains(&dither.seed) {
            return Err(Error::format("FITS", "invalid or missing ZDITHER0"));
        }
        Ok(Self { dims: (w, h, c), ztile, zbitpix, ctype, bytepix, nblock, dither, dither_method, h_smooth, rowlen, columns })
    }

    fn column(&self, name: &str) -> Option<&(Column, usize)> {
        self.columns.iter().find(|(c, _)| c.name == name)
    }

    /// Tile count along each axis.
    fn tile_counts(&self) -> (usize, usize, usize) {
        let (w, h, c) = self.dims;
        let (tw, th, tc) = self.ztile;
        (w.div_ceil(tw), h.div_ceil(th), c.div_ceil(tc))
    }
}

/// Decoded content of one `ZIMAGE` HDU: physical f32 samples in planar order.
#[derive(Debug)]
pub struct DecodedImage {
    pub data: Vec<f32>,
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub zbitpix: i64,
}

/// Decode one HCOMPRESS tile, validating its embedded geometry before decoding.
/// The 64-bit codec packs decoded i32 values into the native-endian halves of
/// its i64 work buffer. A corrupt tile must become an error, not unwind through
/// the application even if a future codec version has an unchecked edge case.
fn hcompress_decode(input: &[u8], width: usize, height: usize, wide: bool, smooth: i32) -> Result<Vec<u32>> {
    let bad = || Error::format("FITS", "invalid HCOMPRESS tile header or dimensions");
    if input.len() < 10 || input[..2] != [0xdd, 0x99] {
        return Err(bad());
    }
    let sy = i32::from_be_bytes(input[2..6].try_into().map_err(|_| bad())?);
    let sx = i32::from_be_bytes(input[6..10].try_into().map_err(|_| bad())?);
    if sx <= 0 || sy <= 0 || sx as usize != width || sy as usize != height {
        return Err(bad());
    }
    let n = width.checked_mul(height).ok_or_else(bad)?;
    let decode = || -> Result<Vec<u32>> {
        let mut dec = hcompress::read::HCDecoder::new();
        if wide {
            let mut work = vec![0i64; n];
            let (ny, nx, _) =
                dec.read64(input, smooth, &mut work).map_err(|e| Error::format("FITS", format!("HCOMPRESS decode failed: {e:?}")))?;
            if (nx, ny) != (width, height) {
                return Err(bad());
            }
            let mut out = Vec::with_capacity(n);
            for word in work {
                let bytes = word.to_ne_bytes();
                out.push(i32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as u32);
                if out.len() < n {
                    out.push(i32::from_ne_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as u32);
                }
                if out.len() == n {
                    break;
                }
            }
            Ok(out)
        } else {
            let mut work = vec![0i32; n];
            let (ny, nx, _) =
                dec.read(input, smooth, &mut work).map_err(|e| Error::format("FITS", format!("HCOMPRESS decode failed: {e:?}")))?;
            if (nx, ny) != (width, height) {
                return Err(bad());
            }
            Ok(work.into_iter().map(|v| v as u32).collect())
        }
    };
    std::panic::catch_unwind(decode).map_err(|_| Error::format("FITS", "HCOMPRESS decoder rejected a corrupt tile"))?
}

/// Encode a two-dimensional tile using the CFITSIO-compatible lossless
/// H-transform. The 64-bit work path handles 32-bit/quantized input safely.
fn hcompress_encode(input: &[i32], width: usize, height: usize, wide: bool) -> Result<Vec<u8>> {
    let encode = || -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut enc = hcompress::write::HCEncoder::new(&mut bytes);
        if wide {
            let mut work: Vec<i64> = input.iter().map(|&v| i64::from(v)).collect();
            enc.write64(&mut work, width, height, 0).map_err(|e| Error::format("FITS", format!("HCOMPRESS encode failed: {e:?}")))?;
        } else {
            let mut work = input.to_vec();
            enc.write(&mut work, width, height, 0).map_err(|e| Error::format("FITS", format!("HCOMPRESS encode failed: {e:?}")))?;
        }
        Ok(bytes)
    };
    std::panic::catch_unwind(encode).map_err(|_| Error::format("FITS", "HCOMPRESS encoder failed on this tile"))?
}

/// Decompress a tile without permitting a small compressed stream to expand
/// beyond the exact expected size. This also rejects truncated/oversized tiles.
fn gzip_tile(input: &[u8], expected: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    let limit =
        u64::try_from(expected).ok().and_then(|n| n.checked_add(1)).ok_or_else(|| Error::format("FITS", "gzip tile size overflow"))?;
    let mut out = Vec::new();
    for mut reader in [
        Box::new(flate2::read::GzDecoder::new(input)) as Box<dyn Read>,
        Box::new(flate2::read::ZlibDecoder::new(input)),
        Box::new(flate2::read::DeflateDecoder::new(input)),
    ] {
        out.clear();
        if reader.by_ref().take(limit).read_to_end(&mut out).is_ok() && out.len() == expected {
            return Ok(out);
        }
    }
    Err(Error::format("FITS", "gzip tile has an invalid decoded size or stream"))
}

/// The table of a tile-compressed image: where the bytes of each tile are.
#[derive(Debug)]
pub(crate) struct Tiles {
    lay: TiledLayout,
    counts: (usize, usize, usize),
    table: Vec<u8>,
    /// The heap in the file.
    heap: std::ops::Range<usize>,
    legacy_gzip: bool,
    quantized: bool,
}

/// A decoded tile: its corner, its size and its samples.
struct Tile {
    x: usize,
    y: usize,
    z: usize,
    w: usize,
    h: usize,
    samples: Vec<f32>,
}

impl Tiles {
    pub fn open(src: &mut dyn Source, hdu: &Hdu) -> Result<Self> {
        let lay = TiledLayout::parse(hdu)?;
        let (w, h, c) = lay.dims;
        let tc = lay.ztile.2;
        if c > astrot_core::MAX_CHANNELS || tc != 1 {
            return Err(Error::unsupported("read FITS", "compressed cubes require at most MAX_CHANNELS and ZTILE3=1"));
        }
        if !matches!(lay.zbitpix, 8 | 16 | 32 | 64 | -32 | -64) {
            return Err(Error::format("FITS", format!("unsupported ZBITPIX {}", lay.zbitpix)));
        }
        if w.checked_mul(h).and_then(|n| n.checked_mul(c)).is_none_or(|n| n > 1 << 30) {
            return Err(Error::format("FITS", "compressed image dimensions are too large"));
        }
        let (nx, ny, nz) = lay.tile_counts();
        let ntiles = nx.checked_mul(ny).and_then(|n| n.checked_mul(nz)).ok_or_else(|| Error::format("FITS", "tile count overflow"))?;
        if card_i64(hdu, "NAXIS2") != i64::try_from(ntiles).ok() {
            return Err(Error::format("FITS", "tile count does not match table rows"));
        }
        let table_bytes = lay.rowlen.checked_mul(ntiles).ok_or_else(|| Error::format("FITS", "table size overflow"))?;
        let data_start = hdu.data_offset;
        let data_end = data_start
            .checked_add(hdu.data_len)
            .filter(|&n| n <= src.size())
            .ok_or_else(|| Error::format("FITS", "truncated table data"))?;
        let heap_offset = card_i64(hdu, "THEAP")
            .map(|n| usize::try_from(n).ok())
            .unwrap_or(Some(table_bytes))
            .ok_or_else(|| Error::format("FITS", "invalid THEAP"))?;
        if heap_offset < table_bytes {
            return Err(Error::format("FITS", "THEAP overlaps the table"));
        }
        let heap_start = data_start
            .checked_add(heap_offset)
            .filter(|&n| n <= data_end)
            .ok_or_else(|| Error::format("FITS", "heap lies outside the table"))?;
        let primary = lay.column("COMPRESSED_DATA");
        // Old AstroT files used GZIP_COMPRESSED_DATA as their main column. Continue
        // to read them, but write only the standard COMPRESSED_DATA primary column.
        let legacy_gzip_primary = primary.is_none() && matches!(lay.ctype, CompressType::GZip1 | CompressType::GZip2);
        if primary.is_none() && !(legacy_gzip_primary && lay.column("GZIP_COMPRESSED_DATA").is_some()) {
            return Err(Error::format("FITS", "no COMPRESSED_DATA column"));
        }
        let scale = lay.column("ZSCALE");
        let zero = lay.column("ZZERO");
        if scale.is_some() != zero.is_some() {
            return Err(Error::format("FITS", "quantized tiles require both ZSCALE and ZZERO"));
        }
        let quantized = lay.zbitpix < 0 && scale.is_some();
        let table = src.get(data_start, data_start + table_bytes, "truncated table row")?.into_owned();
        Ok(Self { counts: (nx, ny, nz), table, heap: heap_start..data_end, legacy_gzip: legacy_gzip_primary, quantized, lay })
    }

    pub fn dims(&self) -> (usize, usize, usize) {
        self.lay.dims
    }

    /// The height of a row of tiles.
    pub fn band(&self) -> usize {
        self.lay.ztile.1
    }

    /// The column with the bytes of the tiles.
    fn primary(&self) -> Result<&(Column, usize)> {
        let name = if self.legacy_gzip { "GZIP_COMPRESSED_DATA" } else { "COMPRESSED_DATA" };
        self.lay.column(name).ok_or_else(|| Error::format("FITS", "no COMPRESSED_DATA column"))
    }

    /// The bytes of the file a descriptor stands for.
    fn place(&self, tile: usize, col: &(Column, usize)) -> Result<std::ops::Range<usize>> {
        let ColKind::Descriptor { wide, elem_size } = col.0.kind else { return Ok(self.heap.start..self.heap.start) };
        let start = tile * self.lay.rowlen + col.1;
        let d = self.table.get(start..start + if wide { 16 } else { 8 }).ok_or_else(|| Error::format("FITS", "truncated descriptor"))?;
        let word = |at: usize, n: usize| d[at..at + n].iter().fold(0u64, |v, &b| v << 8 | u64::from(b));
        let (count, off) = if wide { (word(0, 8), word(8, 8)) } else { (word(0, 4), word(4, 4)) };
        let count = usize::try_from(count).map_err(|_| Error::format("FITS", "descriptor length overflow"))?;
        let off = usize::try_from(off).map_err(|_| Error::format("FITS", "descriptor offset overflow"))?;
        let size = count.checked_mul(elem_size).ok_or_else(|| Error::format("FITS", "descriptor length overflow"))?;
        let start = self.heap.start.checked_add(off).ok_or_else(|| Error::format("FITS", "descriptor offset overflow"))?;
        let end = start.checked_add(size).filter(|&n| n <= self.heap.end).ok_or_else(|| Error::format("FITS", "descriptor out of heap"))?;
        Ok(start..end)
    }

    /// The bytes of a tile in a column; `heap` holds the ones of the file from `from` on.
    fn part<'a>(&'a self, heap: &'a [u8], from: usize, tile: usize, col: &(Column, usize)) -> Result<&'a [u8]> {
        if let ColKind::Fixed { bytes: n } = col.0.kind {
            let start = tile * self.lay.rowlen + col.1;
            return self.table.get(start..start + n).ok_or_else(|| Error::format("FITS", "truncated table row"));
        }
        let at = self.place(tile, col)?;
        if at.is_empty() {
            return Ok(&[]);
        }
        at.start.checked_sub(from).and_then(|a| heap.get(a..a + at.len())).ok_or_else(|| Error::format("FITS", "descriptor out of heap"))
    }

    /// The part of the file that holds the bytes of some tiles.
    fn span(&self, tiles: &[usize]) -> Result<std::ops::Range<usize>> {
        let mut all: Option<std::ops::Range<usize>> = None;
        let primary = self.primary()?;
        for &tile in tiles {
            let mut at = self.place(tile, primary)?;
            for name in ["GZIP_COMPRESSED_DATA", "UNCOMPRESSED_DATA"] {
                if at.is_empty()
                    && let Some(col) = self.lay.column(name)
                {
                    at = self.place(tile, col)?;
                }
            }
            if !at.is_empty() {
                all = Some(all.map_or(at.clone(), |a| a.start.min(at.start)..a.end.max(at.end)));
            }
        }
        Ok(all.unwrap_or(self.heap.start..self.heap.start))
    }

    /// Decodes some tiles, on every core, and gives each one to `take`.
    fn decode(&self, src: &mut dyn Source, tiles: &[usize], mut take: impl FnMut(Tile)) -> Result<()> {
        use rayon::prelude::*;
        // the decoded tiles wait for their turn: only as many as the cores work on well
        let (tw, th, _) = self.lay.ztile;
        let at_once = ((1usize << 20) / tw.saturating_mul(th).max(1)).max(astrot_core::host::cores());
        for tiles in tiles.chunks(at_once) {
            let at = self.span(tiles)?;
            let heap = src.get(at.start, at.end, "descriptor out of heap")?;
            let done: Vec<Tile> = match tiles {
                [one] => vec![self.tile(&heap, at.start, *one)?],
                _ => tiles.par_iter().map(|&tile| self.tile(&heap, at.start, tile)).collect::<Result<_>>()?,
            };
            done.into_iter().for_each(&mut take);
        }
        Ok(())
    }

    /// The rows of tiles `bands` of a channel: whole rows of the image, one row of tiles after the other.
    pub fn rows(&self, src: &mut dyn Source, channel: usize, bands: std::ops::Range<usize>) -> Result<Vec<f32>> {
        let (w, h, _) = self.lay.dims;
        let ((nx, ny, _), th) = (self.counts, self.band());
        let first = bands.start * th;
        let mut out = vec![f32::NAN; w * ((bands.end * th).min(h) - first)];
        let tiles: Vec<usize> = bands.flat_map(|ty| (0..nx).map(move |tx| (channel * ny + ty) * nx + tx)).collect();
        self.decode(src, &tiles, |t| {
            for (r, row) in t.samples.chunks_exact(t.w).enumerate().take(t.h) {
                let at = (t.y - first + r) * w + t.x;
                out[at..at + t.w].copy_from_slice(row);
            }
        })?;
        Ok(out)
    }

    fn tile(&self, heap: &[u8], from: usize, tile: usize) -> Result<Tile> {
        let lay = &self.lay;
        let ((w, h, _), (tw, th, _), (nx, ny, _)) = (lay.dims, lay.ztile, self.counts);
        let bpp = (lay.zbitpix.unsigned_abs() / 8) as usize;
        let read_desc = |col: &(Column, usize)| self.part(heap, from, tile, col);
        let primary = self.primary()?;
        let gzip_fallback = lay.column("GZIP_COMPRESSED_DATA");
        let raw_fallback = lay.column("UNCOMPRESSED_DATA");
        let (scale, zero) = (lay.column("ZSCALE"), lay.column("ZZERO"));
        let quantized = self.quantized;
        let tx = tile % nx;
        let ty = (tile / nx) % ny;
        let tz = tile / (nx * ny);
        let (px, py, pz) = (tx * tw, ty * th, tz);
        let (sx, sy) = (tw.min(w - px), th.min(h - py));
        let tile_n = sx.checked_mul(sy).ok_or_else(|| Error::format("FITS", "tile size overflow"))?;
        let expected = tile_n.checked_mul(bpp).ok_or_else(|| Error::format("FITS", "tile size overflow"))?;
        let comp = read_desc(primary)?;
        let mut ints: Option<Vec<u32>> = None;
        let tile_bytes = if !comp.is_empty() {
            match lay.ctype {
                CompressType::Rice1 => {
                    if lay.zbitpix == 64 || (lay.zbitpix < 0 && !quantized) {
                        return Err(Error::unsupported("read FITS", "RICE needs integer or quantized float tiles"));
                    }
                    let bp = if quantized { 4 } else { lay.bytepix };
                    ints = Some(rice_decompress(comp, tile_n, bp, lay.nblock)?);
                    Vec::new()
                }
                CompressType::HCompress => {
                    if lay.zbitpix == 64 || (lay.zbitpix < 0 && !quantized) {
                        return Err(Error::unsupported("read FITS", "HCOMPRESS needs integer or quantized float tiles"));
                    }
                    ints = Some(hcompress_decode(comp, sx, sy, quantized || lay.zbitpix == 32, lay.h_smooth)?);
                    Vec::new()
                }
                CompressType::GZip1 | CompressType::GZip2 => {
                    let itemsize = if quantized { 4 } else { bpp };
                    let count = tile_n.checked_mul(itemsize).ok_or_else(|| Error::format("FITS", "tile size overflow"))?;
                    let raw = gzip_tile(comp, count)?;
                    let raw = if lay.ctype == CompressType::GZip2 { gzip_unshuffle(&raw, itemsize) } else { raw };
                    if quantized {
                        ints = Some(raw.as_chunks::<4>().0.iter().map(|k| u32::from_be_bytes([k[0], k[1], k[2], k[3]])).collect());
                        Vec::new()
                    } else {
                        raw
                    }
                }
            }
        } else if !self.legacy_gzip && gzip_fallback.is_some() {
            let raw = read_desc(gzip_fallback.ok_or_else(|| Error::format("FITS", "missing fallback column"))?)?;
            if raw.is_empty() {
                return Err(Error::format("FITS", "empty compressed and GZIP fallback tile"));
            }
            gzip_tile(raw, expected)?
        } else if let Some(col) = raw_fallback {
            let raw = read_desc(col)?;
            if raw.len() != expected {
                return Err(Error::format("FITS", "uncompressed tile has an invalid size"));
            }
            raw.to_vec()
        } else {
            return Err(Error::format("FITS", "empty compressed tile without a fallback"));
        };
        let samples = if let Some(ints) = ints {
            if ints.len() != tile_n {
                return Err(Error::format("FITS", "decoded integer tile has an invalid size"));
            }
            if quantized {
                let zscale = f64::from_be_bytes(
                    read_desc(scale.ok_or_else(|| Error::format("FITS", "missing ZSCALE"))?)?
                        .try_into()
                        .map_err(|_| Error::format("FITS", "invalid ZSCALE"))?,
                );
                let zzero = f64::from_be_bytes(
                    read_desc(zero.ok_or_else(|| Error::format("FITS", "missing ZZERO"))?)?
                        .try_into()
                        .map_err(|_| Error::format("FITS", "invalid ZZERO"))?,
                );
                if !zscale.is_finite() || zscale == 0.0 || !zzero.is_finite() {
                    return Err(Error::format("FITS", "invalid quantization scale or zero"));
                }
                let row = tile as u64 + lay.dither.seed.max(1);
                unquantize_dither(&ints, zscale, zzero, row, lay.dither_method)
            } else {
                ints.into_iter()
                    .map(|v| match lay.zbitpix {
                        8 => f32::from(v as u8),
                        16 => f32::from(v as u16 as i16),
                        _ => (v as i32) as f32,
                    })
                    .collect()
            }
        } else {
            if tile_bytes.len() != expected {
                return Err(Error::format("FITS", "tile data has an invalid size"));
            }
            match lay.zbitpix {
                8 => tile_bytes.iter().map(|&b| f32::from(b)).collect(),
                16 => tile_bytes.as_chunks::<2>().0.iter().map(|k| f32::from(i16::from_be_bytes([k[0], k[1]]))).collect(),
                32 => tile_bytes.as_chunks::<4>().0.iter().map(|k| i32::from_be_bytes([k[0], k[1], k[2], k[3]]) as f32).collect(),
                64 => tile_bytes
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|k| i64::from_be_bytes(<[u8; 8]>::try_from(&k[..8]).unwrap_or([0; 8])) as f32)
                    .collect(),
                -32 => tile_bytes.as_chunks::<4>().0.iter().map(|k| f32::from_be_bytes([k[0], k[1], k[2], k[3]])).collect(),
                -64 => tile_bytes
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|k| f64::from_be_bytes(<[u8; 8]>::try_from(&k[..8]).unwrap_or([0; 8])) as f32)
                    .collect(),
                _ => return Err(Error::format("FITS", "unsupported ZBITPIX")),
            }
        };
        Ok(Tile { x: px, y: py, z: pz, w: sx, h: sy, samples })
    }
}

/// Decode a tile-compressed image from the table bytes of `hdu`.
pub(crate) fn read_zimage(src: &mut dyn Source, hdu: &Hdu) -> Result<DecodedImage> {
    let tiles = Tiles::open(src, hdu)?;
    let (w, h, c) = tiles.dims();
    let (nx, ny, nz) = tiles.counts;
    let mut data = vec![f32::NAN; w * h * c];
    let all: Vec<usize> = (0..nx * ny * nz).collect();
    tiles.decode(src, &all, |t| {
        for (r, row) in t.samples.chunks_exact(t.w).enumerate().take(t.h) {
            let at = t.z * w * h + (t.y + r) * w + t.x;
            data[at..at + t.w].copy_from_slice(row);
        }
    })?;
    Ok(DecodedImage { data, width: w, height: h, channels: c, zbitpix: tiles.lay.zbitpix })
}

/// Builder for the compressed writer: everything needed to emit a `.fz` file.
#[derive(Debug, Clone)]
pub struct CompressPlan {
    pub ctype: CompressType,
    /// Quantization level for float images (`q`), 0 = lossless GZIP.
    pub qlevel: f64,
    /// Tile side; `None` uses cfitsio's default: full image rows
    /// (`actual_tilesize[0] = naxes[0]`) by 16 rows (24/20/30/28 fallbacks
    /// for small heights), like the engine's default compress settings.
    pub tile: Option<(usize, usize)>,
    /// Quantization dithering for float images: the engine's `fits_compress`
    /// forces `SUBTRACTIVE_DITHER_2` (with a per-HDU seed, cfitsio
    /// `fits_set_quantize_dither`).
    pub dither: DitherMethod,
}

impl CompressPlan {
    /// Backwards-compatible constructor with deterministic `NO_DITHER`
    /// quantization (pre-SD2 behaviour, still used by low-level tests).
    pub fn deterministic(ctype: CompressType, qlevel: f64, tile: Option<(usize, usize)>) -> Self {
        Self { ctype, qlevel, tile, dither: DitherMethod::NoDither }
    }
}

impl Default for CompressPlan {
    fn default() -> Self {
        Self { ctype: CompressType::Rice1, qlevel: 16.0, tile: None, dither: DitherMethod::Subtractive2 }
    }
}

/// cfitsio default tile picking (`fits_set_tile_dim` -> `actual_tilesize` in
/// imcompress.c): tile columns span the whole row; tile height is min(100) for
/// tiny images, else 16/24/20/30/28 rows picked to divide the height decently.
pub fn default_ztile(width: usize, height: usize) -> (usize, usize) {
    let tw = width.max(1);
    if height <= 30 {
        return (tw, height.max(1));
    }
    for cand in [16usize, 24, 20, 30, 28] {
        if height.is_multiple_of(cand) || height % cand > 3 {
            return (tw, cand);
        }
    }
    (tw, height.max(1))
}

/// Encode one f32 physical sample into its raw storage bits for the integer
/// BITPIX formats (8/16/32-bit), applying the `BZERO` offset convention.
fn sample_to_int_bits(v: f32, bitpix: i64, bzero: i64) -> u32 {
    let vi = v.round() as i64;
    match bitpix {
        8 => (vi.clamp(0, 255) as u8) as u32,
        16 => ((vi - bzero).clamp(i16::MIN as i64, i16::MAX as i64) as i16 as u16) as u32,
        _ => ((vi - bzero).clamp(i32::MIN as i64, i32::MAX as i64) as i32) as u32,
    }
}

#[inline]
fn descriptor(len: u32, off: u32) -> [u8; 8] {
    let mut d = [0u8; 8];
    d[0..4].copy_from_slice(&len.to_be_bytes());
    d[4..8].copy_from_slice(&off.to_be_bytes());
    d
}

/// Emit a FITS header card list plus END card and 2880 padding.
fn write_header(out: &mut Vec<u8>, cards: &[Card]) {
    for c in cards {
        for line in format_card(c) {
            out.extend_from_slice(line.as_bytes());
        }
    }
    out.extend_from_slice(format!("{:<80}", "END").as_bytes());
    out.resize(out.len().div_ceil(BLOCK) * BLOCK, b' ');
}

/// Write an [`Image`] to a tile-compressed `.fz` FITS file at `path`, the way
/// the engine's `setcompress` + `save` do: integer formats keep their BITPIX and
/// the `BZERO` offset convention, floats use the quantization from `plan`.
pub fn write_zimage_image(
    path: &std::path::Path,
    img: &astrot_core::Image,
    sample: astrot_core::SampleFormat,
    plan: &CompressPlan,
) -> Result<()> {
    write_zimage_image_checksum(path, img, sample, plan, false)
}

/// [`write_zimage_image`] with the checksums of the compressed image, if asked for.
pub fn write_zimage_image_checksum(
    path: &std::path::Path,
    img: &astrot_core::Image,
    sample: astrot_core::SampleFormat,
    plan: &CompressPlan,
    checksum: bool,
) -> Result<()> {
    use astrot_core::SampleFormat as SF;
    let channels = img.channels();
    let mut planes: Vec<Vec<f32>> = Vec::with_capacity(channels);
    for c in 0..channels {
        let plane = img.plane(c).ok_or_else(|| Error::format("FITS", "missing channel plane"))?;
        planes.push(plane.to_vec());
    }
    let (zbitpix, bzero) = match sample {
        SF::U8 => (8, None),
        SF::U16 | SF::I16 => (16, Some(32768)),
        SF::U32 | SF::I32 => (32, None),
        _ => (-32, None),
    };
    // Image samples are normalised [0, 1] (`write_image` multiplies by the
    // full-scale to quantize); integer storage formats are scaled back to
    // physical values before tiling.
    let full_scale: Option<f64> = match zbitpix {
        8 => Some(255.0),
        16 => Some(65535.0),
        32 => Some(4_294_967_295.0),
        _ => None,
    };
    if let Some(fs) = full_scale {
        for plane in &mut planes {
            crate::parx::each_mut(&mut (plane)[..], |v| {
                *v = (f64::from(*v) * fs) as f32;
            });
        }
    }
    let meta = crate::image_cards(&img.meta);
    let (width, height) = (img.width(), img.height());
    let mut bytes = empty_primary();
    let mut image = write_zimage_extension(width, height, channels, &planes, zbitpix, bzero, &meta, plan, 1)?;
    if checksum {
        image = crate::checksum::add_checksum(&image, &astrot_core::time::iso_utc_now())?;
    }
    bytes.extend_from_slice(&image);
    if let Some(profile) = &img.meta.icc_profile {
        bytes.extend_from_slice(&crate::icc_extension_bytes(profile)?);
    }
    astrot_core::atomic::write_atomic_unless_identical(path, &bytes)
}

/// Serialise the `COMPRESSED_IMAGE` BINTABLE extension alone, without the
/// placeholder primary HDU, exactly what one frame of a compressed FITSEQ is
/// (the engine `fitseq_write_image_for_writer`).
///
/// `planes` holds one f32 channel plane each in physical values; `zbitpix`
/// and `bzero` describe the storage type; `meta_cards` are the image header
/// cards to keep (structural ones are filtered).
#[allow(clippy::too_many_arguments)]
pub fn write_zimage_extension(
    width: usize,
    height: usize,
    channels: usize,
    planes: &[Vec<f32>],
    zbitpix: i64,
    bzero: Option<i64>,
    meta_cards: &[Card],
    plan: &CompressPlan,
    hdu_index: u64,
) -> Result<Vec<u8>> {
    if width == 0 || height == 0 || channels == 0 || planes.len() != channels {
        return Err(Error::param("save", "empty image or mismatched channel planes cannot be tile-compressed"));
    }
    let plane_size = width.checked_mul(height).ok_or_else(|| Error::param("save", "image dimensions overflow"))?;
    if planes.iter().any(|plane| plane.len() != plane_size) {
        return Err(Error::param("save", "channel plane length does not match the image"));
    }
    if !matches!(zbitpix, 8 | 16 | 32 | 64 | -32 | -64) || !plan.qlevel.is_finite() {
        return Err(Error::param("save", "unsupported BITPIX or non-finite quantization"));
    }
    let ctype = plan.ctype;
    if zbitpix == 64 && !matches!(ctype, CompressType::GZip1 | CompressType::GZip2) {
        return Err(Error::unsupported("save FITS", "64-bit integer tiles require GZIP"));
    }
    if zbitpix < 0 && plan.qlevel == 0.0 && !matches!(ctype, CompressType::GZip1 | CompressType::GZip2) {
        return Err(Error::param("save", "lossless floating-point tiles require GZIP1 or GZIP2"));
    }
    let naxis = if channels == 1 { 2 } else { 3 };
    // cfitsio default: tiles spanning full rows, ~16 rows high
    // (`actual_tilesize[0] = naxes[0]`, pick 16/24/20/30/28 for the height).
    let (tw, th) = plan.tile.unwrap_or_else(|| default_ztile(width, height));
    let (tw, th) = (tw.clamp(1, width), th.clamp(1, height));
    if ctype == CompressType::HCompress {
        let edge_w = if width.is_multiple_of(tw) { tw } else { width % tw };
        let edge_h = if height.is_multiple_of(th) { th } else { height % th };
        // The HCOMPRESS codecs (this one and the Astropy one) need two dimensions
        // of at least 4 pixels in the last tile of every axis.
        if tw < 4 || edge_w < 4 {
            return Err(Error::param(
                "save",
                format!(
                    "HCOMPRESS requires at least 4 columns in every tile, including the last one: the {width}-column image with {tw}-column tiles leaves {edge_w}"
                ),
            ));
        }
        if th < 4 || edge_h < 4 {
            return Err(Error::param(
                "save",
                format!(
                    "HCOMPRESS requires at least 4 rows in every tile, including the last one: the {height}-row image with {th}-row tiles leaves {edge_h}"
                ),
            ));
        }
    }
    let nx = width.div_ceil(tw);
    let ny = height.div_ceil(th);
    let nz = channels; // ZTILE3 = 1 (one tile slice per channel)
    let ntiles = nx.checked_mul(ny).and_then(|n| n.checked_mul(nz)).ok_or_else(|| Error::param("save", "tile count overflow"))?;

    let quantized_float = zbitpix < 0 && plan.qlevel != 0.0;
    let esize: usize = match zbitpix.abs() {
        8 => 1,
        16 => 2,
        64 => 8,
        _ => 4,
    };
    let rice_bytepix: usize = if quantized_float { 4 } else { esize };

    // The seed of the dither, in `ZDITHER0`, comes from the samples (the checksum choice of the
    // format): the same image always gives the same file. Seeds stay inside [1, 10000].
    let dither_seed: u64 = if plan.dither != DitherMethod::NoDither && quantized_float {
        let sum = planes[0].iter().take(tw * th).fold(0u64, |sum, v| sum.wrapping_add(u64::from(v.to_bits())));
        (sum.wrapping_add(hdu_index) % N_RANDOM as u64) + 1
    } else {
        0
    };

    struct TileResult {
        compressed: Option<Vec<u8>>,
        raw: Option<Vec<u8>>,
        zscale: f64,
        zzero: f64,
    }

    let compress_tile = |tile: usize| -> Result<TileResult> {
        let tx = tile % nx;
        let ty = (tile / nx) % ny;
        let tz = tile / (nx * ny);
        let px = tx * tw;
        let py = ty * th;
        let sx = tw.min(width - px);
        let sy = th.min(height - py);

        if quantized_float {
            let mut tile_f: Vec<f32> = Vec::with_capacity(sx * sy);
            for yy in 0..sy {
                let row = (py + yy) * width + px;
                tile_f.extend_from_slice(&planes[tz][row..row + sx]);
            }
            // cfitsio table rows are 1-based: `irow = row + seed - 1` in
            // `imcomp_compress_tile`, hence `tile + 1` here.
            if let Some(q) = quantize_f32_dither(&tile_f, sx, sy, plan.qlevel, tile as u64 + 1, dither_seed, plan.dither) {
                let comp = match ctype {
                    CompressType::Rice1 => {
                        let ints: Vec<u32> = q.idata.iter().map(|&v| v as u32).collect();
                        rice_compress(&ints, 4, DEFAULT_NBLOCK)
                    }
                    CompressType::HCompress => hcompress_encode(&q.idata, sx, sy, true)?,
                    CompressType::GZip1 | CompressType::GZip2 => {
                        let mut raw = Vec::with_capacity(q.idata.len() * 4);
                        for v in &q.idata {
                            raw.extend_from_slice(&v.to_be_bytes());
                        }
                        let raw = if ctype == CompressType::GZip2 { gzip_shuffle(&raw, 4) } else { raw };
                        gzip_compress(&raw)?
                    }
                };
                return Ok(TileResult { compressed: Some(comp), raw: None, zscale: q.bscale, zzero: q.bzero });
            } else {
                // FITS convention: a tile that cannot be quantized is stored
                // losslessly in GZIP_COMPRESSED_DATA, as its original floats.
                let mut raw = Vec::with_capacity(tile_f.len() * esize);
                for v in &tile_f {
                    if zbitpix == -64 {
                        raw.extend_from_slice(&f64::from(*v).to_be_bytes());
                    } else {
                        raw.extend_from_slice(&v.to_be_bytes());
                    }
                }
                return Ok(TileResult { compressed: None, raw: Some(gzip_compress(&raw)?), zscale: 0.0, zzero: 0.0 });
            }
        }

        // Lossless paths.
        let mut u32tile: Vec<u32> = Vec::with_capacity(sx * sy);
        let mut raw_bytes: Vec<u8> = Vec::with_capacity(sx * sy * esize);
        for yy in 0..sy {
            for xx in 0..sx {
                let v = planes[tz][(py + yy) * width + (px + xx)];
                match zbitpix {
                    -32 => raw_bytes.extend_from_slice(&v.to_be_bytes()),
                    -64 => raw_bytes.extend_from_slice(&f64::from(v).to_be_bytes()),
                    64 => {}
                    _ => {
                        let bits = sample_to_int_bits(v, zbitpix, bzero.unwrap_or(0));
                        match esize {
                            1 => raw_bytes.push(bits as u8),
                            2 => raw_bytes.extend_from_slice(&(bits as u16).to_be_bytes()),
                            _ => raw_bytes.extend_from_slice(&bits.to_be_bytes()),
                        }
                        u32tile.push(bits);
                    }
                }
            }
        }
        if zbitpix == 64 {
            // 64-bit integer conversion: f32 cannot hold it losslessly; store
            // the rounded i64 values, big-endian (GZIP only).
            raw_bytes.clear();
            for yy in 0..sy {
                for xx in 0..sx {
                    let v = planes[tz][(py + yy) * width + (px + xx)].round() as i64;
                    raw_bytes.extend_from_slice(&v.to_be_bytes());
                }
            }
        }

        let comp = match ctype {
            CompressType::Rice1 => rice_compress(&u32tile, rice_bytepix, DEFAULT_NBLOCK),
            CompressType::GZip1 => gzip_compress(&raw_bytes)?,
            CompressType::GZip2 => gzip_compress(&gzip_shuffle(&raw_bytes, esize))?,
            CompressType::HCompress => {
                let ints: Vec<i32> = u32tile
                    .iter()
                    .map(|&v| match zbitpix {
                        8 => v as u8 as i32,
                        16 => v as u16 as i16 as i32,
                        _ => v as i32,
                    })
                    .collect();
                hcompress_encode(&ints, sx, sy, zbitpix == 32)?
            }
        };
        // An incompressible integer tile is still valid COMPRESSED_DATA even
        // when larger than its source; do not emit a nonstandard raw column.
        Ok(TileResult { compressed: Some(comp), raw: None, zscale: 0.0, zzero: 0.0 })
    };

    let results: Vec<TileResult> = if ntiles <= 1 {
        (0..ntiles).map(compress_tile).collect::<Result<Vec<_>>>()?
    } else {
        use rayon::prelude::*;
        (0..ntiles).into_par_iter().map(compress_tile).collect::<Result<Vec<_>>>()?
    };
    let any_raw = results.iter().any(|r| r.raw.is_some());

    // --- Table layout -------------------------------------------------------
    let mut columns: Vec<(&str, ColKind)> = vec![("COMPRESSED_DATA", ColKind::Descriptor { wide: false, elem_size: 1 })];
    if any_raw {
        columns.push(("GZIP_COMPRESSED_DATA", ColKind::Descriptor { wide: false, elem_size: 1 }));
    }
    if quantized_float {
        columns.push(("ZSCALE", ColKind::Fixed { bytes: 8 }));
        columns.push(("ZZERO", ColKind::Fixed { bytes: 8 }));
    }
    let rowlen: usize = columns
        .iter()
        .map(|(_, kind)| match kind {
            ColKind::Descriptor { .. } => 8usize,
            ColKind::Fixed { bytes } => *bytes,
        })
        .sum();

    let mut table = vec![0u8; rowlen * ntiles];
    let mut heap: Vec<u8> = Vec::new();
    for (tile, res) in results.iter().enumerate() {
        let row_off = tile * rowlen;
        let mut cursor = row_off;
        for (name, kind) in &columns {
            let cell = &mut table[cursor..];
            match *name {
                "COMPRESSED_DATA" => match &res.compressed {
                    Some(bytes) => {
                        if bytes.len() > i32::MAX as usize || heap.len() > i32::MAX as usize {
                            return Err(Error::param("save", "compressed FITS heap exceeds P descriptor limits"));
                        }
                        cell[..8].copy_from_slice(&descriptor(bytes.len() as u32, heap.len() as u32));
                        heap.extend_from_slice(bytes);
                    }
                    None => cell[..8].copy_from_slice(&[0; 8]),
                },
                "GZIP_COMPRESSED_DATA" => match &res.raw {
                    Some(bytes) => {
                        if bytes.len() > i32::MAX as usize || heap.len() > i32::MAX as usize {
                            return Err(Error::param("save", "compressed FITS heap exceeds P descriptor limits"));
                        }
                        cell[..8].copy_from_slice(&descriptor(bytes.len() as u32, heap.len() as u32));
                        heap.extend_from_slice(bytes);
                    }
                    None => cell[..8].copy_from_slice(&[0; 8]),
                },
                "ZSCALE" => cell[..8].copy_from_slice(&res.zscale.to_be_bytes()),
                "ZZERO" => cell[..8].copy_from_slice(&res.zzero.to_be_bytes()),
                _ => {}
            }
            cursor += match kind {
                ColKind::Descriptor { .. } => 8,
                ColKind::Fixed { bytes } => *bytes,
            };
        }
    }

    // --- Header cards -------------------------------------------------------
    let int = |v: i64| CardValue::Int(v);
    let s = |v: &str| CardValue::Str(v.to_string());
    let mut ext: Vec<Card> = vec![
        Card::new("XTENSION", s("BINTABLE"), "binary table extension"),
        Card::new("BITPIX", int(8), "8-bit bytes"),
        Card::new("NAXIS", int(2), "2-dimensional binary table"),
        Card::new("NAXIS1", int(rowlen as i64), "width of table in bytes"),
        Card::new("NAXIS2", int(ntiles as i64), "number of rows in table"),
        Card::new("PCOUNT", int(heap.len() as i64), "size of special data area"),
        Card::new("GCOUNT", int(1), "one data group (required keyword)"),
        Card::new("TFIELDS", int(columns.len() as i64), "number of fields in each row"),
    ];
    for (i, (name, kind)) in columns.iter().enumerate() {
        let n = i + 1;
        let tform = match kind {
            ColKind::Descriptor { .. } => "1PB".to_string(),
            ColKind::Fixed { .. } if matches!(*name, "ZSCALE" | "ZZERO") => "1D".to_string(),
            ColKind::Fixed { .. } => "1J".to_string(),
        };
        ext.push(Card::new(format!("TTYPE{n}"), s(name), "label for field"));
        ext.push(Card::new(format!("TFORM{n}"), s(&tform), "data format of field"));
    }
    ext.push(Card::new("ZIMAGE", CardValue::Logical(true), "extension contains compressed image"));
    ext.push(Card::new("ZSIMPLE", CardValue::Logical(true), "file does conform to FITS standard"));
    ext.push(Card::new("ZTENSION", s("IMAGE"), "extension contains a compressed image"));
    ext.push(Card::new("ZBITPIX", int(zbitpix), "data type of original image"));
    ext.push(Card::new("ZNAXIS", int(naxis as i64), "dimension of original image"));
    ext.push(Card::new("ZNAXIS1", int(width as i64), "length of original image axis"));
    ext.push(Card::new("ZNAXIS2", int(height as i64), "length of original image axis"));
    if naxis == 3 {
        ext.push(Card::new("ZNAXIS3", int(channels as i64), "length of original image axis"));
        ext.push(Card::new("ZTILE3", int(1), "size of tiles to be compressed"));
    }
    ext.push(Card::new("ZTILE1", int(tw as i64), "size of tiles to be compressed"));
    ext.push(Card::new("ZTILE2", int(th as i64), "size of tiles to be compressed"));
    ext.push(Card::new("ZCMPTYPE", s(ctype.zcmptype()), "compression type"));
    if ctype == CompressType::Rice1 {
        ext.push(Card::new("ZNAME1", s("BLOCKSIZE"), "RICE parameter name"));
        ext.push(Card::new("ZVAL1", int(DEFAULT_NBLOCK as i64), "RICE block size"));
        ext.push(Card::new("ZNAME2", s("BYTEPIX"), "RICE parameter name"));
        ext.push(Card::new("ZVAL2", int(rice_bytepix as i64), "bytes per pixel of original image"));
    }
    if ctype == CompressType::HCompress {
        ext.push(Card::new("ZNAME1", s("SCALE"), "HCOMPRESS parameter name"));
        ext.push(Card::new("ZVAL1", int(0), "lossless H-transform scale"));
        ext.push(Card::new("ZNAME2", s("SMOOTH"), "HCOMPRESS parameter name"));
        ext.push(Card::new("ZVAL2", int(0), "no smoothing"));
    }
    if zbitpix < 0 {
        let q = if !quantized_float {
            "NONE"
        } else {
            match plan.dither {
                DitherMethod::NoDither => "NO_DITHER",
                DitherMethod::Subtractive1 => "SUBTRACTIVE_DITHER_1",
                DitherMethod::Subtractive2 => "SUBTRACTIVE_DITHER_2",
            }
        };
        ext.push(Card::new("ZQUANTIZ", s(q), "Pixel Quantization Algorithm"));
        if dither_seed > 0 {
            ext.push(Card::new("ZDITHER0", int(dither_seed as i64), "initial dithering seed"));
        }
    }
    if let Some(z) = bzero {
        ext.push(Card::new("BZERO", int(z), "scaling offset of original image"));
        ext.push(Card::new("BSCALE", int(1), "scaling factor of original image"));
    }
    ext.push(Card::new("EXTNAME", s("COMPRESSED_IMAGE"), "name of this binary table extension"));
    // Copy user cards (image metadata) verbatim into the extension header,
    // skipping structural/Z-compression/table cards.
    for c in meta_cards {
        if c.key.is_empty()
            || crate::is_structural(&c.key)
            || c.key.starts_with('Z')
            || c.key.starts_with("TTYPE")
            || c.key.starts_with("TFORM")
            || c.key.starts_with("ZN")
            || c.key == "CHECKSUM"
            || c.key == "DATASUM"
            || c.key == "EXTNAME"
            || c.key == "BZERO"
            || c.key == "BSCALE"
        {
            continue;
        }
        ext.push(c.clone());
    }

    // --- Emit the extension (header, table, heap) --------------------------
    let mut out = Vec::new();
    write_header(&mut out, &ext);
    out.extend_from_slice(&table);
    out.extend_from_slice(&heap);
    out.resize(out.len().div_ceil(BLOCK) * BLOCK, 0);
    Ok(out)
}

/// The empty HDU a file with a compressed image starts with.
fn empty_primary() -> Vec<u8> {
    let mut out = Vec::new();
    let cards = [
        Card::new("SIMPLE", CardValue::Logical(true), "file does conform to FITS standard"),
        Card::new("BITPIX", CardValue::Int(16), "number of bits per data pixel"),
        Card::new("NAXIS", CardValue::Int(0), "number of data axes"),
        Card::new("EXTEND", CardValue::Logical(true), "FITS dataset may contain extensions"),
    ];
    write_header(&mut out, &cards);
    out
}

/// Serialise an image to a complete `.fz` FITS byte stream (placeholder
/// primary plus the `COMPRESSED_IMAGE` binary-table extension), like cfitsio's
/// file-level compressed images written by the engine's `savefits`.
#[allow(clippy::too_many_arguments)]
pub fn write_zimage(
    width: usize,
    height: usize,
    channels: usize,
    planes: &[Vec<f32>],
    zbitpix: i64,
    bzero: Option<i64>,
    meta_cards: &[Card],
    plan: &CompressPlan,
) -> Result<Vec<u8>> {
    let mut out = empty_primary();
    // A whole `.fz` file: primary + one extension, so the extension is HDU 1
    // (cfitsio curhdu when the engine writes its frame through `savefits`).
    out.extend_from_slice(&write_zimage_extension(width, height, channels, planes, zbitpix, bzero, meta_cards, plan, 1)?);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prng(state: &mut u64) -> u32 {
        // xorshift for reproducible pseudo-noise in tests.
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x as u32
    }

    fn patterns_u16(len: usize) -> Vec<Vec<u32>> {
        let mut seed = 0x1234_5678_9abc_def0u64;
        let hi: Vec<u32> = (0..len).map(|_| prng(&mut seed) & 0xffff).collect();
        let smooth: Vec<u32> = (0..len).map(|i| ((i as f32 * 0.01).sin() * 30000.0 + 32768.0) as u32 & 0xffff).collect();
        let flat: Vec<u32> = vec![32768; len];
        let extremes: Vec<u32> = (0..len).map(|i| if i % 2 == 0 { 0 } else { 65535 }).collect();
        let ext2: Vec<u32> = (0..len).map(|i| if i % 3 == 0 { 0x8000 } else { 0x0001 }).collect();
        // Also a short length 1..3 edge series in the vector set.
        vec![flat, smooth.clone(), hi.clone(), extremes, ext2, vec![42], vec![1, 2], vec![100, 200, 300]]
            .into_iter()
            .map(|mut v| {
                if v.is_empty() {
                    v.push(7)
                }
                v
            })
            .collect()
    }

    #[test]
    fn rice_roundtrip_u16() {
        for p in patterns_u16(2334) {
            let comp = rice_compress(&p, 2, 32);
            let back = rice_decompress(&comp, p.len(), 2, 32).expect("decompress");
            assert_eq!(back, p, "u16 roundtrip failed, compressed {} bytes", comp.len());
        }
    }

    #[test]
    fn rice_roundtrip_u32() {
        for p in patterns_u16(1200) {
            let p32: Vec<u32> = p.iter().map(|&v| (v << 16) ^ (v >> 8) | 0x55aa0000).collect();
            let comp = rice_compress(&p32, 4, 32);
            let back = rice_decompress(&comp, p32.len(), 4, 32).expect("decompress");
            assert_eq!(back, p32);
        }
        // High entropy i32.
        let mut seed = 987654321u64;
        let hi: Vec<u32> = (0..791).map(|_| prng(&mut seed)).collect();
        let comp = rice_compress(&hi, 4, 32);
        let back = rice_decompress(&comp, hi.len(), 4, 32).expect("decompress");
        assert_eq!(back, hi);
    }

    #[test]
    fn rice_roundtrip_u8() {
        let flat: Vec<u32> = vec![128; 57];
        let mut seed = 42u64;
        let rnd: Vec<u32> = (0..300).map(|_| prng(&mut seed) & 0xff).collect();
        let steps: Vec<u32> = (0..300u32).map(|i| (i * 7) % 256).collect();
        for p in [flat, rnd, steps] {
            let comp = rice_compress(&p, 1, 32);
            let back = rice_decompress(&comp, p.len(), 1, 32).expect("decompress");
            assert_eq!(back, p);
        }
    }

    #[test]
    fn rice_block_sizes() {
        let mut seed = 7777u64;
        let p: Vec<u32> = (0..1029).map(|_| prng(&mut seed) & 0xffff).collect();
        for nblock in [1usize, 7, 16, 32, 64, 512] {
            let comp = rice_compress(&p, 2, nblock);
            let back = rice_decompress(&comp, p.len(), 2, nblock).expect("decompress");
            assert_eq!(back, p, "nblock {nblock}");
        }
    }

    #[test]
    fn gzip_roundtrip_with_shuffle() {
        let mut seed = 5u64;
        let raw: Vec<u8> = (0..4096).flat_map(|_| (prng(&mut seed) & 0xffff).to_be_bytes()).collect();
        let sh = gzip_shuffle(&raw, 2);
        for g in [&raw, &sh] {
            let c = gzip_compress(g).expect("gzip");
            let d = gzip_decompress(&c).expect("gunzip");
            assert_eq!(&d, g);
        }
    }

    #[test]
    fn quantize_roundtrip_noisy_image() {
        // Smooth gradient + noise; q=16 must keep max error below the delta.
        let w = 100;
        let h = 100;
        let data: Vec<f32> = (0..w * h)
            .map(|i| {
                let x = (i % w) as f32;
                let _y = (i / w) as f32;
                700.0 + 40.0 * (x * 0.11).sin() + 0.8 * (((i as f32) * 2654435761.0).sin() * 43758.5).fract()
            })
            .collect();
        let q = quantize_f32(&data, w, h, 16.0).expect("quantizes");
        let ints: Vec<u32> = q.idata.iter().map(|&v| v as u32).collect();
        let back = unquantize(&ints, q.bscale, q.bzero);
        let max_err = data.iter().zip(&back).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        assert!(q.bscale > 0.0);
        assert!(max_err <= q.bscale as f32 * 0.5 + 1e-3, "max err {max_err} vs delta {}", q.bscale);
    }

    #[test]
    fn quantize_flat_returns_none() {
        let data = vec![400.0f32; 32 * 32];
        assert!(quantize_f32(&data, 32, 32, 16.0).is_none(), "flat tiles must fall back to raw");
    }
    /// Differential: a `SUBTRACTIVE_DITHER_2` RICE file written by astropy
    /// (CFITSIO semantics, `dither_seed=42`, tiles 80x16) must decode through
    /// our reader to the same values cfitsio produces - bit for bit when the
    /// unquantize arithmetic matches, and with exact zero restoration.
    #[test]
    fn reads_astropy_sd2_fixture_bit_exact() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
        let file = format!("{dir}/sd2_astropy_seed42.fit.fz");
        let img = crate::read_image(&file, Default::default()).expect("astropy fixture reads");
        assert_eq!((img.width(), img.height()), (80, 48), "fixture geometry");
        let raw = std::fs::read(format!("{dir}/sd2_astropy_seed42.fit.fz.ref.f32bin")).expect("reference dump");
        // astropy decodes to physical values; AstroT normalizes like the engine
        // (physical / 65535), so the reference is scaled the same way.
        let expect: Vec<f32> = raw.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]) / 65535.0).collect();
        let plane = img.plane(0).expect("mono plane");
        assert_eq!(plane.len(), expect.len());
        let mut exact = 0usize;
        let mut max_diff = 0f64;
        for (a, b) in plane.iter().zip(&expect) {
            if a == b {
                exact += 1;
            }
            max_diff = max_diff.max((f64::from(*a) - f64::from(*b)).abs());
        }
        assert!(max_diff <= 2e-6, "max diff vs cfitsio decode {max_diff} ({exact} of {} bit-equal)", expect.len());
        assert!(exact as f64 >= expect.len() as f64 * 0.99, "near-total bit equality, got {exact}/{}", expect.len());
        // SD2 promise: exact zeros are restored exactly (indices from the
        // generation script: (3,10), (17,55), (40,2) in row-major 80 wide).
        let orig_raw = std::fs::read(format!("{dir}/sd2_astropy_seed42.fit.fz.orig.f32bin")).expect("orig dump");
        let orig: Vec<f32> = orig_raw.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let zero_at: Vec<usize> = orig.iter().enumerate().filter(|(_, v)| **v == 0.0).map(|(i, _)| i).collect();
        assert_eq!(zero_at.len(), 3, "fixture has the planted zeros");
        for i in zero_at {
            assert_eq!(plane[i], 0.0, "zero at {i} restored exactly");
        }
    }

    #[test]
    fn cfitsio_random_stream_matches_reference() {
        // The published checksums of cfitsio's `fits_init_randoms`: the opening
        // seeds of `seed = 16807*seed (mod 2147483647)` starting from 1, and
        // the 10000th seed equal to 1043618065.
        let r = fits_rand_value();
        // cfitsio stores the table as f32: compare with the float-rounded
        // reference values (7.83e-6 needs ~9 decimal digits of headroom).
        let f64_to_f32 = |v: f64| v as f32;
        assert_eq!(r[0], f64_to_f32(16807.0 / 2147483647.0), "first value {}", r[0]);
        assert_eq!(r[1], f64_to_f32(282475249.0 / 2147483647.0), "second value {}", r[1]);
        assert_eq!(r[2], f64_to_f32(1622650073.0 / 2147483647.0));
        // The init function already asserts the 10000th seed; restate the exact
        // value as documentation of the cfitsio contract.
        let mut seed: f64 = 1.0;
        for _ in 0..N_RANDOM {
            let t = 16807.0 * seed;
            seed = t - 2147483647.0 * (t / 2147483647.0) as i64 as f64;
        }
        assert_eq!(seed as i64, 1043618065);
    }

    #[test]
    fn quantize_sd2_preserves_zeros_exactly() {
        // A tile mixing real zeros with gentle signal: SUBTRACTIVE_DITHER_2 must
        // write the ZERO_VALUE sentinel for every exact 0.0 and restore 0.0 on
        // unquantize, while dithering everything else (the quantized integers
        // differ from the deterministic rounding of NO_DITHER).
        let w = 32;
        let h = 4;
        let mut data: Vec<f32> = (0..w * h).map(|i| 512.0 + 170.0 * (i as f32 * 0.37).sin()).collect();
        data[5] = 0.0;
        data[37] = 0.0;
        data[100] = 0.0;
        let tile_row = 2u64; // table row (so the dither stream is active)
        let seed = 7u64;
        let q = quantize_f32_dither(&data, w, h, 16.0, tile_row, seed, DitherMethod::Subtractive2).expect("quantizes");
        assert_eq!(q.idata[5], ZERO_VALUE_I32, "zero pixel keeps the sentinel");
        assert_eq!(q.idata[37], ZERO_VALUE_I32);
        assert_eq!(q.idata[100], ZERO_VALUE_I32);
        let ints: Vec<u32> = q.idata.iter().map(|&v| v as u32).collect();
        // Unquantize with the same row+seed: symmetric stream.
        let back = unquantize_dither(&ints, q.bscale, q.bzero, tile_row + seed, DitherMethod::Subtractive2);
        assert_eq!(back[5], 0.0, "zero comes back exactly");
        assert_eq!(back[37], 0.0);
        assert_eq!(back[100], 0.0);
        let max_err = data.iter().zip(&back).filter(|(a, _)| **a != 0.0).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        assert!(max_err <= q.bscale as f32 * 0.5 + 1e-3, "dithered err {max_err} vs delta {}", q.bscale);
        // Same inputs without dithering differ on at least some nonzero pixels.
        let plain = quantize_f32_dither(&data, w, h, 16.0, 0, 0, DitherMethod::NoDither).expect("plain");
        assert_ne!(plain.idata, q.idata, "the stream actually perturbs quantization");
    }

    #[test]
    fn quantize_seed_of_one_on_first_tile_row_stays_deterministic() {
        // irow = 1 + 1 - 1 = 1 > 0: cfitsio still dithers. The seed=0 path
        // (never written to files) is the only no-dither branch.
        let data: Vec<f32> =
            (0..64).map(|i| 300.0 + 25.0 * (i as f32 * 0.11).sin() + ((i as u64 * 2654435761u64) % 977) as f32 * 0.05).collect();
        let a = quantize_f32_dither(&data, 16, 4, 16.0, 1, 1, DitherMethod::Subtractive2).expect("q");
        let b = quantize_f32_dither(&data, 16, 4, 16.0, 1, 1, DitherMethod::Subtractive2).expect("q2");
        assert_eq!(a.idata, b.idata, "same tile+seed -> same dithering");
        let c = quantize_f32_dither(&data, 16, 4, 16.0, 2, 1, DitherMethod::Subtractive2).expect("q3");
        assert_ne!(a.idata, c.idata, "different row -> different offsets");
    }

    /// HCOMPRESS tiles need a last tile of at least 4 pixels on both axes: the
    /// writer names the axis and the sizes instead of producing a file the other
    /// decoders (Astropy's included) reject.
    #[test]
    fn hcompress_refuses_an_edge_tile_narrower_than_four_pixels() {
        let mut planes = vec![vec![0.1f32; 34 * 20]];
        let plan = CompressPlan { ctype: CompressType::HCompress, qlevel: 16.0, tile: Some((16, 16)), ..CompressPlan::default() };
        let err = write_zimage(34, 20, 1, &planes, -32, None, &[], &plan).expect_err("34 columns leave 2");
        let text = err.to_string();
        assert!(text.contains("at least 4 columns"), "{text}");
        assert!(text.contains("34-column image") && text.contains("leaves 2"), "{text}");
        // 40 columns leave 8 and 20 rows leave 4: the geometry is accepted.
        planes[0] = vec![0.1f32; 40 * 20];
        let ok = write_zimage(40, 20, 1, &planes, -32, None, &[], &plan);
        assert!(ok.is_ok(), "8-column and 4-row last tiles are within the rule: {ok:?}");
    }

    #[test]
    fn default_ztile_full_rows_sixteen_rows() {
        // cfitsio (`actual_tilesize`): columns span the whole row, rows 16 for
        // divisible heights; tiny images use the whole height.
        assert_eq!(default_ztile(512, 480), (512, 16));
        // 105 % 16 = 6 > 3 is accepted (cfitsio only avoids remainders 1..=3).
        assert_eq!(default_ztile(340, 105), (340, 16));
        // 37 % 16 = 5 > 3 accepted; 31 % 16 = 15 > 3 accepted; 3 % 16 = 3 -> next.
        assert_eq!(default_ztile(64, 3), (64, 3));
        assert_eq!(default_ztile(64, 31), (64, 16));
        assert_eq!(default_ztile(100, 30), (100, 30));
        assert_eq!(default_ztile(17, 512), (17, 16));
    }

    // ------------------------------------------------------------------
    // End-to-end `.fz` file round trips through the reader of lib.rs.
    // ------------------------------------------------------------------
    fn synth_planes(w: usize, h: usize, c: usize, high_entropy: bool) -> Vec<Vec<f32>> {
        let mut seed = 0xC0FF_EE15_600D_u64;
        (0..c)
            .map(|ch| {
                (0..w * h)
                    .map(|i| {
                        if high_entropy {
                            (prng(&mut seed) % 65536) as f32
                        } else {
                            let x = (i % w) as f32;
                            let y = (i / w) as f32;
                            1000.0 + 300.0 * (x * 0.05 + ch as f32).sin() * (y * 0.03).cos() + ((i * 2654435761) % 997) as f32 * 0.01
                        }
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn fz_roundtrip_u16_rice() {
        // 305x197 crosses tile boundaries (100x100 tiles -> partials).
        let planes = synth_planes(305, 197, 1, false);
        let bytes = write_zimage(305, 197, 1, &planes, 16, Some(32768), &[], &CompressPlan::default()).expect("write");
        let img = crate::read_image_bytes(&bytes, crate::ReadOptions { hdu: None, raw_values: true }).expect("read");
        let plane = img.plane(0).unwrap();
        for (i, &v) in planes[0].iter().enumerate() {
            assert_eq!(plane[i], v.round().clamp(0.0, 65535.0), "pixel {i} differs");
        }
    }

    #[test]
    fn fz_roundtrip_u16_gzip1_and_gzip2() {
        let planes = synth_planes(120, 90, 1, false);
        for ctype in [CompressType::GZip1, CompressType::GZip2] {
            let plan = CompressPlan { ctype, qlevel: 16.0, tile: None, dither: DitherMethod::NoDither };
            let bytes = write_zimage(120, 90, 1, &planes, 16, Some(32768), &[], &plan).expect("write");
            let img = crate::read_image_bytes(&bytes, crate::ReadOptions { hdu: None, raw_values: true }).expect("read");
            let plane = img.plane(0).unwrap();
            for (i, &v) in planes[0].iter().enumerate() {
                assert_eq!(plane[i], v.round().clamp(0.0, 65535.0));
            }
        }
    }

    #[test]
    fn fz_roundtrip_high_entropy_uses_raw_fallback() {
        // Incompressible tiles remain valid COMPRESSED_DATA even when larger
        // than their original bytes; do not emit a nonstandard raw column.
        let planes = synth_planes(250, 250, 1, true);
        let bytes = write_zimage(250, 250, 1, &planes, 16, Some(32768), &[], &CompressPlan::default()).expect("write");
        let img = crate::read_image_bytes(&bytes, crate::ReadOptions { hdu: None, raw_values: true }).expect("read");
        let plane = img.plane(0).unwrap();
        for (i, &v) in planes[0].iter().enumerate() {
            assert_eq!(plane[i], v.round().clamp(0.0, 65535.0));
        }
    }

    #[test]
    fn fz_roundtrip_rgb_and_quantized_float() {
        let planes = synth_planes(301, 129, 3, false);
        let bytes = write_zimage(301, 129, 3, &planes, -32, None, &[], &CompressPlan::default()).expect("write");
        let img = crate::read_image_bytes(&bytes, crate::ReadOptions { hdu: None, raw_values: true }).expect("read");
        assert_eq!(img.channels(), 3);
        // Lossy quantization: the error must stay within the quantize step.
        for (ch, source) in planes.iter().enumerate().take(3) {
            let plane = img.plane(ch).unwrap();
            let max_err = source.iter().zip(plane).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
            let range = source.iter().copied().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
            assert!(max_err < (range.1 - range.0) * 0.02, "channel {ch} max err {max_err}");
        }
    }

    #[test]
    fn fz_roundtrip_u8() {
        let planes: Vec<Vec<f32>> = vec![(0..64 * 64).map(|i| (i % 240) as f32).collect()];
        let bytes = write_zimage(64, 64, 1, &planes, 8, None, &[], &CompressPlan::default()).expect("write");
        let img = crate::read_image_bytes(&bytes, crate::ReadOptions { hdu: None, raw_values: true }).expect("read");
        let plane = img.plane(0).unwrap();
        for (i, &v) in planes[0].iter().enumerate() {
            assert_eq!(plane[i], v);
        }
    }
}
