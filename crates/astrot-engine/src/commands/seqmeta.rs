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

use astrot_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::misc::{KeyOp, apply_key_op, parse_key_words};
use super::sequence::load_sequence;
use super::{de, seqproc, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

// ------------------------------------------------------------------------- seqheader

#[derive(Debug, Serialize, Deserialize)]
struct SeqHeaderParams {
    seq: String,
    #[serde(deserialize_with = "crate::commands::de_words")]
    keys: Vec<String>,
    #[serde(default)]
    out: Option<String>,
    #[serde(default)]
    sel: bool,
}

fn parse_seqheader(args: &[String]) -> Result<Value> {
    if args.len() < 2 {
        return Err(Error::param("arguments", "usage: seqheader sequencename keyword [keyword2 ...] [-sel] [-out=file.csv]"));
    }
    let mut keys = Vec::new();
    let mut i = 1;
    while i < args.len() && !args[i].starts_with('-') {
        keys.push(args[i].clone());
        i += 1;
    }
    let mut p = SeqHeaderParams { seq: args[0].clone(), keys, out: None, sel: false };
    for a in &args[i..] {
        if let Some(v) = a.strip_prefix("-out=") {
            if v.is_empty() {
                return Err(Error::param("-out", format!("Missing argument to {a}, aborting.")));
            }
            p.out = Some(v.to_string());
        } else if a == "-sel" {
            p.sel = true;
        }
    }
    ser(&p)
}

/// cfitsio `ffgknm`: the keyword name of a record (up to a blank or `=`).
fn record_name(rec: &str) -> &str {
    let end = rec.find([' ', '=']).unwrap_or(rec.len()).min(rec.len());
    &rec[..end]
}

/// cfitsio `ffgcrd` for a plain keyword name: case-insensitive search starting at `*next`,
/// wrapping to the start; on success `*next` points after the record found.
fn find_record<'a>(records: &'a [String], name: &str, next: &mut usize) -> Option<&'a str> {
    let key = name.trim().to_ascii_uppercase();
    let n = records.len();
    let order = (*next..n).chain(0..(*next).min(n));
    for i in order {
        if record_name(&records[i]).to_ascii_uppercase() == key {
            *next = i + 1;
            return Some(&records[i]);
        }
    }
    None
}

/// the engine `header_hook`: the comma-joined values of the keywords found (missing ones are
/// skipped; the separator is added before every value but the first keyword's).
fn header_values(records: &[String], keys: &[String]) -> String {
    let mut out = String::new();
    let mut next = 0usize;
    for (i, k) in keys.iter().enumerate() {
        if let Some(rec) = find_record(records, k, &mut next) {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&astrot_fits::record_value_string(rec));
        }
    }
    out
}

fn exec_seqheader(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqHeaderParams = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let header = p.keys.join(", ");
    let mut messages = Vec::new();
    let mut file_text: Option<String> = None;
    if let Some(out) = &p.out {
        file_text = Some(format!("# image number,{header}\n"));
        messages.push(format!("The file {out} has been created."));
    }
    let indices: Vec<usize> = (0..seq.imgparam.len()).filter(|&i| !p.sel || seq.imgparam[i].incl).collect();
    if indices.is_empty() {
        return Err(Error::param("sequence", "No image selected for processing, aborting"));
    }
    let token_keys: Vec<&str> = header.split(',').collect();
    for &i in &indices {
        let path =
            seq.image_path(i).ok_or_else(|| Error::param("sequence", format!("image {} of sequence {} not found", i + 1, seq.name)))?;
        let records = match seq.seq_type {
            astrot_seq::SeqType::Regular => astrot_fits::image_header_records(&path)?,
            astrot_seq::SeqType::FitSeq => astrot_fits::image_header_records_at(&path, i)?,
            astrot_seq::SeqType::Ser => return Err(no_keywords()),
        };
        let values = header_values(&records, &p.keys);
        if let Some(t) = file_text.as_mut() {
            t.push_str(&format!("{},{values}\n", i + 1));
        } else {
            let token_values: Vec<&str> = values.split(',').collect();
            let mut line = String::new();
            for (k, val) in token_keys.iter().zip(token_values.iter()) {
                line.push_str(&format!("{k} = {val},"));
            }
            if !line.is_empty() {
                messages.push(format!("Image {}, {line}", i + 1));
            }
        }
    }
    if let (Some(out), Some(text)) = (&p.out, &file_text) {
        let dest = e.resolve(out);
        astrot_core::atomic::save(&dest, text.as_bytes()).map_err(|err| Error::io(&dest, err))?;
    }
    Ok(Outcome { messages, data: Some(json!({ "images": indices.len(), "keys": p.keys })) })
}

// ------------------------------------------------------------------------- sequpdate_key

#[derive(Debug, Serialize, Deserialize)]
struct SeqKeyParams {
    seq: String,
    op: KeyOp,
}

fn parse_sequpdate_key(args: &[String]) -> Result<Value> {
    let seq = args.first().ok_or_else(|| Error::param("arguments", "usage: sequpdate_key sequencename key value [keycomment]"))?;
    let op = parse_key_words(&args[1..])?;
    ser(&SeqKeyParams { seq: seq.clone(), op })
}

fn no_keywords() -> Error {
    Error::param("sequence", "a SER file has no header keywords")
}

/// `process_seq_update_key` + `start_sequence_keywords`: every selected frame is read like
/// `load`, updated, and saved back under its sequence name with the current extension
/// (`savefits`); a frame whose update fails is left untouched without failing the command.
fn exec_sequpdate_key(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqKeyParams = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let indices: Vec<usize> = (0..seq.imgparam.len()).filter(|&i| seq.imgparam[i].incl).collect();
    if indices.is_empty() {
        return Err(Error::param("sequence", "No image selected for processing, aborting"));
    }
    let mut messages = vec!["Updating keywords...".to_string(), "keywords update: processing...".to_string()];
    let ext = seqproc::fits_ext(e);
    let mut updated = 0usize;
    match seq.seq_type {
        astrot_seq::SeqType::Regular => {}
        astrot_seq::SeqType::Ser => return Err(no_keywords()),
        astrot_seq::SeqType::FitSeq => {
            // every frame is an HDU of the same file, whose header alone is written again
            let path = seq.image_path(0).ok_or_else(|| Error::param("sequence", format!("image 1 of sequence {} not found", seq.name)))?;
            let mut header = astrot_core::Image::new(1, 1, 1)?;
            updated = astrot_fits::rewrite_header_file(&path, |hdu, cards| {
                if !indices.contains(&hdu) {
                    return Ok(false);
                }
                header.meta.cards.clone_from(cards);
                match apply_key_op(&mut header, &p.op) {
                    Ok(_) => {
                        cards.clone_from(&header.meta.cards);
                        Ok(true)
                    }
                    Err(err) => {
                        messages.push(format!("image {}: {err}", hdu + 1));
                        Ok(false)
                    }
                }
            })?;
            messages.push("Sequence processing succeeded.".into());
            return Ok(Outcome { messages, data: Some(json!({ "images": indices.len(), "updated": updated })) });
        }
    }
    for &i in &indices {
        let path =
            seq.image_path(i).ok_or_else(|| Error::param("sequence", format!("image {} of sequence {} not found", i + 1, seq.name)))?;
        let mut img = astrot_io::load(&path)?;
        match apply_key_op(&mut img, &p.op) {
            Ok(_) => {
                let name = seqproc::prefixed_name(&seq, "", seq.imgparam[i].filenum, &ext);
                let dest = seq.dir.join(name);
                astrot_fits::write_image(&dest, &img, seqproc::orig_bitpix_format(&img))?;
                updated += 1;
            }
            Err(err) => messages.push(format!("image {}: {err}", i + 1)),
        }
    }
    messages.push("Sequence processing succeeded.".into());
    seq.write()?;
    Ok(Outcome { messages, data: Some(json!({ "images": indices.len(), "updated": updated })) })
}

// ------------------------------------------------------------------------- seqclean

#[derive(Debug, Serialize, Deserialize)]
struct SeqCleanParams {
    seq: String,
    reg: bool,
    stat: bool,
    sel: bool,
    /// `-mpp`: clears the `<seqname>.mpp` multipoint sidecar (the engine 1.5).
    mpp: bool,
}

fn parse_seqclean(args: &[String]) -> Result<Value> {
    let seq = args.first().ok_or_else(|| Error::param("arguments", "usage: seqclean sequencename [-reg] [-stat] [-sel] [-mpp]"))?;
    let mut p = SeqCleanParams { seq: seq.clone(), reg: false, stat: false, sel: false, mpp: false };
    if args.len() > 1 {
        for a in &args[1..] {
            match a.as_str() {
                "-reg" => p.reg = true,
                "-stat" => p.stat = true,
                "-sel" => p.sel = true,
                // the engine 1.5 `process_seq_clean` (command.c:247): the PSS/multipoint sidecar.
                "-mpp" => p.mpp = true,
                _ => return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting."))),
            }
        }
    } else {
        p.reg = true;
        p.stat = true;
        p.sel = true;
        p.mpp = true;
    }
    ser(&p)
}

/// `clean_sequence`.
fn exec_seqclean(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqCleanParams = de(v)?;
    let mut seq = load_sequence(e, &p.seq)?;
    let mut messages = Vec::new();
    let layers = seq.nb_layers.max(0) as usize;
    if p.reg {
        for (l, r) in seq.regparam.iter_mut().enumerate().take(layers) {
            if r.is_some() {
                *r = None;
                messages.push(format!("Registration data cleared for layer {l}"));
            }
        }
        // clean_sequence (1.5): -reg also forgets the external reference (`-extref=`).
        if seq.ext_ref_path.is_some() {
            seq.ext_ref_path = None;
            messages.push("External reference path cleared".into());
            seq.ext_ref = false;
            seq.ext_ref_rx = 0;
            seq.ext_ref_ry = 0;
        }
    }
    if p.stat {
        for l in 0..layers {
            if let Some(v) = seq.stats.get_mut(l) {
                v.iter_mut().for_each(|s| *s = None);
            }
            messages.push(format!("Statistics data cleared for layer {l}"));
        }
    }
    if p.sel {
        for ip in &mut seq.imgparam {
            ip.incl = true;
        }
        seq.reference_image = -1;
        seq.selnum = seq.imgparam.iter().filter(|ip| ip.incl).count() as i32;
    }
    if p.mpp {
        // clean_sequence: g_unlink("<seqname>.mpp") next to the sequence (seq->dir in AstroT).
        let base = std::path::Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let mpp_path = e.resolve(&seq.dir.join(format!("{base}.mpp")).to_string_lossy());
        if let Ok(ap) = std::path::absolute(&mpp_path) {
            let _ = ap;
        }
        if mpp_path.is_file() {
            match std::fs::remove_file(&mpp_path) {
                Ok(()) => messages.push("MPP registration data (sidecar) cleared".into()),
                Err(_) => { /* the unlink failure path is a debug message only */ }
            }
        }
    }
    seq.write()?;
    Ok(Outcome { messages, data: Some(json!({ "reg": p.reg, "stat": p.stat, "sel": p.sel, "mpp": p.mpp })) })
}

// ------------------------------------------------------------------------- registry

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, usage, summary, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Engine],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "seqheader",
            "seqheader sequencename keyword [keyword2 ...] [-sel] [-out=file.csv]",
            "Print (or write to a CSV file) FITS keyword values of every frame",
            parse_seqheader,
            exec_seqheader,
        ),
        s(
            "sequpdate_key",
            "sequpdate_key sequencename key value [keycomment] | -delete key | -modify key newkey | -comment text",
            "Set, delete, rename a FITS keyword (or add a comment) in every selected frame",
            parse_sequpdate_key,
            exec_sequpdate_key,
        ),
        s(
            "seqclean",
            "seqclean sequencename [-reg] [-stat] [-sel] [-mpp]",
            "Clear registration data, statistics and/or the selection of a sequence",
            parse_seqclean,
            exec_seqclean,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn rec(s: &str) -> String {
        format!("{s:<80}")
    }

    /// 1.5 `clean_sequence`: `-mpp` removes the PSS sidecar; `-reg` also forgets the
    /// external reference (`ext_ref*` fields and the E line in the rewritten `.seq`).
    #[test]
    fn seqclean_mpp_and_reg_clear_extref_and_sidecar() {
        let dir = std::env::temp_dir().join(format!("astrot_seqclean_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for k in 1..=2 {
            let img = astrot_core::Image::new(8, 8, 1).unwrap();
            astrot_fits::write_image(dir.join(format!("s_{k:05}.fit")), &img, astrot_core::SampleFormat::U16).unwrap();
        }
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.exec_line("link s").unwrap();
        // Sidecar left by REGISTER_MPP (contents irrelevant to seqclean).
        std::fs::write(dir.join("s_.mpp"), b"mpp sidecar placeholder").unwrap();
        // Forge an external reference on the sequence (as `register -extref=` would).
        let mut seq = astrot_seq::Sequence::read(dir.join("s_.seq")).unwrap();
        seq.ext_ref = true;
        seq.ext_ref_path = Some("/tmp/ref frame.fit".into());
        seq.ext_ref_rx = 99;
        seq.ext_ref_ry = 88;
        seq.write().unwrap();

        e.exec_line("seqclean s_ -mpp -reg").unwrap();
        assert!(!dir.join("s_.mpp").exists(), "the .mpp sidecar must be removed");
        let cleaned = astrot_seq::Sequence::read(dir.join("s_.seq")).unwrap();
        assert!(!cleaned.ext_ref && cleaned.ext_ref_path.is_none());
        assert_eq!((cleaned.ext_ref_rx, cleaned.ext_ref_ry), (0, 0));
        assert!(cleaned.regparam.iter().all(|r| r.is_none()));
        let text = std::fs::read_to_string(dir.join("s_.seq")).unwrap();
        assert!(!text.lines().any(|l| l.starts_with("E ")), "E line must be gone:\n{text}");

        // Default invocation (no flags) clears everything including the sidecar.
        std::fs::write(dir.join("s_.mpp"), b"again").unwrap();
        e.exec_line("seqclean s_").unwrap();
        assert!(!dir.join("s_.mpp").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn values_follow_cfitsio_and_plan_quirks() {
        let r = vec![
            rec("SIMPLE  =                    T / conforms"),
            rec("EXPTIME =                 30.0 / exposure"),
            rec("FILTER  = 'L       '           / filter"),
            rec("OBJECT  = 'it''s'"),
        ];
        assert_eq!(header_values(&r, &["exptime".into(), "FILTER".into()]), "30.0,'L       '");
        assert_eq!(header_values(&r, &["MISSING".into(), "EXPTIME".into()]), ",30.0");
        assert_eq!(header_values(&r, &["OBJECT".into()]), "'it''s'");
    }

    #[test]
    fn record_search_wraps_like_ffgcrd() {
        let r = vec![rec("A       = 1"), rec("B       = 2"), rec("A       = 3")];
        let mut next = 0;
        assert_eq!(find_record(&r, "B", &mut next).map(astrot_fits::record_value_string).as_deref(), Some("2"));
        assert_eq!(find_record(&r, "A", &mut next).map(astrot_fits::record_value_string).as_deref(), Some("3"));
        assert_eq!(find_record(&r, "A", &mut next).map(astrot_fits::record_value_string).as_deref(), Some("1"));
    }
}
