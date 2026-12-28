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

//! The names of the objects of the sky, written as the catalogues write them whatever the way they
//! are typed: `m42`, `M-42`, `Messier 42` and `M  42` are all `M 42`.

/// The catalogues whose objects are a number: how people write the name of each one (letters and
/// digits only, upper case) and how it is written before the number.
const CATALOGUES: &[(&[&str], &str)] = &[
    (&["MESSIER", "M"], "M "),
    (&["NGC", "N"], "NGC "),
    (&["IC", "I"], "IC "),
    (&["CALDWELL", "C"], "C "),
    (&["SHARPLESS2", "SH2"], "Sh2-"),
    (&["BARNARD", "B"], "B "),
    (&["VDB"], "vdB "),
    (&["LDN"], "LDN "),
    (&["LBN"], "LBN "),
    (&["PGC", "LEDA"], "PGC "),
    (&["UGC"], "UGC "),
    (&["ARP"], "Arp "),
    (&["ABELL"], "Abell "),
    (&["HICKSON", "HCG"], "HCG "),
    (&["COLLINDER", "CR"], "Cr "),
    (&["MELOTTE", "MEL"], "Mel "),
    (&["TRUMPLER", "TR"], "Tr "),
    (&["STOCK"], "Stock "),
    (&["MARKARIAN", "MRK"], "Mrk "),
    (&["HIP"], "HIP "),
    (&["HD"], "HD "),
    (&["HR"], "HR "),
    (&["SAO"], "SAO "),
];

/// The constellations as the names of the stars write them.
const CONSTELLATIONS: [&str; 88] = [
    "And", "Ant", "Aps", "Aql", "Aqr", "Ara", "Ari", "Aur", "Boo", "CMa", "CMi", "CVn", "Cae", "Cam", "Cap", "Car", "Cas", "Cen", "Cep",
    "Cet", "Cha", "Cir", "Cnc", "Col", "Com", "CrA", "CrB", "Crt", "Cru", "Crv", "Cyg", "Del", "Dor", "Dra", "Equ", "Eri", "For", "Gem",
    "Gru", "Her", "Hor", "Hya", "Hyi", "Ind", "LMi", "Lac", "Leo", "Lep", "Lib", "Lup", "Lyn", "Lyr", "Men", "Mic", "Mon", "Mus", "Nor",
    "Oct", "Oph", "Ori", "Pav", "Peg", "Per", "Phe", "Pic", "PsA", "Psc", "Pup", "Pyx", "Ret", "Scl", "Sco", "Sct", "Ser", "Sex", "Sge",
    "Sgr", "Tau", "Tel", "TrA", "Tri", "Tuc", "UMa", "UMi", "Vel", "Vir", "Vol", "Vul",
];

fn blank(c: char) -> bool {
    c.is_whitespace() || matches!(c, '-' | '_' | '.')
}

/// `NGC 7000`, `Sh2-155`, `NGC 7000A`: a catalogue and a number, with one letter after it at most.
fn numbered(text: &str) -> Option<String> {
    let id: String = text.chars().filter(|c| !blank(*c)).collect::<String>().to_ascii_uppercase();
    CATALOGUES.iter().flat_map(|(forms, written)| forms.iter().map(move |f| (f, written))).find_map(|(form, written)| {
        let rest = id.strip_prefix(form)?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (number, tail) = rest.split_at(digits);
        let number = number.trim_start_matches('0');
        let plain = !number.is_empty() && tail.len() <= 1 && tail.bytes().all(|b| b.is_ascii_uppercase());
        plain.then(|| format!("{written}{number}{tail}"))
    })
}

/// `SS Cyg`, `V404 Cyg`: a variable star and its constellation.
fn variable(text: &str) -> Option<String> {
    let mut words = text.split(|c: char| c.is_whitespace() || c == '_').filter(|w| !w.is_empty());
    let (star, place) = match (words.next()?, words.next(), words.next()) {
        (star, Some(place), None) => (star, place),
        // `v404cyg`; two letters in one word with a constellation may be anything (`Hydra`)
        (word, None, None) if word.is_ascii() && word.len() > 4 && word[1..].starts_with(|c: char| c.is_ascii_digit()) => {
            word.split_at(word.len() - 3)
        }
        _ => return None,
    };
    let place = CONSTELLATIONS.iter().find(|c| c.eq_ignore_ascii_case(place))?;
    let star = star.to_ascii_uppercase();
    let number = star.strip_prefix('V').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let letters = star.len() <= 2 && star.bytes().all(|b| b.is_ascii_uppercase());
    (number || letters).then(|| format!("{star} {place}"))
}

/// The name of an object as the catalogues write it. A name of no known form (`Andromeda Galaxy`)
/// only loses the spaces it has too many.
pub fn object(text: &str) -> String {
    numbered(text).or_else(|| variable(text)).unwrap_or_else(|| text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The name of an object for a file: `M42`, `NGC7000`. A name of no known form stays as it is.
pub fn for_file(text: &str) -> String {
    numbered(text).map_or_else(|| text.trim().to_string(), |name| name.replace(' ', ""))
}

/// Whether two names are the same object, however they are typed.
pub fn same(a: &str, b: &str) -> bool {
    object(a).eq_ignore_ascii_case(&object(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_has_one_name_however_it_is_typed() {
        for (written, typed) in [
            ("M 42", &["m42", "M42", "m 42", "M-42", "Messier 42", " messier42 ", "M  042"][..]),
            ("NGC 7000", &["ngc7000", "NGC-7000", "n7000", "Ngc 7000"]),
            ("NGC 5194A", &["ngc 5194a"]),
            ("IC 434", &["ic434", "I.C. 434"]),
            ("Sh2-155", &["sh2155", "SH 2-155", "sh2 155", "Sharpless 2-155"]),
            ("vdB 142", &["VDB142", "vdb 142"]),
            ("B 33", &["b33", "Barnard 33"]),
            ("Abell 2151", &["abell2151"]),
            ("SS Cyg", &["ss cyg", "SS  CYG"]),
            ("T CrB", &["t crb"]),
            ("V404 Cyg", &["v404cyg", "V404 CYG"]),
        ] {
            assert_eq!(object(written), written);
            for t in typed {
                assert_eq!(object(t), written, "{t}");
                assert!(same(t, written));
            }
        }
    }

    #[test]
    fn other_names_stay_as_they_are() {
        for name in
            ["Andromeda Galaxy", "Hydra", "Vega", "Mars", "M 42 Orion", "2MASS J05352184", "C/2023 A3", "M", "Città 5", "è", "SN 2023ixf"]
        {
            assert_eq!(object(name), name);
        }
        assert_eq!(object("  Horsehead   Nebula "), "Horsehead Nebula");
        assert_eq!(object(""), "");
        assert!(!same("M 42", "M 43"));
        assert_eq!([for_file("messier 42"), for_file("ngc 7000"), for_file("M31 final")], ["M42", "NGC7000", "M31 final"]);
    }
}
