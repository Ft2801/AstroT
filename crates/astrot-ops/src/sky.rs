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

pub fn julian_date(unix_seconds: f64) -> f64 {
    unix_seconds / 86_400.0 + 2_440_587.5
}

/// Greenwich mean sidereal time in degrees, IAU 1982 (Meeus, chapter 12), for a Julian date.
pub fn gmst_deg(jd: f64) -> f64 {
    let d = jd - 2_451_545.0;
    let t = d / 36_525.0;
    let theta = 280.460_618_37 + 360.985_647_366_29 * d + 0.000_387_933 * t * t - t * t * t / 38_710_000.0;
    theta.rem_euclid(360.0)
}

/// Local sidereal time in degrees: the Greenwich value plus the east longitude.
pub fn lst_deg(unix_seconds: f64, longitude_deg: f64) -> f64 {
    (gmst_deg(julian_date(unix_seconds)) + longitude_deg).rem_euclid(360.0)
}

/// Hour angle in degrees, wrapped to `-180..180`.
pub fn hour_angle(lst: f64, ra_deg: f64) -> f64 {
    let h = (lst - ra_deg).rem_euclid(360.0);
    if h > 180.0 { h - 360.0 } else { h }
}

/// Altitude and azimuth in degrees of a position for a latitude and a sidereal time. Azimuth is
/// measured from the north through the east, as the reference panel prints it.
pub fn alt_az(ra_deg: f64, dec_deg: f64, lat_deg: f64, lst: f64) -> (f64, f64) {
    let (dec, lat, h) = (dec_deg.to_radians(), lat_deg.to_radians(), hour_angle(lst, ra_deg).to_radians());
    let sin_alt = dec.sin() * lat.sin() + dec.cos() * lat.cos() * h.cos();
    let alt = sin_alt.clamp(-1.0, 1.0).asin();
    let az = h.sin().atan2(h.cos() * lat.sin() - dec.tan() * lat.cos()) + std::f64::consts::PI;
    (alt.to_degrees(), az.to_degrees().rem_euclid(360.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_julian_date_of_j2000_is_the_epoch() {
        // 2000-01-01T12:00:00Z is JD 2451545.0.
        assert!((julian_date(946_728_000.0) - 2_451_545.0).abs() < 1e-9);
    }

    #[test]
    fn the_greenwich_sidereal_time_matches_the_reference_epoch() {
        // At J2000.0 the GMST is 280.46061837 degrees.
        assert!((gmst_deg(2_451_545.0) - 280.460_618_37).abs() < 1e-6);
        // One sidereal day later it returns to the same angle.
        assert!((gmst_deg(2_451_545.0 + 0.997_269_566_3) - 280.460_618_37).abs() < 1e-4);
    }

    #[test]
    fn a_star_on_the_meridian_has_the_hour_angle_of_the_longitude() {
        let lst = lst_deg(946_728_000.0, 9.19);
        assert!((lst - (280.460_618_37 + 9.19)).rem_euclid(360.0) < 1e-6);
        assert!(hour_angle(lst, lst).abs() < 1e-9);
        assert!((hour_angle(lst, lst + 10.0) + 10.0).abs() < 1e-9);
    }

    #[test]
    fn the_north_celestial_pole_sits_at_the_latitude() {
        let (alt, _) = alt_az(0.0, 90.0, 45.0, 123.0);
        assert!((alt - 45.0).abs() < 1e-9, "{alt}");
        let (alt, az) = alt_az(0.0, 0.0, 45.0, 0.0);
        assert!((alt - 45.0).abs() < 1e-9 && (az - 180.0).abs() < 1e-9, "{alt} {az}");
    }
}
