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

//! JPEG with a gain map (Ultra HDR 1.1 and ISO 21496-1): a normal picture, followed in the same
//! file by a grey one that says how much brighter each pixel is on a screen that can show it. A
//! program that does not know the second picture shows the first one.

const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const ISO: &[u8] = b"urn:iso:std:iso:ts:21496:-1\0";
/// The bytes of the index of the two pictures, from its byte order mark.
const INDEX: usize = 82;

fn segment(marker: u8, parts: &[&[u8]]) -> Vec<u8> {
    let len = 2 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = vec![0xFF, marker, (len >> 8) as u8, len as u8];
    parts.iter().for_each(|p| out.extend_from_slice(p));
    out
}

fn packet(description: &str) -> String {
    format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"AstroT\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
         <rdf:Description rdf:about=\"\" xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" {description}</rdf:Description></rdf:RDF></x:xmpmeta>"
    )
}

/// The end of the application segments that follow the start of a JPEG.
fn after_app(jpeg: &[u8]) -> usize {
    let mut at = 2;
    while let Some([0xFF, 0xE0..=0xEF, a, b]) = jpeg.get(at..at + 4) {
        at += 2 + usize::from(u16::from_be_bytes([*a, *b]));
    }
    at.min(jpeg.len())
}

/// `base` with the grey JPEG `map` as its gain map: black leaves a pixel as it is, white makes it
/// `2^stops` times brighter. `None` when either is no JPEG.
pub fn with_gain_map(base: &[u8], map: &[u8], stops: f64) -> Option<Vec<u8>> {
    if !base.starts_with(&[0xFF, 0xD8]) || !map.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let s = format!("{stops:.6}");
    let text = packet(&format!(
        "hdrgm:Version=\"1.0\" hdrgm:GainMapMin=\"0\" hdrgm:GainMapMax=\"{s}\" hdrgm:Gamma=\"1\" hdrgm:OffsetSDR=\"0\" \
         hdrgm:OffsetHDR=\"0\" hdrgm:HDRCapacityMin=\"0\" hdrgm:HDRCapacityMax=\"{s}\" hdrgm:BaseRenditionIsHDR=\"False\">"
    ));
    // the versions, one channel in the colour space of the picture, then fractions: the headroom
    // of the two pictures, the least and the greatest gain, the gamma and the two offsets
    let mut figures = vec![0u8, 0, 0, 0, 0x40];
    let n = (stops * 1e6).round() as u32;
    for (a, b) in [(0, 1), (n, 1_000_000), (0, 1), (n, 1_000_000), (1, 1), (0, 1), (0, 1)] {
        figures.extend(u32::to_be_bytes(a));
        figures.extend(u32::to_be_bytes(b));
    }
    let mut second = vec![0xFF, 0xD8];
    second.extend(segment(0xE1, &[XMP, text.as_bytes()]));
    second.extend(segment(0xE2, &[ISO, &figures]));
    second.extend_from_slice(&map[2..]);

    let item = |semantic: &str, length: String| {
        format!(
            "<rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"{semantic}\" Item:Mime=\"image/jpeg\"{length}/></rdf:li>"
        )
    };
    let text = packet(&format!(
        "xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" \
         hdrgm:Version=\"1.0\"><Container:Directory><rdf:Seq>{}{}</rdf:Seq></Container:Directory>",
        item("Primary", String::new()),
        item("GainMap", format!(" Item:Length=\"{}\"", second.len()))
    ));
    let cut = after_app(base);
    let mut out = base[..cut].to_vec();
    out.extend(segment(0xE1, &[XMP, text.as_bytes()]));
    out.extend(segment(0xE2, &[ISO, &[0; 4]]));
    // the offsets of the index count from its byte order mark, 8 bytes after its marker
    let origin = out.len() + 8;
    let first = origin + INDEX + base.len() - cut;
    let mut index = b"MM\0\x2A\0\0\0\x08\0\x03".to_vec();
    let mut entry = |tag: u16, kind: u16, count: u32, value: [u8; 4]| {
        index.extend(tag.to_be_bytes());
        index.extend(kind.to_be_bytes());
        index.extend(count.to_be_bytes());
        index.extend(value);
    };
    entry(0xB000, 7, 4, *b"0100");
    entry(0xB001, 4, 1, 2u32.to_be_bytes());
    entry(0xB002, 7, 32, 50u32.to_be_bytes());
    index.extend([0; 4]);
    for (kind, size, offset) in [(0x0003_0000u32, first, 0), (0, second.len(), first - origin)] {
        for v in [kind, size as u32, offset as u32, 0] {
            index.extend(v.to_be_bytes());
        }
    }
    out.extend(segment(0xE2, &[b"MPF\0", &index]));
    out.extend_from_slice(&base[cut..]);
    out.extend_from_slice(&second);
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_index_points_at_the_second_picture() {
        let img = astrot_core::Image::from_planar(32, 16, 1, (0..512).map(|i| i as f32 / 511.0).collect()).unwrap();
        let jpeg = crate::export::jpeg_bytes(&img, 90, false).unwrap();
        let out = with_gain_map(&jpeg, &jpeg, 2.0).unwrap();
        let mpf = out.windows(4).position(|w| w == b"MPF\0").unwrap() + 4;
        let long = |at: usize| u32::from_be_bytes(out[mpf + at..mpf + at + 4].try_into().unwrap()) as usize;
        let (first, size, offset) = (long(54), long(70), long(74));
        assert_eq!(mpf + offset, first);
        assert_eq!(first + size, out.len());
        assert_eq!(out[first - 2..first + 2], [0xFF, 0xD9, 0xFF, 0xD8]);
        assert!(out.windows(size.to_string().len() + 14).any(|w| w == format!("Item:Length=\"{size}\"").as_bytes()));
        let back = crate::jpeg::read_jpeg_bytes(std::path::Path::new("x.jpg"), &out).unwrap();
        let plain = crate::jpeg::read_jpeg_bytes(std::path::Path::new("x.jpg"), &jpeg).unwrap();
        assert_eq!(back.data(), plain.data(), "the normal picture is the same");
        assert!(with_gain_map(b"no", &jpeg, 1.0).is_none());
    }
}
