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
// This file is derived from or incorporates code from libjpeg-turbo
// (https://github.com/libjpeg-turbo/libjpeg-turbo: jccolor.c, jcsample.c,
// jcprepct.c, jccoefct.c, jfdctint.c, jcdctmgr.c, jcparam.c, jchuff.c,
// jstdhuff.c), based on the work of the Independent JPEG Group, under the IJG
// licence and the Modified (3-clause) BSD licence. Modified by Fabio Tempera
// (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! A baseline JPEG encoder with the arithmetic of libjpeg-turbo's defaults (what the engine's
//! `savejpg` writes through `jpeg_set_defaults` and `jpeg_set_quality`): RGB to YCbCr with the
//! fixed-point tables of `jccolor.c`, chroma 2x2 subsampled with the alternating bias of
//! `h2v2_downsample`, the edges repeated as `jcsample.c` and `jcprepct.c` do, the integer DCT
//! `jpeg_fdct_islow`, the reciprocal quantization of `jcdctmgr.c`, the standard tables scaled for
//! the quality and the standard Huffman codes. The coefficients, hence the decoded picture, are
//! the ones libjpeg-turbo produces.

const BITS_DC_LUMINANCE: [u8; 17] = [0, 0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const VAL_DC_LUMINANCE: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const BITS_DC_CHROMINANCE: [u8; 17] = [0, 0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const VAL_DC_CHROMINANCE: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const BITS_AC_LUMINANCE: [u8; 17] = [0, 0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125];
const VAL_AC_LUMINANCE: [u8; 162] = [
    1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6, 19, 81, 97, 7, 34, 113, 20, 50, 129, 145, 161, 8, 35, 66, 177, 193, 21, 82, 209, 240, 36, 51,
    98, 114, 130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84,
    85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 131, 132, 133, 134, 135, 136,
    137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183, 184,
    185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 225, 226, 227, 228, 229, 230, 231,
    232, 233, 234, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250,
];
const BITS_AC_CHROMINANCE: [u8; 17] = [0, 0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119];
const VAL_AC_CHROMINANCE: [u8; 162] = [
    0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50, 129, 8, 20, 66, 145, 161, 177, 193, 9, 35, 51, 82, 240, 21, 98,
    114, 209, 10, 22, 36, 52, 225, 37, 241, 23, 24, 25, 26, 38, 39, 40, 41, 42, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83,
    84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 130, 131, 132, 133, 134,
    135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182,
    183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 226, 227, 228, 229, 230,
    231, 232, 233, 234, 242, 243, 244, 245, 246, 247, 248, 249, 250,
];

const STD_LUMINANCE_QUANT: [u32; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22,
    37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const STD_CHROMINANCE_QUANT: [u32; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// `jpeg_natural_order`: the zigzag position k holds the natural index `NATURAL[k]`.
const NATURAL: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56,
    57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// `jpeg_quality_scaling` and `jpeg_add_quant_table` with `force_baseline`.
fn quant_table(base: &[u32; 64], quality: u8) -> [u16; 64] {
    let q = u32::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - q * 2 };
    let mut t = [0_u16; 64];
    for (i, b) in base.iter().enumerate() {
        t[i] = ((b * scale + 50) / 100).clamp(1, 255) as u16;
    }
    t
}

/// `compute_reciprocal` for one divisor, 16-bit DCT elements: (reciprocal, correction, shift).
fn reciprocal(divisor: u16) -> (u32, u32, i32) {
    if divisor == 1 {
        return (1, 0, -16);
    }
    let b = 15 - divisor.leading_zeros() as i32;
    let mut r = 16 + b;
    let mut fq = (1_u32 << r) / u32::from(divisor);
    let fr = (1_u32 << r) % u32::from(divisor);
    let mut c = u32::from(divisor) / 2;
    if fr == 0 {
        fq >>= 1;
        r -= 1;
    } else if fr <= u32::from(divisor) / 2 {
        c += 1;
    } else {
        fq += 1;
    }
    (fq, c, r - 16)
}

/// `quantize` of jcdctmgr.c for 8-bit samples.
fn quantize(work: &[i32; 64], div: &[(u32, u32, i32); 64], out: &mut [i16; 64]) {
    for i in 0..64 {
        let (recip, corr, shift) = div[i];
        let temp = work[i] as i16;
        let mag = u32::from(temp.unsigned_abs());
        let product = u64::from(mag + corr) * u64::from(recip);
        let q = (product >> (shift + 16)) as u16 as i16;
        out[i] = if temp < 0 { -q } else { q };
    }
}

fn descale(x: i32, n: u32) -> i32 {
    (x + (1 << (n - 1))) >> n
}

/// One pass of `jpeg_fdct_islow` over eight samples `v`, `shift_even` for the even outputs and
/// `shift_odd` for the products, `first` for the row pass (left shift of the DC terms).
fn fdct_1d(v: [i32; 8], first: bool) -> [i32; 8] {
    const CB: u32 = 13;
    const P1: u32 = 2;
    let (tmp0, tmp7) = (v[0] + v[7], v[0] - v[7]);
    let (tmp1, tmp6) = (v[1] + v[6], v[1] - v[6]);
    let (tmp2, tmp5) = (v[2] + v[5], v[2] - v[5]);
    let (tmp3, tmp4) = (v[3] + v[4], v[3] - v[4]);
    let (tmp10, tmp13, tmp11, tmp12) = (tmp0 + tmp3, tmp0 - tmp3, tmp1 + tmp2, tmp1 - tmp2);
    let shift = if first { CB - P1 } else { CB + P1 };
    let mut o = [0_i32; 8];
    if first {
        o[0] = (tmp10 + tmp11) << P1;
        o[4] = (tmp10 - tmp11) << P1;
    } else {
        o[0] = descale(tmp10 + tmp11, P1);
        o[4] = descale(tmp10 - tmp11, P1);
    }
    let z1 = (tmp12 + tmp13) * 4433;
    o[2] = descale(z1 + tmp13 * 6270, shift);
    o[6] = descale(z1 + tmp12 * -15137, shift);
    let (z1, z2, z3, z4) = (tmp4 + tmp7, tmp5 + tmp6, tmp4 + tmp6, tmp5 + tmp7);
    let z5 = (z3 + z4) * 9633;
    let (t4, t5, t6, t7) = (tmp4 * 2446, tmp5 * 16819, tmp6 * 25172, tmp7 * 12299);
    let (z1, z2) = (z1 * -7373, z2 * -20995);
    let (z3, z4) = (z3 * -16069 + z5, z4 * -3196 + z5);
    o[7] = descale(t4 + z1 + z3, shift);
    o[5] = descale(t5 + z2 + z4, shift);
    o[3] = descale(t6 + z2 + z3, shift);
    o[1] = descale(t7 + z1 + z4, shift);
    // The elements are 16-bit (`DCTELEM` of the 8-bit build).
    o.map(|x| i32::from(x as i16))
}

/// `jpeg_fdct_islow`: rows then columns, the output scaled up by eight.
fn fdct_islow(d: &mut [i32; 64]) {
    for row in 0..8 {
        let v: [i32; 8] = std::array::from_fn(|k| d[row * 8 + k]);
        d[row * 8..row * 8 + 8].copy_from_slice(&fdct_1d(v, true));
    }
    for col in 0..8 {
        let v: [i32; 8] = std::array::from_fn(|k| d[k * 8 + col]);
        let o = fdct_1d(v, false);
        for (k, x) in o.iter().enumerate() {
            d[k * 8 + col] = *x;
        }
    }
}

/// Rows of coding units transformed together: their coefficients wait in memory for the coder.
const ROWS: usize = 64;

/// A plane of samples padded to whole blocks.
struct Plane {
    w: usize,
    data: Vec<u8>,
}

impl Plane {
    /// The plane grown to `pw` x `ph` by repeating its last column and its last row.
    fn padded(data: &[u8], w: usize, h: usize, pw: usize, ph: usize) -> Self {
        let mut out = vec![0_u8; pw * ph];
        crate::parx::chunks_exact_mut_enum(&mut out, pw, |y, row| {
            let from = &data[y.min(h - 1) * w..][..w];
            for (x, v) in row.iter_mut().enumerate() {
                *v = from[x.min(w - 1)];
            }
        });
        Self { w: pw, data: out }
    }

    /// One block, the samples centred on zero (`convsamp`).
    fn block(&self, bx: usize, by: usize) -> [i32; 64] {
        std::array::from_fn(|i| i32::from(self.data[(by * 8 + i / 8) * self.w + bx * 8 + i % 8]) - 128)
    }
}

/// The code of every symbol of a Huffman table (`jpeg_make_c_derived_tbl`).
fn derive(bits: &[u8; 17], vals: &[u8]) -> [(u16, u8); 256] {
    let mut codes = [(0_u16, 0_u8); 256];
    let (mut code, mut k) = (0_u16, 0_usize);
    for (len, count) in bits.iter().enumerate().skip(1) {
        for _ in 0..*count {
            codes[vals[k] as usize] = (code, len as u8);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    codes
}

struct BitWriter {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl BitWriter {
    fn put(&mut self, code: u32, len: u32) {
        if len == 0 {
            return;
        }
        self.acc = (self.acc << len) | u64::from(code & ((1_u32 << len) - 1));
        self.n += len;
        while self.n >= 8 {
            let byte = (self.acc >> (self.n - 8)) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
            self.n -= 8;
            self.acc &= (1_u64 << self.n) - 1;
        }
    }

    /// The last byte filled with ones (`flush_bits`).
    fn flush(&mut self) {
        if self.n > 0 {
            let pad = 8 - self.n;
            self.put((1 << pad) - 1, pad);
        }
    }
}

fn nbits(v: i32) -> u32 {
    32 - v.unsigned_abs().leading_zeros()
}

/// `encode_one_block` of jchuff.c.
fn encode_block(bw: &mut BitWriter, coef: &[i16; 64], last_dc: &mut i32, dc: &[(u16, u8); 256], ac: &[(u16, u8); 256]) {
    let diff = i32::from(coef[0]) - *last_dc;
    *last_dc = i32::from(coef[0]);
    let n = nbits(diff);
    let (c, l) = dc[n as usize];
    bw.put(u32::from(c), u32::from(l));
    if n > 0 {
        let v = if diff < 0 { diff - 1 } else { diff };
        bw.put(v as u32, n);
    }
    let mut run = 0_u32;
    for &k in NATURAL.iter().skip(1) {
        let t = i32::from(coef[k]);
        if t == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            let (c, l) = ac[0xF0];
            bw.put(u32::from(c), u32::from(l));
            run -= 16;
        }
        let n = nbits(t);
        let (c, l) = ac[((run << 4) + n) as usize];
        bw.put(u32::from(c), u32::from(l));
        let v = if t < 0 { t - 1 } else { t };
        bw.put(v as u32, n);
        run = 0;
    }
    if run > 0 {
        let (c, l) = ac[0];
        bw.put(u32::from(c), u32::from(l));
    }
}

fn marker(out: &mut Vec<u8>, m: u8, body: &[u8]) {
    out.extend_from_slice(&[0xFF, m]);
    out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(body);
}

fn dqt(out: &mut Vec<u8>, id: u8, t: &[u16; 64]) {
    let mut body = vec![id];
    body.extend(NATURAL.iter().map(|&k| t[k] as u8));
    marker(out, 0xDB, &body);
}

fn dht(out: &mut Vec<u8>, class_id: u8, bits: &[u8; 17], vals: &[u8]) {
    let mut body = vec![class_id];
    body.extend_from_slice(&bits[1..]);
    body.extend_from_slice(vals);
    marker(out, 0xC4, &body);
}

/// Encode `pixels` (`width` x `height`, top row first, interleaved RGB for three channels or grey
/// for one) at `quality` the way libjpeg-turbo does with its defaults.
pub fn encode(pixels: &[u8], width: usize, height: usize, channels: usize, quality: u8) -> Vec<u8> {
    let color = channels == 3;
    let qy = quant_table(&STD_LUMINANCE_QUANT, quality);
    let qc = quant_table(&STD_CHROMINANCE_QUANT, quality);
    let divy: [(u32, u32, i32); 64] = std::array::from_fn(|i| reciprocal(qy[i] << 3));
    let divc: [(u32, u32, i32); 64] = std::array::from_fn(|i| reciprocal(qc[i] << 3));
    let mut out = Vec::new();
    out.extend_from_slice(&[0xFF, 0xD8]);
    marker(&mut out, 0xE0, &[b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0]);
    dqt(&mut out, 0, &qy);
    if color {
        dqt(&mut out, 1, &qc);
    }
    let mut sof = vec![8];
    sof.extend_from_slice(&(height as u16).to_be_bytes());
    sof.extend_from_slice(&(width as u16).to_be_bytes());
    if color {
        sof.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    } else {
        sof.extend_from_slice(&[1, 1, 0x11, 0]);
    }
    marker(&mut out, 0xC0, &sof);
    dht(&mut out, 0x00, &BITS_DC_LUMINANCE, &VAL_DC_LUMINANCE);
    dht(&mut out, 0x10, &BITS_AC_LUMINANCE, &VAL_AC_LUMINANCE);
    if color {
        dht(&mut out, 0x01, &BITS_DC_CHROMINANCE, &VAL_DC_CHROMINANCE);
        dht(&mut out, 0x11, &BITS_AC_CHROMINANCE, &VAL_AC_CHROMINANCE);
        marker(&mut out, 0xDA, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);
    } else {
        marker(&mut out, 0xDA, &[1, 1, 0x00, 0, 63, 0]);
    }
    let dcy = derive(&BITS_DC_LUMINANCE, &VAL_DC_LUMINANCE);
    let acy = derive(&BITS_AC_LUMINANCE, &VAL_AC_LUMINANCE);
    let dcc = derive(&BITS_DC_CHROMINANCE, &VAL_DC_CHROMINANCE);
    let acc = derive(&BITS_AC_CHROMINANCE, &VAL_AC_CHROMINANCE);
    let mut bw = BitWriter { out: Vec::new(), acc: 0, n: 0 };
    if !color {
        let (bwid, bhei) = (width.div_ceil(8), height.div_ceil(8));
        let plane = Plane::padded(pixels, width, height, bwid * 8, bhei * 8);
        let mut last = 0;
        // the blocks are transformed on every core, some rows of them at a time, and coded in order
        for first in (0..bhei).step_by(ROWS) {
            let blocks = crate::parx::gather_rows(ROWS.min(bhei - first), bwid * 64, |k, out| {
                for bx in 0..bwid {
                    let mut b = plane.block(bx, first + k);
                    fdct_islow(&mut b);
                    let mut coef = [0_i16; 64];
                    quantize(&b, &divy, &mut coef);
                    out.push(coef);
                }
            });
            blocks.iter().for_each(|coef| encode_block(&mut bw, coef, &mut last, &dcy, &acy));
        }
    } else {
        // `rgb_ycc_convert`: the fixed-point tables of jccolor.c.
        let fix = |x: f64| (x * 65536.0 + 0.5) as i64;
        let (fy, fcb, fcr) =
            ([fix(0.299), fix(0.587), fix(0.114)], [-fix(0.16874), -fix(0.33126), fix(0.5)], [fix(0.5), -fix(0.41869), -fix(0.08131)]);
        let (half, off) = (1_i64 << 15, 128_i64 << 16);
        let n = width * height;
        let (mut yp, mut cbp, mut crp) = (vec![0_u8; n], vec![0_u8; n], vec![0_u8; n]);
        crate::parx::each_mut_enum3(&mut yp, &mut cbp, &mut crp, |i, y, cb, cr| {
            let (r, g, b) = (i64::from(pixels[i * 3]), i64::from(pixels[i * 3 + 1]), i64::from(pixels[i * 3 + 2]));
            *y = ((fy[0] * r + fy[1] * g + fy[2] * b + half) >> 16) as u8;
            *cb = ((fcb[0] * r + fcb[1] * g + fcb[2] * b + off + half - 1) >> 16) as u8;
            *cr = ((fcr[0] * r + fcr[1] * g + fcr[2] * b + off + half - 1) >> 16) as u8;
        });
        // Luma at full size, its last column and row repeated over the blocks; chroma from the
        // rows paired (the last one repeated) and the columns repeated up to twice the chroma
        // blocks, then `h2v2_downsample`, its last row repeated down to the block.
        let (ybw, ybh) = (width.div_ceil(8), height.div_ceil(8));
        let (mcux, mcuy) = (width.div_ceil(16), height.div_ceil(16));
        let luma = Plane::padded(&yp, width, height, mcux * 16, mcuy * 16);
        let down = |src: &[u8]| -> Plane {
            let (ow, oh) = (mcux * 8, height.div_ceil(2));
            let mut d = vec![0_u8; ow * oh];
            crate::parx::chunks_exact_mut_enum(&mut d, ow, |oy, row| {
                let (r0, r1) = ((oy * 2).min(height - 1), (oy * 2 + 1).min(height - 1));
                let mut bias = 1_u32;
                for (ox, v) in row.iter_mut().enumerate() {
                    let (x0, x1) = ((ox * 2).min(width - 1), (ox * 2 + 1).min(width - 1));
                    let s = u32::from(src[r0 * width + x0])
                        + u32::from(src[r0 * width + x1])
                        + u32::from(src[r1 * width + x0])
                        + u32::from(src[r1 * width + x1]);
                    *v = ((s + bias) >> 2) as u8;
                    bias ^= 3;
                }
            });
            Plane::padded(&d, ow, oh, ow, mcuy * 8)
        };
        let (cb, cr) = (down(&cbp), down(&crp));
        let (mut ly, mut lcb, mut lcr) = (0, 0, 0);
        // The four blocks of luma and the two of chroma of a unit. The first of luma always lies in
        // the image.
        let unit = |mx: usize, my: usize| -> [[i16; 64]; 6] {
            let mut blocks = [[0_i16; 64]; 6];
            for (k, (dy, dx)) in [(0, 0), (0, 1), (1, 0), (1, 1)].into_iter().enumerate() {
                let (bx, by) = (mx * 2 + dx, my * 2 + dy);
                if bx < ybw && by < ybh {
                    let mut b = luma.block(bx, by);
                    fdct_islow(&mut b);
                    quantize(&b, &divy, &mut blocks[k]);
                } else {
                    // `compress_data`: a dummy block keeps the DC of the block before it.
                    blocks[k][0] = blocks[k - 1][0];
                }
            }
            for (plane, out) in [&cb, &cr].into_iter().zip(&mut blocks[4..]) {
                let mut b = plane.block(mx, my);
                fdct_islow(&mut b);
                quantize(&b, &divc, out);
            }
            blocks
        };
        for first in (0..mcuy).step_by(ROWS) {
            let units =
                crate::parx::gather_rows(ROWS.min(mcuy - first), mcux * 384, |k, out| out.extend((0..mcux).map(|mx| unit(mx, first + k))));
            for blocks in &units {
                blocks[..4].iter().for_each(|coef| encode_block(&mut bw, coef, &mut ly, &dcy, &acy));
                encode_block(&mut bw, &blocks[4], &mut lcb, &dcc, &acc);
                encode_block(&mut bw, &blocks[5], &mut lcr, &dcc, &acc);
            }
        }
    }
    bw.flush();
    out.extend_from_slice(&bw.out);
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Byte-for-byte comparison against libjpeg-turbo (Pillow, quality 100) on an 11x7 image
    /// whose width and height are not multiples of the sampling factors: the padding of the
    /// edge blocks and the colour conversion are exercised together.
    #[test]
    fn the_stream_matches_libjpeg_turbo_byte_for_byte() {
        let text = include_str!("../tests/data/jpeg_turbo_q100.txt");
        let mut lines = text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty());
        let size: Vec<&str> = lines.next().expect("size line").split_whitespace().collect();
        let (w, h, c): (usize, usize, usize) = (size[1].parse().expect("w"), size[2].parse().expect("h"), size[3].parse().expect("c"));
        let mut pixels = Vec::with_capacity(w * h * c);
        for _ in 0..h {
            for field in lines.next().expect("pixel row").split_whitespace() {
                pixels.push(field.parse::<u8>().expect("sample"));
            }
        }
        assert_eq!(pixels.len(), w * h * c, "the fixture holds the whole frame");
        let head: Vec<&str> = lines.next().expect("jpeg line").split_whitespace().collect();
        let len: usize = head[1].parse().expect("jpeg length");
        let mut hex = String::new();
        while hex.len() < len * 2 {
            hex.push_str(lines.next().expect("hex row").trim());
        }
        let mut expect = Vec::with_capacity(len);
        for pair in hex.as_bytes().as_chunks::<2>().0 {
            expect.push(u8::from_str_radix(std::str::from_utf8(pair).expect("ascii"), 16).expect("hex"));
        }
        let got = encode(&pixels, w, h, c, 100);
        assert_eq!(got.len(), expect.len(), "encoded length: ours {} against libjpeg-turbo {}", got.len(), expect.len());
        for (i, (&a, &b)) in got.iter().zip(&expect).enumerate() {
            assert_eq!(a, b, "byte {i}: ours {a:#04x} against libjpeg-turbo {b:#04x}");
        }
    }
}
