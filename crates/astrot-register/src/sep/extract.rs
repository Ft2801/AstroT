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
// This file is derived from SEP (https://github.com/sep-developers/sep),
// extract.c, lutz.c, deblend.c, analyse.c and convolve.c, Copyright 1993-2011
// Emmanuel Bertin (IAP/CNRS/UPMC) and 2014 the SEP developers, licensed under
// LGPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! `sep.extract`: the source detection of SEP 1.4.1 (Lutz's 8-connected extraction of the
//! filtered image, multi-threshold deblending, cleaning and the moment analysis), with the
//! arithmetic of the C source kept expression by expression.
//!
//! The pixel lists are linked lists over a vector of records, as in the C source (where they
//! are byte offsets into a buffer of records): the order the pixels are chained in decides the
//! sums, so it is kept exactly.

use super::background::fqmedian;
use std::cell::Cell;

const FBIG: f32 = 1e30;
const PI: f64 = std::f64::consts::PI;
const UNKNOWN: i64 = -1;
const CLEAN_ZONE: f64 = 10.0;
const MAXDEBAREA: i64 = 3;
const MAXPICSIZE: i64 = 1_048_576;
const NBRANCH: i64 = 16;
const NSONMAX: i64 = 1024;
const NOBJ: usize = 256;
/// `RAND_MAX` of the Microsoft C runtime the Windows build of the reference links.
const RAND_MAX: f32 = 32767.0;

/// The object flags.
pub const OBJ_MERGED: i16 = 0x0001;
pub const OBJ_TRUNC: i16 = 0x0002;
pub const OBJ_SINGU: i16 = 0x0008;

thread_local! {
    /// `rand()` state of the C runtime: SEP calls `rand_r(&randseed)`, which `sepcore.h` maps to
    /// `rand()` under MSVC, a per-thread generator seeded with 1 that no call resets.
    static RAND_STATE: Cell<u32> = const { Cell::new(1) };
    /// The numbers taken from the sequence, for [`separate`].
    static RAND_TAKEN: Cell<u32> = const { Cell::new(0) };
}

/// The state of MSVC `rand()` after one more call.
const fn next_rand(state: u32) -> u32 {
    state.wrapping_mul(214_013).wrapping_add(2_531_011)
}

/// MSVC `rand()`: `state = state * 214013 + 2531011`, the bits 16..30 of the state.
fn msvc_rand() -> i32 {
    let v = next_rand(RAND_STATE.get());
    RAND_STATE.set(v);
    RAND_TAKEN.set(RAND_TAKEN.get().wrapping_add(1));
    ((v >> 16) & 0x7fff) as i32
}

/// Resets the per-thread `rand()` state, as a new thread of the reference would start.
pub fn reset_rand() {
    RAND_STATE.with(|s| s.set(1));
}

/// The noise of an image: none, or a constant standard deviation or variance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Noise {
    None,
    StdDev(f64),
    Var(f64),
}

/// The settings of `sep.extract`.
#[derive(Clone, Debug)]
pub struct ExtractOptions {
    pub minarea: i64,
    /// The filter kernel (row-major), `None` for no filtering.
    pub kernel: Option<(Vec<f32>, usize, usize)>,
    pub matched: bool,
    pub deblend_nthresh: i64,
    pub deblend_cont: f64,
    pub clean: bool,
    pub clean_param: f64,
    pub gain: f64,
    pub pixstack: usize,
}

impl Default for ExtractOptions {
    fn default() -> Self {
        Self {
            minarea: 5,
            kernel: Some((vec![1.0, 2.0, 1.0, 2.0, 4.0, 2.0, 1.0, 2.0, 1.0], 3, 3)),
            matched: true,
            deblend_nthresh: 32,
            deblend_cont: 0.005,
            clean: true,
            clean_param: 1.0,
            gain: 0.0,
            pixstack: 300_000,
        }
    }
}

/// One detected object (a row of the structured array `sep.extract` returns).
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub thresh: f32,
    pub npix: i64,
    pub tnpix: i64,
    pub xmin: i64,
    pub xmax: i64,
    pub ymin: i64,
    pub ymax: i64,
    pub x: f64,
    pub y: f64,
    pub x2: f64,
    pub y2: f64,
    pub xy: f64,
    pub errx2: f64,
    pub erry2: f64,
    pub errxy: f64,
    pub a: f32,
    pub b: f32,
    pub theta: f32,
    pub cxx: f32,
    pub cyy: f32,
    pub cxy: f32,
    pub cflux: f32,
    pub flux: f32,
    pub cpeak: f32,
    pub peak: f32,
    pub xcpeak: i64,
    pub ycpeak: i64,
    pub xpeak: i64,
    pub ypeak: i64,
    pub flag: i16,
    /// Linear indices `x + w * y` of the member pixels.
    pub pix: Vec<i64>,
}

/// Why an extraction stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtractError {
    PixstackFull(usize),
    DeblendOverflow,
}

impl std::fmt::Display for ExtractError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PixstackFull(n) => write!(
                f,
                "The limit of {n} active object pixels over the detection threshold was reached. Check that the image is background subtracted and the detection threshold is not too low."
            ),
            Self::DeblendOverflow => write!(f, "limit of sub-objects reached while deblending"),
        }
    }
}

// ------------------------------------------------------------------------------------- lists

#[derive(Clone, Copy, Default, Debug)]
struct Pix {
    next: i64,
    x: i64,
    y: i64,
    value: f32,
    cdvalue: f32,
    var: f32,
    thresh: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Complete,
    Incomplete,
    NonObject,
    Object,
}

#[derive(Clone, Copy, Debug, Default)]
struct Info {
    pixnb: i64,
    firstpix: i64,
    lastpix: i64,
    flag: i16,
}

const INITINFO: Info = Info { pixnb: 0, firstpix: -1, lastpix: -1, flag: 0 };

#[derive(Clone, Copy, Debug, Default)]
struct Obj {
    thresh: f32,
    mthresh: f32,
    fdnpix: i64,
    dnpix: i64,
    xpeak: i64,
    ypeak: i64,
    xcpeak: i64,
    ycpeak: i64,
    mx: f64,
    my: f64,
    xmin: i64,
    xmax: i64,
    ymin: i64,
    ymax: i64,
    mx2: f64,
    my2: f64,
    mxy: f64,
    a: f32,
    b: f32,
    theta: f32,
    abcor: f32,
    cxx: f32,
    cyy: f32,
    cxy: f32,
    errx2: f64,
    erry2: f64,
    errxy: f64,
    fdflux: f32,
    dflux: f32,
    fdpeak: f32,
    dpeak: f32,
    flag: i16,
    firstpix: i64,
    lastpix: i64,
}

#[derive(Clone, Debug, Default)]
struct ObjList {
    obj: Vec<Obj>,
    npix: i64,
    plist: Vec<Pix>,
    thresh: f32,
}

/// Which optional fields the records carry (`plistinit`).
#[derive(Clone, Copy)]
struct Fields {
    var: bool,
    thresh: bool,
}

/// `update`: merges the pixels of the second info into the first.
fn update(i1: &mut Info, i2: &Info, plist: &mut [Pix]) {
    i1.pixnb += i2.pixnb;
    i1.flag |= i2.flag;
    if i1.firstpix == -1 {
        i1.firstpix = i2.firstpix;
        i1.lastpix = i2.lastpix;
    } else if i2.lastpix != -1 {
        plist[i1.lastpix as usize].next = i2.firstpix;
        i1.lastpix = i2.lastpix;
    }
}

/// Walks a chain of records from `first`.
fn chain(plist: &[Pix], first: i64) -> impl Iterator<Item = &Pix> {
    let mut i = first;
    std::iter::from_fn(move || {
        if i < 0 {
            return None;
        }
        let p = &plist[i as usize];
        i = p.next;
        Some(p)
    })
}

/// `addobjdeep`: object `n` of `l1`, with a copy of its pixels, appended to `l2`.
fn addobjdeep(n: usize, l1: &ObjList, l2: &mut ObjList) {
    let fp = l2.npix;
    let src = l1.obj[n];
    let npx = src.fdnpix;
    l2.npix += npx;
    l2.plist.resize((fp + npx).max(0) as usize, Pix::default());
    let mut j = fp;
    for p in chain(&l1.plist, src.firstpix) {
        let mut q = *p;
        q.next = j + 1;
        if (j as usize) < l2.plist.len() {
            l2.plist[j as usize] = q;
        } else {
            l2.plist.push(q);
        }
        j += 1;
    }
    if j > fp {
        l2.plist[(j - 1) as usize].next = -1;
    }
    let mut o = src;
    o.firstpix = fp;
    o.lastpix = j - 1;
    l2.obj.push(o);
}

// ------------------------------------------------------------------------------------ analyse

/// `preanalyse`: peaks, flux of the filtered image and bounds.
fn preanalyse(no: usize, list: &mut ObjList) {
    let (mut fdnpix, mut rv) = (0i64, 0.0f64);
    let (mut peak, mut cpeak) = (-FBIG, -FBIG);
    let (mut xmin, mut ymin, mut xmax, mut ymax) = (2 * MAXPICSIZE, 2 * MAXPICSIZE, 0i64, 0i64);
    let (mut xpeak, mut ypeak, mut xcpeak, mut ycpeak) = (0i64, 0i64, 0i64, 0i64);
    for p in chain(&list.plist, list.obj[no].firstpix) {
        let (x, y, val, cval) = (p.x, p.y, p.value, p.cdvalue);
        if peak < val {
            peak = val;
            xpeak = x;
            ypeak = y;
        }
        if cpeak < cval {
            cpeak = cval;
            xcpeak = x;
            ycpeak = y;
        }
        rv += f64::from(cval);
        xmin = xmin.min(x);
        xmax = xmax.max(x);
        ymin = ymin.min(y);
        ymax = ymax.max(y);
        fdnpix += 1;
    }
    let o = &mut list.obj[no];
    o.fdnpix = fdnpix;
    o.fdflux = rv as f32;
    o.fdpeak = cpeak;
    o.dpeak = peak;
    o.xpeak = xpeak;
    o.ypeak = ypeak;
    o.xcpeak = xcpeak;
    o.ycpeak = ycpeak;
    o.xmin = xmin;
    o.xmax = xmax;
    o.ymin = ymin;
    o.ymax = ymax;
}

/// `analyse`: moments, shape, errors and the isophotal correction of an object.
fn analyse(no: usize, list: &mut ObjList, robust: bool, gain: f64, fields: Fields) {
    preanalyse(no, list);
    let obj = list.obj[no];
    let (mut dnpix, mut area2) = (0i64, 0i64);
    let (mut mx, mut my, mut tv, mut mx2, mut my2, mut mxy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut cvarsum, mut errx2, mut erry2, mut errxy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let thresh = f64::from(obj.thresh);
    let peak = obj.dpeak;
    let rv = f64::from(obj.fdflux);
    let rv2 = rv * rv;
    let thresh2 = (thresh + f64::from(peak)) / 2.0;
    let (xmin, ymin) = (obj.xmin, obj.ymin);
    for p in chain(&list.plist, obj.firstpix) {
        let (x, y) = (p.x - xmin, p.y - ymin);
        let cval = p.cdvalue;
        let val = p.value;
        tv += f64::from(val);
        if f64::from(val) > thresh {
            dnpix += 1;
        }
        if f64::from(val) > thresh2 {
            area2 += 1;
        }
        // `cval * x`: the integer is converted to float, the product is a float.
        let (xf, yf) = (x as f32, y as f32);
        mx += f64::from(cval * xf);
        my += f64::from(cval * yf);
        mx2 += f64::from(cval * xf * xf);
        my2 += f64::from(cval * yf * yf);
        mxy += f64::from(cval * xf * yf);
    }
    let mut xm = mx / rv;
    let mut ym = my / rv;
    let (mut xm2, mut ym2, xym);
    if robust && (obj.flag & OBJ_MERGED) != 0 {
        let xn = obj.mx - xmin as f64;
        let yn = obj.my - ymin as f64;
        xm2 = mx2 / rv + xn * xn - 2.0 * xm * xn;
        ym2 = my2 / rv + yn * yn - 2.0 * ym * yn;
        xym = mxy / rv + xn * yn - xm * yn - xn * ym;
        xm = xn;
        ym = yn;
    } else {
        xm2 = mx2 / rv - xm * xm;
        ym2 = my2 / rv - ym * ym;
        xym = mxy / rv - xm * ym;
    }
    for p in chain(&list.plist, obj.firstpix) {
        let (x, y) = ((p.x - xmin) as f64, (p.y - ymin) as f64);
        let mut cvar = if fields.var { f64::from(p.var) } else { 0.0 };
        if gain > 0.0 {
            let cval = p.cdvalue;
            if cval > 0.0 {
                cvar += f64::from(cval) / gain;
            }
        }
        cvarsum += cvar;
        errx2 += cvar * (x - xm) * (x - xm);
        erry2 += cvar * (y - ym) * (y - ym);
        errxy += cvar * (x - xm) * (y - ym);
    }
    errx2 /= rv2;
    erry2 /= rv2;
    errxy /= rv2;
    let mut flag = obj.flag;
    let mut temp2 = xm2 * ym2 - xym * xym;
    if temp2 < 0.00694 {
        xm2 += 0.0833333;
        ym2 += 0.0833333;
        temp2 = xm2 * ym2 - xym * xym;
        flag |= OBJ_SINGU;
        cvarsum *= 0.08333 / rv2;
        if errx2 * erry2 - errxy * errxy < cvarsum * cvarsum {
            errx2 += cvarsum;
            erry2 += cvarsum;
        }
    }
    let mut temp = xm2 - ym2;
    let theta = if temp.abs() > 0.0 { (2.0 * xym).atan2(temp) / 2.0 } else { PI / 4.0 };
    temp = (0.25 * temp * temp + xym * xym).sqrt();
    let mut pmx2 = 0.5 * (xm2 + ym2);
    let mut pmy2 = pmx2;
    pmx2 += temp;
    pmy2 -= temp;
    let o = &mut list.obj[no];
    o.flag = flag;
    o.dnpix = dnpix as i32 as i64;
    o.dflux = tv as f32;
    o.mx = xm + xmin as f64;
    o.my = ym + ymin as f64;
    o.mx2 = xm2;
    o.errx2 = errx2;
    o.my2 = ym2;
    o.erry2 = erry2;
    o.mxy = xym;
    o.errxy = errxy;
    o.a = pmx2.sqrt() as f32;
    o.b = pmy2.sqrt() as f32;
    o.theta = theta as f32;
    o.cxx = (ym2 / temp2) as f32;
    o.cyy = (xm2 / temp2) as f32;
    o.cxy = (-2.0 * xym / temp2) as f32;
    let darea = area2 as f64 - dnpix as f64;
    let t1t2 = thresh / thresh2;
    if t1t2 > 0.0 {
        let num = if darea < 0.0 { darea } else { -1.0 };
        let lg = (if t1t2 < 1.0 { t1t2 } else { 0.99 }).ln();
        o.abcor = (num / (2.0 * PI * lg * f64::from(o.a) * f64::from(o.b))) as f32;
        if f64::from(o.abcor) > 1.0 {
            o.abcor = 1.0;
        }
    } else {
        o.abcor = 1.0;
    }
}

/// `analysemthresh`: the `minarea`-th brightest pixel above the threshold, for cleaning.
fn analysemthresh(no: usize, list: &mut ObjList, minarea: i64, thresh: f32, fields: Fields) {
    let obj = list.obj[no];
    if obj.fdnpix < minarea {
        list.obj[no].mthresh = 0.0;
        return;
    }
    let ma = minarea as usize;
    let mut heap = vec![0.0f32; ma];
    let mut filled = 0usize;
    let mut h = minarea;
    for p in chain(&list.plist, obj.firstpix) {
        let tpix = p.cdvalue - if fields.thresh { p.thresh } else { thresh };
        if h > 0 {
            heap[filled] = tpix;
            filled += 1;
        } else if h != 0 {
            if tpix > heap[0] {
                heap[0] = tpix;
                let mut j = 0usize;
                loop {
                    let mut k = (j + 1) << 1;
                    if k > ma {
                        break;
                    }
                    if k != ma && heap[k - 1] > heap[k] {
                        k += 1;
                    }
                    if heap[j] <= heap[k - 1] {
                        break;
                    }
                    heap.swap(j, k - 1);
                    j = k;
                }
            }
        } else {
            fqmedian(&mut heap);
        }
        h -= 1;
    }
    list.obj[no].mthresh = heap[0];
}

// --------------------------------------------------------------------------------------- lutz

struct LutzBuffers {
    info: Vec<Info>,
    store: Vec<Info>,
    marker: Vec<u8>,
    psstack: Vec<Status>,
    start: Vec<i64>,
    end: Vec<i64>,
    xmax: i64,
    ymax: i64,
}

impl LutzBuffers {
    fn new(w: i64, h: i64) -> Self {
        let n = (w + 1) as usize;
        Self {
            info: vec![Info::default(); n],
            store: vec![Info::default(); n],
            marker: vec![0; n],
            psstack: vec![Status::Complete; n],
            start: vec![0; n],
            end: vec![0; n],
            xmax: w - 1,
            ymax: h - 1,
        }
    }
}

/// `lutz`: the 8-connected parts of `parent` above the threshold of `out`, built from the
/// pixels of `plistin` through the index submap.
#[allow(clippy::too_many_arguments)]
fn lutz(
    plistin: &[Pix],
    submap: &[i64],
    subx: i64,
    suby: i64,
    subw: i64,
    parent: &Obj,
    out: &mut ObjList,
    minarea: i64,
    b: &mut LutzBuffers,
) {
    let deb_maxarea = minarea.min(MAXDEBAREA);
    let (stx, sty) = (parent.xmin, parent.ymin);
    let (mut enx, mut eny) = (parent.xmax, parent.ymax);
    let thresh = out.thresh;
    let mut cn = 0i64;
    let mut iscan = ((sty - suby) * subw + (stx - subx)) as usize;
    enx += 1;
    let step = subw - (enx - stx);
    eny += 1;
    out.obj = Vec::with_capacity(NOBJ);
    out.plist = Vec::with_capacity(((eny - sty) * (enx - stx)).max(0) as usize);
    for xl in stx..=enx {
        b.marker[xl as usize] = 0;
    }
    let (mut co, mut pstop) = (0usize, 0usize);
    let mut cur = Info { pixnb: 1, firstpix: 0, lastpix: 0, flag: 0 };
    let mut use_discan = false;
    for yl in sty..=eny {
        let mut ps = Status::Complete;
        let mut cs = Status::NonObject;
        let trunflag = if yl == 0 || yl == b.ymax { OBJ_TRUNC } else { 0 };
        if yl == eny {
            use_discan = true;
        }
        for xl in stx..=enx {
            let newmarker = b.marker[xl as usize];
            b.marker[xl as usize] = 0;
            let inew = if xl != enx {
                let v = if use_discan { -1 } else { submap[iscan] };
                iscan += 1;
                v
            } else {
                -1
            };
            let luflag = if inew < 0 {
                false
            } else {
                cur.flag = trunflag;
                plistin[inew as usize].cdvalue > thresh
            };
            if luflag {
                if xl == 0 || xl == b.xmax {
                    cur.flag |= OBJ_TRUNC;
                }
                let mut p = plistin[inew as usize];
                p.next = -1;
                out.plist.push(p);
                cur.firstpix = cn;
                cur.lastpix = cn;
                cn += 1;
                if cs != Status::Object {
                    cs = Status::Object;
                    if ps == Status::Object {
                        if b.start[co] == UNKNOWN {
                            b.marker[xl as usize] = b'S';
                            b.start[co] = xl;
                        } else {
                            b.marker[xl as usize] = b's';
                        }
                    } else {
                        b.psstack[pstop] = ps;
                        pstop += 1;
                        b.marker[xl as usize] = b'S';
                        co += 1;
                        b.start[co] = xl;
                        ps = Status::Complete;
                        b.info[co] = INITINFO;
                    }
                }
            }
            if newmarker != 0 {
                match newmarker {
                    b'S' => {
                        b.psstack[pstop] = ps;
                        pstop += 1;
                        if cs == Status::NonObject {
                            b.psstack[pstop] = Status::Complete;
                            pstop += 1;
                            co += 1;
                            b.info[co] = b.store[xl as usize];
                            b.start[co] = UNKNOWN;
                        } else {
                            let s = b.store[xl as usize];
                            update(&mut b.info[co], &s, &mut out.plist);
                        }
                        ps = Status::Object;
                    }
                    b's' => {
                        if cs == Status::Object && ps == Status::Complete {
                            pstop -= 1;
                            let xl2 = b.start[co];
                            let i2 = b.info[co];
                            update(&mut b.info[co - 1], &i2, &mut out.plist);
                            co -= 1;
                            if b.start[co] == UNKNOWN {
                                b.start[co] = xl2;
                            } else {
                                b.marker[xl2 as usize] = b's';
                            }
                        }
                        ps = Status::Object;
                    }
                    b'f' => ps = Status::Incomplete,
                    b'F' => {
                        pstop -= 1;
                        ps = b.psstack[pstop];
                        if cs == Status::NonObject && ps == Status::Complete {
                            if b.start[co] == UNKNOWN {
                                if b.info[co].pixnb >= deb_maxarea {
                                    let info = b.info[co];
                                    out.obj.push(Obj { firstpix: info.firstpix, lastpix: info.lastpix, flag: info.flag, ..Obj::default() });
                                    out.npix += info.pixnb;
                                    let n = out.obj.len() - 1;
                                    preanalyse(n, out);
                                }
                            } else {
                                b.marker[b.end[co] as usize] = b'F';
                                b.store[b.start[co] as usize] = b.info[co];
                            }
                            co -= 1;
                            pstop -= 1;
                            ps = b.psstack[pstop];
                        }
                    }
                    _ => {}
                }
            }
            if luflag {
                update(&mut b.info[co], &cur, &mut out.plist);
            } else if cs == Status::Object {
                cs = Status::NonObject;
                if ps != Status::Complete {
                    b.marker[xl as usize] = b'f';
                    b.end[co] = xl;
                } else {
                    pstop -= 1;
                    ps = b.psstack[pstop];
                    b.marker[xl as usize] = b'F';
                    b.store[b.start[co] as usize] = b.info[co];
                    co -= 1;
                }
            }
        }
        if !use_discan {
            iscan = (iscan as i64 + step) as usize;
        }
    }
}

// ------------------------------------------------------------------------------------ deblend

/// `belong`: whether the first pixel of `core` is a pixel of `shell`.
fn belong(core: &Obj, cpl: &[Pix], shell: &Obj, spl: &[Pix]) -> bool {
    let c = &cpl[core.firstpix as usize];
    chain(spl, shell.firstpix).any(|p| p.x == c.x && p.y == c.y)
}

/// `gatherup`: the faint pixels left by the deblending given to their likeliest parent.
fn gatherup(inl: &mut ObjList, out: &mut ObjList, fields: Fields) {
    out.thresh = inl.thresh;
    let nobj = inl.obj.len();
    let mut amp = vec![0.0f32; nobj];
    let mut p = vec![0.0f32; nobj];
    let mut n = vec![0usize; nobj];
    for i in 1..nobj {
        analyse(i, inl, false, 0.0, fields);
    }
    p[0] = 0.0;
    let o0 = inl.obj[0];
    let xs = o0.xmin;
    let ys = o0.ymin;
    let bmwidth = o0.xmax - xs + 1;
    let npix = bmwidth * (o0.ymax - ys + 1);
    let mut bmp = vec![0u8; npix.max(0) as usize];
    for i in 1..nobj {
        inl.obj[i].thresh = inl.thresh;
        for px in chain(&inl.plist, inl.obj[i].firstpix) {
            bmp[((px.x - xs) + (px.y - ys) * bmwidth) as usize] = 1;
        }
        addobjdeep(i, inl, out);
        n[i] = out.obj.len() - 1;
        let t = inl.obj[i];
        let dist = (t.fdnpix as f64 / (2.0 * PI * f64::from(t.abcor) * f64::from(t.a) * f64::from(t.b))) as f32;
        amp[i] = if f64::from(dist) < 70.0 { t.thresh * dist.exp() } else { (4.0 * f64::from(t.fdpeak)) as f32 };
        if f64::from(amp[i]) > 4.0 * f64::from(t.fdpeak) {
            amp[i] = (4.0 * f64::from(t.fdpeak)) as f32;
        }
    }
    let mut k = out.npix;
    out.plist.resize((out.npix + npix).max(0) as usize, Pix::default());
    let mut iclst = 0usize;
    let mut idx = o0.firstpix;
    while idx >= 0 {
        let px = inl.plist[idx as usize];
        idx = px.next;
        let (x, y) = (px.x, px.y);
        if bmp[((x - xs) + (y - ys) * bmwidth) as usize] != 0 {
            continue;
        }
        let l = k;
        k += 1;
        let mut q = px;
        q.next = -1;
        out.plist[l as usize] = q;
        let mut distmin = 1e31f32;
        for i in 1..nobj {
            let t = &inl.obj[i];
            let dx = (x as f64 - t.mx) as f32;
            let dy = (y as f64 - t.my) as f32;
            let dist = ((0.5 * f64::from(t.cxx * dx * dx + t.cyy * dy * dy + t.cxy * dx * dy)) / f64::from(t.abcor)) as f32;
            let add = if f64::from(dist) < 70.0 { f64::from(amp[i] * (-dist).exp()) } else { 0.0 };
            p[i] = (f64::from(p[i - 1]) + add) as f32;
            if dist < distmin {
                distmin = dist;
                iclst = i;
            }
        }
        let mut i;
        if f64::from(p[nobj - 1]) > 1.0e-31 {
            let drand = p[nobj - 1] * msvc_rand() as f32 / RAND_MAX;
            i = 1;
            while i < nobj && p[i] < drand {
                i += 1;
            }
            if i == nobj {
                i = iclst;
            }
        } else {
            i = iclst;
        }
        let o = &mut out.obj[n[i]];
        out.plist[o.lastpix as usize].next = l;
        o.lastpix = l;
    }
    out.npix = k;
    out.plist.truncate(k.max(0) as usize);
}

/// The buffers `allocdeblend` keeps between objects.
struct DeblendCtx {
    son: Vec<i16>,
    ok: Vec<i16>,
    nbm: i64,
    lutz: LutzBuffers,
}

impl DeblendCtx {
    fn new((w, h): (i64, i64), opt: &ExtractOptions) -> Self {
        Self {
            son: vec![0; (opt.deblend_nthresh * NSONMAX * NBRANCH) as usize],
            ok: vec![0; (opt.deblend_nthresh * NSONMAX) as usize],
            nbm: NBRANCH,
            lutz: LutzBuffers::new(w, h),
        }
    }
}

/// `deblend`: the object split over `nthresh` exponentially spaced thresholds.
fn deblend(
    inl: &ObjList,
    out: &mut ObjList,
    xn: i64,
    mincont: f64,
    minarea: i64,
    ctx: &mut DeblendCtx,
    fields: Fields,
) -> Result<(), ExtractError> {
    let mut objlist: Vec<ObjList> = vec![ObjList::default(); xn as usize];
    let mut deb = ObjList::default();
    let mut deb2 = ObjList::default();
    // `createsubmap`
    let o = inl.obj[0];
    let (subx, suby) = (o.xmin, o.ymin);
    let subw = o.xmax - subx + 1;
    let subh = o.ymax - suby + 1;
    let mut submap = vec![-1i64; (subw * subh).max(0) as usize];
    let mut i = o.firstpix;
    while i != -1 {
        let p = &inl.plist[i as usize];
        submap[((p.x - subx) + (p.y - suby) * subw) as usize] = i;
        i = p.next;
    }
    let idx = |k: i64, i: i64, h: i64| (k + xn * (i + NSONMAX * h)) as usize;
    for l in 0..inl.obj.len() {
        let thresh0 = f64::from(inl.obj[l].thresh);
        out.thresh = thresh0 as f32;
        deb2.thresh = thresh0 as f32;
        addobjdeep(l, inl, &mut objlist[0]);
        addobjdeep(l, inl, &mut deb2);
        let value0 = f64::from(objlist[0].obj[0].fdflux) * mincont;
        ctx.ok[0] = 1;
        for k in 1..xn {
            let thresh = f64::from(inl.obj[l].fdpeak);
            deb.thresh = if thresh > 0.0 {
                (thresh0 * astrot_stats::platform::pow(thresh / thresh0, k as f64 / xn as f64)) as f32
            } else {
                thresh0 as f32
            };
            if objlist[(k - 1) as usize].obj.len() as i64 >= NSONMAX {
                return Err(ExtractError::DeblendOverflow);
            }
            for i in 0..objlist[(k - 1) as usize].obj.len() {
                let parent = objlist[(k - 1) as usize].obj[i];
                lutz(&inl.plist, &submap, subx, suby, subw, &parent, &mut deb, minarea, &mut ctx.lutz);
                let mut h = 0i64;
                for j in 0..deb.obj.len() {
                    let shell = objlist[(k - 1) as usize].obj[i];
                    if belong(&deb.obj[j], &deb.plist, &shell, &objlist[(k - 1) as usize].plist) {
                        deb.obj[j].thresh = deb.thresh;
                        addobjdeep(j, &deb, &mut objlist[k as usize]);
                        let m = objlist[k as usize].obj.len() as i64 - 1;
                        if m >= NSONMAX {
                            return Err(ExtractError::DeblendOverflow);
                        }
                        if h >= ctx.nbm - 1 {
                            ctx.nbm += 16;
                            ctx.son.resize((xn * NSONMAX * ctx.nbm) as usize, 0);
                        }
                        let s = idx(k - 1, i as i64, h);
                        ctx.son[s] = m as i16;
                        h += 1;
                        ctx.ok[(k + xn * m) as usize] = 1;
                    }
                }
                let s = idx(k - 1, i as i64, h);
                ctx.son[s] = -1;
            }
        }
        let mut k = xn - 2;
        while k >= 0 {
            for i in 0..objlist[k as usize].obj.len() {
                let mut m = 0;
                let mut h = 0i64;
                loop {
                    let j = i64::from(ctx.son[idx(k, i as i64, h)]);
                    if j == -1 {
                        break;
                    }
                    let oj = objlist[(k + 1) as usize].obj[j as usize];
                    if f64::from(oj.fdflux - oj.thresh * oj.fdnpix as f32) > value0 {
                        m += 1;
                    }
                    let a = (k + xn * i as i64) as usize;
                    ctx.ok[a] &= ctx.ok[(k + 1 + xn * j) as usize];
                    h += 1;
                }
                if m > 1 {
                    let mut h = 0i64;
                    loop {
                        let j = i64::from(ctx.son[idx(k, i as i64, h)]);
                        if j == -1 {
                            break;
                        }
                        let oj = objlist[(k + 1) as usize].obj[j as usize];
                        if ctx.ok[(k + 1 + xn * j) as usize] != 0 && f64::from(oj.fdflux - oj.thresh * oj.fdnpix as f32) > value0 {
                            objlist[(k + 1) as usize].obj[j as usize].flag |= OBJ_MERGED;
                            let src = std::mem::take(&mut objlist[(k + 1) as usize]);
                            addobjdeep(j as usize, &src, &mut deb2);
                            objlist[(k + 1) as usize] = src;
                        }
                        h += 1;
                    }
                    ctx.ok[(k + xn * i as i64) as usize] = 0;
                }
            }
            k -= 1;
        }
        if ctx.ok[0] != 0 {
            addobjdeep(0, &deb2, out);
        } else {
            gatherup(&mut deb2, out, fields);
        }
    }
    Ok(())
}

// --------------------------------------------------------------------------------- filtering

/// `convolve`: line `y` of the image filtered with the normalised kernel.
fn convolve(data: &[f32], (dw, dh): (i64, i64), y: i64, conv: &[f32], (convw, convh0): (i64, i64), out: &mut [f32]) {
    let convw2 = convw / 2;
    let mut y0 = y - convh0 / 2;
    let mut convh = convh0;
    let mut coff = 0usize;
    if y0 + convh > dh {
        convh = dh - y0;
    }
    if y0 < 0 {
        convh += y0;
        coff = (convw * (-y0)) as usize;
        y0 = 0;
    }
    out.fill(0.0);
    for i in 0..convw * convh {
        let (cx, cy) = (i % convw, i / convw);
        let line = (dw * (y0 + cy)) as usize;
        let dcx = cx - convw2;
        let c = conv[coff + i as usize];
        let (src, dst, dstend) =
            if dcx >= 0 { (line + dcx as usize, 0usize, (dw - dcx) as usize) } else { (line, (-dcx) as usize, dw as usize) };
        for (o, v) in out[dst..dstend].iter_mut().zip(&data[src..]) {
            *o += c * v;
        }
    }
}

// ------------------------------------------------------------------------------------- clean

/// `clean`: which objects survive the merging of the ones a brighter neighbour explains.
fn clean(list: &ObjList, beta: f64) -> Vec<bool> {
    let n = list.obj.len();
    let mut survives = vec![true; n];
    let pow = astrot_stats::platform::pow;
    for i in 0..n {
        if !survives[i] {
            continue;
        }
        let o1 = &list.obj[i];
        let unitareain = PI * f64::from(o1.a) * f64::from(o1.b);
        let ampin = f64::from(o1.fdflux) / (2.0 * unitareain * f64::from(o1.abcor));
        let alphain = (pow(ampin / f64::from(o1.thresh), 1.0 / beta) - 1.0) * unitareain / o1.fdnpix as f64;
        for j in i + 1..n {
            if !survives[j] {
                continue;
            }
            let o2 = &list.obj[j];
            let dx = (o1.mx - o2.mx) as f32;
            let dy = (o1.my - o2.my) as f32;
            let mut rlim = o1.a + o2.a;
            rlim *= rlim;
            if f64::from(dx * dx + dy * dy) > f64::from(rlim) * CLEAN_ZONE * CLEAN_ZONE {
                continue;
            }
            if o2.fdflux < o1.fdflux {
                let val = 1.0 + alphain * f64::from(o1.cxx * dx * dx + o1.cyy * dy * dy + o1.cxy * dx * dy);
                if val > 1.0 && ((if val < 1e10 { ampin * pow(val, -beta) } else { 0.0 }) as f32) > o2.mthresh {
                    survives[j] = false;
                }
            } else {
                let unitarea = PI * f64::from(o2.a) * f64::from(o2.b);
                let amp = f64::from(o2.fdflux) / (2.0 * unitarea * f64::from(o2.abcor));
                let alpha = (pow(amp / f64::from(o2.thresh), 1.0 / beta) - 1.0) * unitarea / o2.fdnpix as f64;
                let val = 1.0 + alpha * f64::from(o2.cxx * dx * dx + o2.cyy * dy * dy + o2.cxy * dx * dy);
                if val > 1.0 && ((if val < 1e10 { amp * pow(val, -beta) } else { 0.0 }) as f32) > o1.mthresh {
                    survives[i] = false;
                }
            }
        }
    }
    survives
}

// ------------------------------------------------------------------------------------ extract

/// How many of the next samples of a line are neither over the threshold nor marked by the line above:
/// outside an object they change nothing.
fn quiet(line: &[f32], marker: &[u8], thresh: f32) -> usize {
    const LANES: usize = 32;
    crate::parx::simd(|| {
        let busy = |(v, m): (&f32, &u8)| (*v > thresh) | (*m != 0);
        let blocks = line.as_chunks::<LANES>().0.iter().zip(marker.as_chunks::<LANES>().0);
        let still = blocks.take_while(|(v, m)| !v.iter().zip(*m).fold(false, |any, at| any | busy(at))).count() * LANES;
        still + line[still..].iter().zip(&marker[still..]).take_while(|at| !busy(*at)).count()
    })
}

/// `sep_extract` on a float image (row-major, `w` by `h`): `thresh` is absolute without noise
/// and in units of the noise with it, as `sep.extract(data, thresh, err=...)` reads it.
pub fn extract(data: &[f32], w: usize, h: usize, thresh_in: f32, noise: Noise, opt: &ExtractOptions) -> Result<Vec<Source>, ExtractError> {
    let (w, h) = (w as i64, h as i64);
    let mut thresh = thresh_in;
    let (mut pixsig, mut pixvar) = (0.0f32, 0.0f32);
    match noise {
        Noise::None => {}
        Noise::StdDev(s) => {
            pixsig = s as f32;
            pixvar = pixsig * pixsig;
        }
        Noise::Var(v) => {
            pixvar = v as f32;
            pixsig = (f64::from(pixvar)).sqrt() as f32;
        }
    }
    if noise != Noise::None {
        // Relative threshold with constant noise.
        thresh *= pixsig;
    }
    let has_noise = noise != Noise::None;
    let fields = Fields { var: has_noise, thresh: has_noise };
    let stacksize = w + 1;
    let mut info = vec![Info::default(); stacksize as usize];
    let mut store = vec![Info::default(); stacksize as usize];
    let mut marker = vec![0u8; stacksize as usize];
    let dummyscan = vec![-FBIG; stacksize as usize];
    let mut psstack = vec![Status::Complete; stacksize as usize];
    let mut start = vec![0i64; stacksize as usize];
    let mut end = vec![0i64; stacksize as usize];
    let (mut pending, mut waiting) = (Vec::new(), 0usize);
    let conv = opt.kernel.as_ref();
    let mempix = opt.pixstack;
    // The pixel stack of the reference is one chain 0 -> 1 -> ... -> mempix - 1 whose released
    // objects are put back at its head. Its cells are made when the chain first reaches them
    // (`next = index + 1`, -1 for the last), so the same indices come out in the same order
    // without filling the whole stack (twenty million cells for some callers) on every call.
    let mut pixel: Vec<Pix> = Vec::with_capacity(mempix.min(1 << 16));
    let mut free_first = 0i64;
    let free_last = mempix as i64 - 1;
    let mut finalobj = ObjList::default();
    let convnorm: Vec<f32> = match conv {
        Some((k, _, _)) => {
            let mut sum = 0.0f32;
            for v in k {
                sum = (f64::from(sum) + f64::from(v.abs())) as f32;
            }
            k.iter().map(|v| v / sum).collect()
        }
        None => Vec::new(),
    };
    // the filtered lines, a block of them at a time
    let block = (4 * astrot_core::host::cores()).max(64) as i64;
    let mut filtered = vec![0.0f32; if conv.is_some() { (w * block.min(h)) as usize } else { 0 }];
    let columns = w as usize;
    let (mut co, mut pstop) = (0usize, 0usize);
    let mut cur = Info { pixnb: 1, firstpix: 0, lastpix: 0, flag: 0 };
    for yl in 0..=h {
        let mut ps = Status::Complete;
        let mut cs = Status::NonObject;
        let last_line = yl == h;
        if let Some((_, cw, ch)) = conv
            && !last_line
            && yl % block == 0
        {
            let lines = columns * (h - yl).min(block) as usize;
            crate::parx::chunks_exact_mut_enum(&mut filtered[..lines], columns, |i, out| {
                convolve(data, (w, h), yl + i as i64, &convnorm, (*cw as i64, *ch as i64), out);
            });
        }
        let scan = &data[(yl.min(h - 1) * w) as usize..][..columns];
        let cd: &[f32] = if last_line {
            &dummyscan
        } else if conv.is_some() {
            &filtered[(yl % block * w) as usize..][..columns]
        } else {
            scan
        };
        let trunflag = if yl == 0 || yl == h - 1 { OBJ_TRUNC } else { 0 };
        let mut xl = 0i64;
        while xl <= w {
            if cs == Status::NonObject {
                xl += quiet(&cd[xl as usize..columns], &marker[xl as usize..], thresh) as i64;
            }
            let cdnew = if xl == w { -FBIG } else { cd[xl as usize] };
            let newmarker = marker[xl as usize];
            marker[xl as usize] = 0;
            cur.flag = trunflag;
            let luflag = cdnew > thresh;
            if luflag {
                if xl == 0 || xl == w - 1 {
                    cur.flag |= OBJ_TRUNC;
                }
                let cn = free_first;
                if cn >= 0 && cn as usize == pixel.len() && pixel.len() < mempix {
                    let next = if cn + 1 < mempix as i64 { cn + 1 } else { -1 };
                    pixel.push(Pix { next, ..Pix::default() });
                }
                free_first = pixel[cn as usize].next;
                cur.firstpix = cn;
                cur.lastpix = cn;
                pixel[cn as usize] = Pix { next: -1, x: xl, y: yl, value: scan[xl as usize], cdvalue: cdnew, var: pixvar, thresh };
                if free_first == free_last {
                    // an object already found that cannot be separated is the failure to report
                    separate(&mut pending, (w, h), opt, &mut finalobj, fields)?;
                    return Err(ExtractError::PixstackFull(mempix));
                }
                if cs != Status::Object {
                    cs = Status::Object;
                    if ps == Status::Object {
                        if start[co] == UNKNOWN {
                            marker[xl as usize] = b'S';
                            start[co] = xl;
                        } else {
                            marker[xl as usize] = b's';
                        }
                    } else {
                        psstack[pstop] = ps;
                        pstop += 1;
                        marker[xl as usize] = b'S';
                        co += 1;
                        start[co] = xl;
                        ps = Status::Complete;
                        info[co] = INITINFO;
                    }
                }
            }
            if newmarker != 0 {
                match newmarker {
                    b'S' => {
                        psstack[pstop] = ps;
                        pstop += 1;
                        if cs == Status::NonObject {
                            psstack[pstop] = Status::Complete;
                            pstop += 1;
                            co += 1;
                            info[co] = store[xl as usize];
                            start[co] = UNKNOWN;
                        } else {
                            let s = store[xl as usize];
                            update(&mut info[co], &s, &mut pixel);
                        }
                        ps = Status::Object;
                    }
                    b's' => {
                        if cs == Status::Object && ps == Status::Complete {
                            pstop -= 1;
                            let xl2 = start[co];
                            let i2 = info[co];
                            update(&mut info[co - 1], &i2, &mut pixel);
                            co -= 1;
                            if start[co] == UNKNOWN {
                                start[co] = xl2;
                            } else {
                                marker[xl2 as usize] = b's';
                            }
                        }
                        ps = Status::Object;
                    }
                    b'f' => ps = Status::Incomplete,
                    b'F' => {
                        pstop -= 1;
                        ps = psstack[pstop];
                        if cs == Status::NonObject && ps == Status::Complete {
                            if start[co] == UNKNOWN {
                                if info[co].pixnb >= opt.minarea {
                                    let objlist_thresh = if fields.thresh {
                                        let (mut acc, mut n) = (0.0f64, 0i32);
                                        for p in chain(&pixel, info[co].firstpix) {
                                            acc += f64::from(p.thresh);
                                            n += 1;
                                        }
                                        (acc / f64::from(n)) as f32
                                    } else {
                                        thresh
                                    };
                                    waiting += info[co].pixnb as usize;
                                    pending.push(Detection::new(&info[co], &pixel, objlist_thresh));
                                    if waiting >= PENDING_PIXELS {
                                        separate(&mut pending, (w, h), opt, &mut finalobj, fields)?;
                                        waiting = 0;
                                    }
                                }
                                let lp = info[co].lastpix;
                                pixel[lp as usize].next = free_first;
                                free_first = info[co].firstpix;
                            } else {
                                marker[end[co] as usize] = b'F';
                                store[start[co] as usize] = info[co];
                            }
                            co -= 1;
                            pstop -= 1;
                            ps = psstack[pstop];
                        }
                    }
                    _ => {}
                }
            }
            if luflag {
                update(&mut info[co], &cur, &mut pixel);
            } else if cs == Status::Object {
                cs = Status::NonObject;
                if ps != Status::Complete {
                    marker[xl as usize] = b'f';
                    end[co] = xl;
                } else {
                    pstop -= 1;
                    ps = psstack[pstop];
                    marker[xl as usize] = b'F';
                    store[start[co] as usize] = info[co];
                    co -= 1;
                }
            }
            xl += 1;
        }
    }
    separate(&mut pending, (w, h), opt, &mut finalobj, fields)?;
    let survives = if opt.clean {
        for i in 0..finalobj.obj.len() {
            analysemthresh(i, &mut finalobj, opt.minarea, thresh, fields);
        }
        clean(&finalobj, opt.clean_param)
    } else {
        vec![true; finalobj.obj.len()]
    };
    let mut out = Vec::new();
    for (i, o) in finalobj.obj.iter().enumerate() {
        if !survives[i] {
            continue;
        }
        out.push(Source {
            thresh: o.thresh,
            npix: o.fdnpix,
            tnpix: o.dnpix,
            xmin: o.xmin,
            xmax: o.xmax,
            ymin: o.ymin,
            ymax: o.ymax,
            x: o.mx,
            y: o.my,
            x2: o.mx2,
            y2: o.my2,
            xy: o.mxy,
            errx2: o.errx2,
            erry2: o.erry2,
            errxy: o.errxy,
            a: o.a,
            b: o.b,
            theta: o.theta,
            cxx: o.cxx,
            cyy: o.cyy,
            cxy: o.cxy,
            cflux: o.fdflux,
            flux: o.dflux,
            cpeak: o.fdpeak,
            peak: o.dpeak,
            xcpeak: o.xcpeak,
            ycpeak: o.ycpeak,
            xpeak: o.xpeak,
            ypeak: o.ypeak,
            flag: o.flag,
            pix: chain(&finalobj.plist, o.firstpix).map(|p| p.x + w * p.y).collect(),
        });
    }
    Ok(out)
}

/// One isophotal detection of the scan, with its own copy of its pixels.
struct Detection {
    flag: i16,
    pixnb: i64,
    thresh: f32,
    plist: Vec<Pix>,
}

impl Detection {
    /// The object list of the C source points at the whole pixel buffer; only the object's chain
    /// is read from it, so the chain is copied out in its order (the sums follow that order, not
    /// where the records sit).
    fn new(info: &Info, pixel: &[Pix], thresh: f32) -> Self {
        let mut plist: Vec<Pix> = Vec::with_capacity(info.pixnb.max(0) as usize);
        plist.extend(chain(pixel, info.firstpix).copied());
        let n = plist.len() as i64;
        for (i, p) in plist.iter_mut().enumerate() {
            p.next = if i as i64 + 1 < n { i as i64 + 1 } else { -1 };
        }
        Self { flag: info.flag, pixnb: info.pixnb, thresh, plist }
    }
}

/// The pixels the detections of the scan may hold before they are separated.
const PENDING_PIXELS: usize = 1 << 21;

/// Separates and analyses the detections of the scan on every core and adds their parts to the
/// final list in the order of the scan.
///
/// The faint pixels of a blend are shared out with the `rand()` of the thread, one sequence for
/// all the objects. How many numbers an object takes depends on its pixels alone, never on their
/// values, so the blends are run again from the number their turn starts at.
fn separate(
    pending: &mut Vec<Detection>,
    size: (i64, i64),
    opt: &ExtractOptions,
    finalobj: &mut ObjList,
    fields: Fields,
) -> Result<(), ExtractError> {
    let jobs = std::mem::take(pending);
    let per = jobs.len().div_ceil(4 * astrot_core::host::cores()).max(1);
    let run = |jobs: &[(usize, u32)], all: &[Detection]| -> Vec<(Result<ObjList, ExtractError>, u32)> {
        let groups: Vec<&[(usize, u32)]> = jobs.chunks(per).collect();
        let done = crate::parx::tasks(&groups, |group| {
            let mut ctx = DeblendCtx::new(size, opt);
            // the task may run on the thread of a caller, whose own sequence is put back
            let (state, taken) = (RAND_STATE.get(), RAND_TAKEN.get());
            let parts: Vec<_> = group
                .iter()
                .map(|&(i, start)| {
                    RAND_STATE.set(start);
                    RAND_TAKEN.set(0);
                    let parts = sortit(&all[i], opt, &mut ctx, fields);
                    (parts, RAND_TAKEN.get())
                })
                .collect();
            RAND_STATE.set(state);
            RAND_TAKEN.set(taken);
            parts
        });
        done.into_iter().flatten().collect()
    };
    let first: Vec<(usize, u32)> = (0..jobs.len()).map(|i| (i, 1)).collect();
    let mut parts = run(&first, &jobs);
    let mut state = RAND_STATE.get();
    let mut blends = Vec::new();
    for (i, (part, taken)) in parts.iter().enumerate() {
        if part.is_err() {
            break;
        }
        if *taken > 0 {
            blends.push((i, state));
            for _ in 0..*taken {
                state = next_rand(state);
            }
        }
    }
    RAND_STATE.set(state);
    for (&(i, _), again) in blends.iter().zip(run(&blends, &jobs)) {
        parts[i] = again;
    }
    for (part, _) in parts {
        let part = part?;
        for i in 0..part.obj.len() {
            addobjdeep(i, &part, finalobj);
        }
    }
    Ok(())
}

/// `sortit`: one isophotal detection preanalysed, deblended, and its parts analysed.
fn sortit(found: &Detection, opt: &ExtractOptions, ctx: &mut DeblendCtx, fields: Fields) -> Result<ObjList, ExtractError> {
    let n = found.plist.len() as i64;
    let thresh = found.thresh;
    let mut objlist = ObjList {
        obj: vec![Obj { firstpix: if n > 0 { 0 } else { -1 }, lastpix: n - 1, flag: found.flag, thresh, ..Obj::default() }],
        npix: found.pixnb,
        plist: found.plist.clone(),
        thresh,
    };
    preanalyse(0, &mut objlist);
    let mut out = ObjList::default();
    deblend(&objlist, &mut out, opt.deblend_nthresh, opt.deblend_cont, opt.minarea, ctx, fields)?;
    for i in 0..out.obj.len() {
        analyse(i, &mut out, true, opt.gain, fields);
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Crowded stars: many blends, which share their faint pixels with the sequence of `rand()`.
    fn crowd(w: usize, h: usize) -> Vec<f32> {
        let mut state = 7u32;
        let mut next = |n: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize % n
        };
        let mut data = vec![0.0f32; w * h];
        for _ in 0..w * h / 90 {
            let (cx, cy, peak) = (next(w) as i64, next(h) as i64, 5.0 + next(100) as f32);
            for y in (cy - 7).max(0)..(cy + 8).min(h as i64) {
                for x in (cx - 7).max(0)..(cx + 8).min(w as i64) {
                    data[y as usize * w + x as usize] += peak * (-((x - cx).pow(2) + (y - cy).pow(2)) as f32 / 6.0).exp();
                }
            }
        }
        data
    }

    #[test]
    fn the_blends_are_the_same_on_one_core_and_on_all() {
        let (w, h) = (240, 200);
        let data = crowd(w, h);
        let run = || {
            reset_rand();
            let found = extract(&data, w, h, 1.5, Noise::None, &ExtractOptions::default()).unwrap();
            (found, RAND_STATE.get())
        };
        let pool = |n| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap();
        let (one, one_state) = pool(1).install(run);
        let (all, all_state) = pool(8).install(run);
        assert!(one.iter().any(|s| s.flag & OBJ_MERGED != 0), "no blend in the frame");
        assert_ne!(one_state, 1, "no blend took a number of the sequence");
        assert_eq!(one_state, all_state);
        assert_eq!(format!("{one:?}"), format!("{all:?}"));
    }
}
