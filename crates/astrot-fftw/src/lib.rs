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

//! FFTW 3 in single precision, loaded at run time: the plans of single lines, on one thread each.
//! The planner chooses them by its estimate of their cost and never by timing them, so that a
//! transform gives the same numbers at every run.
//!
//! The library is looked for in `ASTROT_FFTW_DIR`, then next to the executable, then (outside
//! Windows) among the system libraries. Without it [`available`] is false and the callers use
//! their own transforms.

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};

/// `FFTW_FORWARD`.
const FORWARD: i32 = -1;
/// `FFTW_BACKWARD`.
const BACKWARD: i32 = 1;
/// `FFTW_ESTIMATE`.
const ESTIMATE: u32 = 1 << 6;

/// The alignment of the buffers: at least what `fftwf_malloc` gives for every SIMD set, so the
/// planner sees the same alignment as on the reference's buffers.
const ALIGN: usize = 64;

/// A single precision complex sample, laid out as `fftwf_complex`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct C32 {
    /// The real part.
    pub re: f32,
    /// The imaginary part.
    pub im: f32,
}

impl C32 {
    /// The sample `re + i im`.
    pub const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }
}

/// A buffer of complex samples aligned like those of `fftwf_malloc`, zeroed when made.
pub struct AlignedBuf {
    ptr: NonNull<C32>,
    len: usize,
}

// SAFETY: the buffer owns its memory exclusively, like a `Vec<C32>`.
#[allow(unsafe_code)]
unsafe impl Send for AlignedBuf {}
// SAFETY: shared references only read the samples.
#[allow(unsafe_code)]
unsafe impl Sync for AlignedBuf {}

impl std::fmt::Debug for AlignedBuf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AlignedBuf").field("len", &self.len).finish()
    }
}

impl AlignedBuf {
    fn layout(len: usize) -> std::alloc::Layout {
        let bytes = len.max(1).saturating_mul(std::mem::size_of::<C32>());
        match std::alloc::Layout::from_size_align(bytes, ALIGN) {
            Ok(l) => l,
            Err(_) => std::alloc::Layout::new::<C32>(),
        }
    }

    /// A zeroed buffer of `len` samples.
    pub fn zeroed(len: usize) -> Self {
        let layout = Self::layout(len);
        // SAFETY: the layout has a non-zero size; a null pointer is handled below.
        #[allow(unsafe_code)]
        let raw = unsafe { std::alloc::alloc_zeroed(layout) }.cast::<C32>();
        let Some(ptr) = NonNull::new(raw) else { std::alloc::handle_alloc_error(layout) };
        Self { ptr, len }
    }

    /// A buffer holding a copy of `values`.
    pub fn from_slice(values: &[C32]) -> Self {
        let mut b = Self::zeroed(values.len());
        b.copy_from_slice(values);
        b
    }

    /// The number of samples.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the buffer holds no sample.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn raw(&mut self) -> *mut c_void {
        self.ptr.as_ptr().cast()
    }
}

/// Complex samples seen as the reals they are laid out as, two each.
#[allow(unsafe_code)]
pub fn reals(samples: &mut [C32]) -> &mut [f32] {
    // SAFETY: `C32` is two `f32` in `repr(C)`, without padding.
    unsafe { std::slice::from_raw_parts_mut(samples.as_mut_ptr().cast(), samples.len() * 2) }
}

impl Clone for AlignedBuf {
    fn clone(&self) -> Self {
        Self::from_slice(self)
    }
}

impl Drop for AlignedBuf {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `alloc_zeroed` with this very layout.
        #[allow(unsafe_code)]
        unsafe {
            std::alloc::dealloc(self.ptr.as_ptr().cast(), Self::layout(self.len));
        }
    }
}

impl Deref for AlignedBuf {
    type Target = [C32];
    fn deref(&self) -> &[C32] {
        // SAFETY: the pointer is valid for `len` initialised samples owned by the buffer.
        #[allow(unsafe_code)]
        unsafe {
            std::slice::from_raw_parts(self.ptr.as_ptr(), self.len)
        }
    }
}

impl DerefMut for AlignedBuf {
    fn deref_mut(&mut self) -> &mut [C32] {
        // SAFETY: as in `deref`, with the exclusive borrow of the buffer.
        #[allow(unsafe_code)]
        unsafe {
            std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len)
        }
    }
}

type RawPlan = *mut c_void;

#[allow(unsafe_code)]
struct Api {
    _lib: libloading::Library,
    #[allow(clippy::type_complexity)]
    plan_many_dft: unsafe extern "C" fn(
        c_int,
        *const c_int,
        c_int,
        *mut c_void,
        *const c_int,
        c_int,
        c_int,
        *mut c_void,
        *const c_int,
        c_int,
        c_int,
        c_int,
        c_uint,
    ) -> RawPlan,
    plan_dft_r2c_1d: unsafe extern "C" fn(c_int, *mut c_void, *mut c_void, c_uint) -> RawPlan,
    plan_dft_c2r_1d: unsafe extern "C" fn(c_int, *mut c_void, *mut c_void, c_uint) -> RawPlan,
    execute_dft: unsafe extern "C" fn(RawPlan, *mut c_void, *mut c_void),
    execute_dft_r2c: unsafe extern "C" fn(RawPlan, *mut c_void, *mut c_void),
    execute_dft_c2r: unsafe extern "C" fn(RawPlan, *mut c_void, *mut c_void),
    destroy_plan: unsafe extern "C" fn(RawPlan),
    version: String,
}

/// The planner of FFTW is not reentrant: every call that plans or destroys a plan goes
/// through this lock.
static PLANNER: Mutex<()> = Mutex::new(());

fn planner() -> std::sync::MutexGuard<'static, ()> {
    PLANNER.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(windows)]
const NAME: &str = "libfftw3f-3.dll";
#[cfg(target_os = "macos")]
const NAME: &str = "libfftw3f.3.dylib";
#[cfg(all(unix, not(target_os = "macos")))]
const NAME: &str = "libfftw3f.so.3";

#[allow(unsafe_code)]
fn open(path: &Path) -> Option<libloading::Library> {
    // SAFETY: loading FFTW runs no initialiser beyond those of the C runtime.
    #[cfg(windows)]
    unsafe {
        // the dependencies of the library are found next to it
        libloading::os::windows::Library::load_with_flags(path, libloading::os::windows::LOAD_WITH_ALTERED_SEARCH_PATH).ok().map(Into::into)
    }
    // SAFETY: as above.
    #[cfg(not(windows))]
    unsafe {
        libloading::Library::new(path).ok()
    }
}

fn directories() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("ASTROT_FFTW_DIR") {
        dirs.push(PathBuf::from(d));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        // the packages: beside the executables on Windows, `usr/lib/astrot` of the AppImage and
        // of the Debian package, `Contents/Frameworks` of the macOS bundle
        #[cfg(all(unix, not(target_os = "macos")))]
        dirs.push(d.join("..").join("lib").join("astrot"));
        #[cfg(target_os = "macos")]
        dirs.push(d.join("..").join("Frameworks"));
        dirs.push(d);
    }
    dirs
}

fn load_lib() -> Option<libloading::Library> {
    if let Some(lib) = directories().iter().find_map(|dir| open(&dir.join(NAME))) {
        return Some(lib);
    }
    #[cfg(not(windows))]
    {
        if let Some(lib) = open(Path::new(NAME)) {
            return Some(lib);
        }
        #[cfg(target_os = "macos")]
        if let Some(lib) = ["/opt/homebrew/lib", "/usr/local/lib", "/opt/local/lib"].iter().find_map(|dir| open(&Path::new(dir).join(NAME)))
        {
            return Some(lib);
        }
    }
    None
}

#[allow(unsafe_code)]
fn load() -> Option<Api> {
    let main = load_lib()?;
    // SAFETY: the symbols are looked up by their documented names and given the prototypes of
    // `fftw3.h`; the library stays loaded as long as the `Api` holds it.
    unsafe {
        macro_rules! sym {
            ($lib:expr, $name:literal) => {
                *$lib.get(concat!($name, "\0").as_bytes()).ok()?
            };
        }
        let version_ptr: *const c_char = *main.get::<*const c_char>(b"fftwf_version\0").ok()?;
        let version =
            if version_ptr.is_null() { String::new() } else { std::ffi::CStr::from_ptr(version_ptr).to_string_lossy().into_owned() };
        Some(Api {
            plan_many_dft: sym!(main, "fftwf_plan_many_dft"),
            plan_dft_r2c_1d: sym!(main, "fftwf_plan_dft_r2c_1d"),
            plan_dft_c2r_1d: sym!(main, "fftwf_plan_dft_c2r_1d"),
            execute_dft: sym!(main, "fftwf_execute_dft"),
            execute_dft_r2c: sym!(main, "fftwf_execute_dft_r2c"),
            execute_dft_c2r: sym!(main, "fftwf_execute_dft_c2r"),
            destroy_plan: sym!(main, "fftwf_destroy_plan"),
            version,
            _lib: main,
        })
    }
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(load).as_ref()
}

/// Whether the library was found and loaded.
pub fn available() -> bool {
    api().is_some()
}

/// The version string of the loaded library (`fftw-3.3.11-sse2-avx...`), when there is one.
pub fn version() -> Option<&'static str> {
    api().map(|a| a.version.as_str())
}

/// A plan of FFTW, destroyed when dropped, and the samples it was made for.
struct Plan {
    raw: RawPlan,
    len: usize,
}

// SAFETY: `fftwf_execute_dft` may run one plan from several threads at once on different
// buffers (the "new-array execute" functions are thread safe); destruction takes the lock.
#[allow(unsafe_code)]
unsafe impl Send for Plan {}
// SAFETY: as above.
#[allow(unsafe_code)]
unsafe impl Sync for Plan {}

impl std::fmt::Debug for Plan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plan").field("len", &self.len).finish()
    }
}

impl Drop for Plan {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        if let Some(a) = api() {
            let _g = planner();
            // SAFETY: the plan came from the planner of this library and is destroyed once.
            unsafe { (a.destroy_plan)(self.raw) }
        }
    }
}

fn int(v: usize) -> Option<c_int> {
    c_int::try_from(v).ok()
}

/// What a [`Line`] does to the samples of one line, in place and unscaled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Complex samples, exponent `-1`.
    Forward,
    /// Complex samples, exponent `+1`.
    Backward,
    /// `n` real samples into the `n / 2 + 1` complex ones of their half spectrum.
    Real,
    /// The half spectrum back into its `n` real samples.
    RealBack,
}

impl Kind {
    /// The complex samples a line of `n` takes.
    pub fn room(self, n: usize) -> usize {
        match self {
            Self::Forward | Self::Backward => n,
            Self::Real | Self::RealBack => n / 2 + 1,
        }
    }
}

/// The plan of one line, on one thread: the lines of a plane are shared out by the caller, each on
/// samples of its own.
#[derive(Debug)]
pub struct Line {
    plan: Plan,
    kind: Kind,
}

impl Line {
    /// The plan of the in-place transform of `n` samples.
    #[allow(unsafe_code)]
    pub fn new(n: usize, kind: Kind) -> Option<Self> {
        let a = api()?;
        let (len, count) = (kind.room(n), int(n)?);
        if n == 0 {
            return None;
        }
        let mut buf = AlignedBuf::zeroed(len);
        let p = buf.raw();
        let none = std::ptr::null();
        let lock = planner();
        // SAFETY: the buffer holds the samples of a line of this kind and outlives the call.
        let raw = unsafe {
            match kind {
                Kind::Forward => (a.plan_many_dft)(1, &count, 1, p, none, 1, 0, p, none, 1, 0, FORWARD, ESTIMATE),
                Kind::Backward => (a.plan_many_dft)(1, &count, 1, p, none, 1, 0, p, none, 1, 0, BACKWARD, ESTIMATE),
                Kind::Real => (a.plan_dft_r2c_1d)(count, p, p, ESTIMATE),
                Kind::RealBack => (a.plan_dft_c2r_1d)(count, p, p, ESTIMATE),
            }
        };
        // a plan takes the lock when it is dropped
        drop(lock);
        (!raw.is_null()).then(|| Self { plan: Plan { raw, len }, kind })
    }

    /// Transforms the line at the start of `samples`, which must be aligned like an
    /// [`AlignedBuf`]; false, and nothing done, when it is not or when it is too short.
    #[allow(unsafe_code)]
    pub fn run(&self, samples: &mut [C32]) -> bool {
        let Some(a) = api() else { return false };
        let p: *mut c_void = samples.as_mut_ptr().cast();
        if samples.len() < self.plan.len || !(p as usize).is_multiple_of(ALIGN) {
            return false;
        }
        // SAFETY: the samples have the length and the alignment the plan was made for, and are
        // borrowed exclusively.
        unsafe {
            match self.kind {
                Kind::Forward | Kind::Backward => (a.execute_dft)(self.plan.raw, p, p),
                Kind::Real => (a.execute_dft_r2c)(self.plan.raw, p, p),
                Kind::RealBack => (a.execute_dft_c2r)(self.plan.raw, p, p),
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_is_aligned_and_zeroed() {
        let b = AlignedBuf::zeroed(37);
        assert_eq!(b.as_ptr() as usize % ALIGN, 0);
        assert!(b.iter().all(|c| *c == C32::default()));
        let c = b.clone();
        assert_eq!(c.len(), 37);
    }

    /// Run with `ASTROT_FFTW_DIR` set: the specified library loads.
    #[test]
    #[ignore = "needs the FFTW library"]
    fn the_library_loads() -> Result<(), String> {
        let dir = PathBuf::from(std::env::var_os("ASTROT_FFTW_DIR").ok_or("set ASTROT_FFTW_DIR to the library directory")?);
        assert!(dir.is_absolute(), "ASTROT_FFTW_DIR must be an absolute path");
        let path = dir.join(NAME);
        let _lib = open(&path).ok_or_else(|| format!("cannot load {}", path.display()))?;
        assert!(available(), "FFTW not found");
        assert!(version().is_some_and(|v| v.starts_with("fftw-3")), "{:?}", version());
        Ok(())
    }

    #[test]
    fn a_transform_comes_back_when_the_library_is_there() -> Result<(), &'static str> {
        if !available() {
            return Ok(());
        }
        let mut buf = AlignedBuf::zeroed(60);
        for (i, c) in buf.iter_mut().enumerate() {
            *c = C32::new(i as f32, 0.0);
        }
        let orig = buf.clone();
        let forward = Line::new(60, Kind::Forward).ok_or("FFTW forward plan failed")?;
        let backward = Line::new(60, Kind::Backward).ok_or("FFTW backward plan failed")?;
        assert!(forward.run(&mut buf));
        assert!((buf[0].re - (0..60).sum::<i32>() as f32).abs() < 1e-3);
        assert!(backward.run(&mut buf));
        for (a, b) in buf.iter().zip(orig.iter()) {
            assert!((a.re / 60.0 - b.re).abs() < 1e-4);
        }
        Ok(())
    }
}
