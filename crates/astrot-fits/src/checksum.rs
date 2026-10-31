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
// -----------------------------------------------------------------------------

use astrot_core::{Card, CardValue, Error, Result};

use crate::BLOCK;
use crate::card::format_card;

/// Ones' complement sum of `bytes` (a whole number of 2880-byte records), continuing `sum`.
pub fn ones_complement_sum(bytes: &[u8], sum: u32) -> u32 {
    let mut hi = u64::from(sum >> 16);
    let mut lo = u64::from(sum & 0xffff);
    for record in bytes.chunks(BLOCK) {
        for w in record.chunks_exact(4) {
            hi += u64::from(u16::from_be_bytes([w[0], w[1]]));
            lo += u64::from(u16::from_be_bytes([w[2], w[3]]));
        }
        let (mut hc, mut lc) = (hi >> 16, lo >> 16);
        while hc != 0 || lc != 0 {
            hi = (hi & 0xffff) + lc;
            lo = (lo & 0xffff) + hc;
            hc = hi >> 16;
            lc = lo >> 16;
        }
    }
    ((hi << 16) | lo) as u32
}

/// cfitsio `ffesum`: encode a 32-bit sum as 16 ASCII characters avoiding punctuation.
pub fn encode_sum(sum: u32, complement: bool) -> String {
    const EXCLUDE: [u8; 13] = [0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60];
    let value = if complement { 0xffff_ffff - sum } else { sum };
    let mut asc = [0u8; 16];
    for ii in 0..4 {
        let byte = ((value >> (24 - 8 * ii)) & 0xff) as i32;
        let quotient = byte / 4 + 0x30;
        let remainder = byte % 4;
        let mut ch = [quotient; 4];
        ch[0] += remainder;
        let mut check = true;
        while check {
            check = false;
            for &ex in &EXCLUDE {
                for jj in [0usize, 2] {
                    if ch[jj] as u8 == ex || ch[jj + 1] as u8 == ex {
                        ch[jj] += 1;
                        ch[jj + 1] -= 1;
                        check = true;
                    }
                }
            }
        }
        for jj in 0..4 {
            asc[4 * jj + ii] = ch[jj] as u8;
        }
    }
    (0..16).map(|i| asc[(i + 15) % 16] as char).collect()
}

/// Add or refresh CHECKSUM and DATASUM in a single-HDU FITS byte stream. Existing cards
/// with these keys are dropped and the two cards are appended before END (cfitsio appends
/// them when absent); `timestamp` goes into the comments like cfitsio's.
pub fn add_checksum(bytes: &[u8], timestamp: &str) -> Result<Vec<u8>> {
    let end = bytes
        .chunks(80)
        .position(|r| r.len() == 80 && &r[..3] == b"END" && r[3..].iter().all(|&c| c == b' '))
        .ok_or_else(|| Error::format("FITS", "no END card"))?;
    let header_len = (end + 1) * 80;
    let header_len = header_len.div_ceil(BLOCK) * BLOCK;
    if bytes.len() < header_len || (bytes.len() - header_len) % BLOCK != 0 {
        return Err(Error::format("FITS", "data unit is not a whole number of records"));
    }
    let data = &bytes[header_len..];
    let datasum = ones_complement_sum(data, 0);
    let mut header: Vec<u8> = Vec::with_capacity(header_len + BLOCK);
    for r in bytes[..end * 80].chunks(80) {
        let key = std::str::from_utf8(&r[..8]).unwrap_or("").trim_end();
        if key != "CHECKSUM" && key != "DATASUM" {
            header.extend_from_slice(r);
        }
    }
    let ck_at = header.len();
    for c in [
        Card::new("CHECKSUM", CardValue::Str("0000000000000000".into()), format!("HDU checksum updated {timestamp}")),
        Card::new("DATASUM", CardValue::Str(datasum.to_string()), format!("data unit checksum updated {timestamp}")),
    ] {
        for line in format_card(&c) {
            header.extend_from_slice(line.as_bytes());
        }
    }
    header.extend_from_slice(format!("{:<80}", "END").as_bytes());
    header.resize(header.len().div_ceil(BLOCK) * BLOCK, b' ');
    let sum = ones_complement_sum(&header, datasum);
    let code = encode_sum(sum, true);
    // The placeholder sits at column 11 ("CHECKSUM= '"), 16 characters wide.
    header[ck_at + 11..ck_at + 27].copy_from_slice(code.as_bytes());
    header.extend_from_slice(data);
    Ok(header)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn encode_matches_the_fits_checksum_paper_example() {
        // Seaman et al., FITS Checksum Proposal: 868229149 complemented encodes as "hcHjjc9ghcEghc9g".
        assert_eq!(encode_sum(868_229_149, true), "hcHjjc9ghcEghc9g");
    }

    #[test]
    fn checksummed_hdu_sums_to_negative_zero() {
        let img = astrot_core::Image::from_planar(7, 5, 1, vec![0.25f32; 7 * 5]).unwrap();
        let bytes = crate::write_image_bytes(&img, astrot_core::SampleFormat::U16).unwrap();
        let out = add_checksum(&bytes, "2026-10-16T00:00:00").unwrap();
        assert_eq!(ones_complement_sum(&out, 0), 0xffff_ffff);
        // Refreshing is idempotent in layout and still valid.
        let again = add_checksum(&out, "2026-10-16T00:00:00").unwrap();
        assert_eq!(again, out);
    }
}
