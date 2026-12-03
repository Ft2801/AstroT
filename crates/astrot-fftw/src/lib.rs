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
// -----------------------------------------------------------------------------
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// calls FFTW 3 (Copyright (c) 2003, 2007-14 Matteo Frigo, Copyright (c) 2003,
// 2007-14 Massachusetts Institute of Technology), licensed under
// GPL-2.0-or-later, loaded at run time.
// -----------------------------------------------------------------------------

//! FFTW 3 in single precision, loaded at run time. The reference engine computes its Fourier
//! transforms with this library (the threaded build, its SIMD codelets chosen for the
//! processor, its plans remembered in a wisdom file), so the same library, planned the same way
//! on buffers of the same alignment, gives the same numbers.
//!
//! The library is looked for in `ASTROT_FFTW_DIR`, then next to the executable, then (outside
//! Windows) among the system libraries. Without it [`available`] is false and the callers use
//! their own transforms.

use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};

/// `FFTW_FORWARD`.
pub const FORWARD: i32 = -1;
/// `FFTW_BACKWARD`.
pub const BACKWARD: i32 = 1;
/// `FFTW_MEASURE`.
pub const MEASURE: u32 = 0;
/// `FFTW_EXHAUSTIVE`.
pub const EXHAUSTIVE: u32 = 1 << 3;
/// `FFTW_PATIENT`.
pub const PATIENT: u32 = 1 << 5;
/// `FFTW_ESTIMATE`.
pub const ESTIMATE: u32 = 1 << 6;
/// `FFTW_WISDOM_ONLY`.
pub const WISDOM_ONLY: u32 = 1 << 21;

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
    _libs: Vec<libloading::Library>,
    plan_with_nthreads: Option<unsafe extern "C" fn(c_int)>,
    set_timelimit: unsafe extern "C" fn(f64),
    import_wisdom_from_filename: unsafe extern "C" fn(*const c_char) -> c_int,
    export_wisdom_to_filename: unsafe extern "C" fn(*const c_char) -> c_int,
    import_system_wisdom: unsafe extern "C" fn() -> c_int,
    forget_wisdom: unsafe extern "C" fn(),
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
    plan_dft_2d: unsafe extern "C" fn(c_int, c_int, *mut c_void, *mut c_void, c_int, c_uint) -> RawPlan,
    execute_dft: unsafe extern "C" fn(RawPlan, *mut c_void, *mut c_void),
    destroy_plan: unsafe extern "C" fn(RawPlan),
    version: String,
}

/// The planner of FFTW is not reentrant: every call that plans, destroys a plan or touches the
/// wisdom goes through this lock (`#pragma omp critical (fftw)` of the reference).
static PLANNER: Mutex<()> = Mutex::new(());

fn planner() -> std::sync::MutexGuard<'static, ()> {
    PLANNER.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(windows)]
const NAMES: (&str, &[&str]) = ("libfftw3f-3.dll", &["libfftw3f_omp-3.dll", "libfftw3f_threads-3.dll"]);
#[cfg(target_os = "macos")]
const NAMES: (&str, &[&str]) = ("libfftw3f.3.dylib", &["libfftw3f_omp.3.dylib", "libfftw3f_threads.3.dylib"]);
#[cfg(all(unix, not(target_os = "macos")))]
const NAMES: (&str, &[&str]) = ("libfftw3f.so.3", &["libfftw3f_omp.so.3", "libfftw3f_threads.so.3"]);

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

fn load_libs() -> Option<(libloading::Library, Option<libloading::Library>)> {
    let (main, threaded) = NAMES;
    for dir in directories() {
        if let Some(m) = open(&dir.join(main)) {
            let t = threaded.iter().find_map(|n| open(&dir.join(n)));
            return Some((m, t));
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(m) = open(Path::new(main)) {
            let t = threaded.iter().find_map(|n| open(Path::new(n)));
            return Some((m, t));
        }
        #[cfg(target_os = "macos")]
        for dir in ["/opt/homebrew/lib", "/usr/local/lib", "/opt/local/lib"] {
            let dir = Path::new(dir);
            if let Some(m) = open(&dir.join(main)) {
                let t = threaded.iter().find_map(|n| open(&dir.join(n)));
                return Some((m, t));
            }
        }
    }
    None
}

#[allow(unsafe_code)]
fn load() -> Option<Api> {
    let (main, threaded) = load_libs()?;
    // SAFETY: the symbols are looked up by their documented names and given the prototypes of
    // `fftw3.h`; the libraries stay loaded as long as the `Api` holds them.
    unsafe {
        macro_rules! sym {
            ($lib:expr, $name:literal) => {
                *$lib.get(concat!($name, "\0").as_bytes()).ok()?
            };
        }
        let init_threads: Option<unsafe extern "C" fn() -> c_int> =
            threaded.as_ref().and_then(|t| t.get(b"fftwf_init_threads\0").ok().map(|s| *s));
        let plan_with_nthreads: Option<unsafe extern "C" fn(c_int)> =
            threaded.as_ref().and_then(|t| t.get(b"fftwf_plan_with_nthreads\0").ok().map(|s| *s));
        let version_ptr: *const c_char = *main.get::<*const c_char>(b"fftwf_version\0").ok()?;
        let version =
            if version_ptr.is_null() { String::new() } else { std::ffi::CStr::from_ptr(version_ptr).to_string_lossy().into_owned() };
        let api = Api {
            plan_with_nthreads: None,
            set_timelimit: sym!(main, "fftwf_set_timelimit"),
            import_wisdom_from_filename: sym!(main, "fftwf_import_wisdom_from_filename"),
            export_wisdom_to_filename: sym!(main, "fftwf_export_wisdom_to_filename"),
            import_system_wisdom: sym!(main, "fftwf_import_system_wisdom"),
            forget_wisdom: sym!(main, "fftwf_forget_wisdom"),
            plan_many_dft: sym!(main, "fftwf_plan_many_dft"),
            plan_dft_2d: sym!(main, "fftwf_plan_dft_2d"),
            execute_dft: sym!(main, "fftwf_execute_dft"),
            destroy_plan: sym!(main, "fftwf_destroy_plan"),
            version,
            _libs: Vec::new(),
        };
        // `fftwf_init_threads` at start-up, as the reference does
        let mut api = api;
        if let (Some(init), Some(with)) = (init_threads, plan_with_nthreads)
            && init() != 0
        {
            api.plan_with_nthreads = Some(with);
        }
        api._libs.push(main);
        if let Some(t) = threaded {
            api._libs.push(t);
        }
        Some(api)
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

/// Whether the loaded library plans with threads.
pub fn threaded() -> bool {
    api().is_some_and(|a| a.plan_with_nthreads.is_some())
}

/// `fftwf_plan_with_nthreads`: the threads of the plans made from now on.
#[allow(unsafe_code)]
pub fn plan_with_nthreads(n: usize) {
    if let Some(f) = api().and_then(|a| a.plan_with_nthreads) {
        let _g = planner();
        // SAFETY: a plain setter of the planner, called under its lock.
        unsafe { f(c_int::try_from(n.max(1)).unwrap_or(c_int::MAX)) }
    }
}

/// `fftwf_set_timelimit`, in seconds.
#[allow(unsafe_code)]
pub fn set_timelimit(seconds: f64) {
    if let Some(a) = api() {
        let _g = planner();
        // SAFETY: a plain setter of the planner, called under its lock.
        unsafe { (a.set_timelimit)(seconds) }
    }
}

fn c_path(path: &Path) -> Option<CString> {
    CString::new(path.to_string_lossy().into_owned()).ok()
}

/// `fftwf_import_wisdom_from_filename`: true when the file was read.
#[allow(unsafe_code)]
pub fn import_wisdom(path: &Path) -> bool {
    let (Some(a), Some(p)) = (api(), c_path(path)) else { return false };
    if !path.is_file() {
        return false;
    }
    let _g = planner();
    // SAFETY: a NUL terminated path, under the planner lock.
    unsafe { (a.import_wisdom_from_filename)(p.as_ptr()) == 1 }
}

/// `fftwf_import_system_wisdom`.
#[allow(unsafe_code)]
pub fn import_system_wisdom() -> bool {
    let Some(a) = api() else { return false };
    let _g = planner();
    // SAFETY: no argument, under the planner lock.
    unsafe { (a.import_system_wisdom)() == 1 }
}

/// `fftwf_export_wisdom_to_filename`: true when the file was written.
#[allow(unsafe_code)]
pub fn export_wisdom(path: &Path) -> bool {
    let (Some(a), Some(p)) = (api(), c_path(path)) else { return false };
    let _g = planner();
    // SAFETY: a NUL terminated path, under the planner lock.
    unsafe { (a.export_wisdom_to_filename)(p.as_ptr()) == 1 }
}

/// `fftwf_forget_wisdom`.
#[allow(unsafe_code)]
pub fn forget_wisdom() {
    if let Some(a) = api() {
        let _g = planner();
        // SAFETY: no argument, under the planner lock.
        unsafe { (a.forget_wisdom)() }
    }
}

/// A plan of FFTW, destroyed when dropped. It remembers the length and the placement it was
/// made for, and only runs on buffers that match them.
pub struct Plan {
    raw: RawPlan,
    len: usize,
    in_place: bool,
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
        f.debug_struct("Plan").field("len", &self.len).field("in_place", &self.in_place).finish()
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

impl Plan {
    /// `fftwf_plan_many_dft(2, {h, w}, d, buf, {h, w}, d, 1, buf, {h, w}, d, 1, sign, flags)`:
    /// the in-place transform of the `d` interleaved channels of an `h` x `w` plane, the
    /// layout of the reference's images. Planning may overwrite the buffer, so its samples are
    /// put back afterwards, as the reference does.
    #[allow(unsafe_code)]
    pub fn many_2d_in_place(h: usize, w: usize, d: usize, buf: &mut AlignedBuf, sign: i32, flags: u32) -> Option<Self> {
        let a = api()?;
        let len = h.checked_mul(w)?.checked_mul(d)?;
        if buf.len() != len || len == 0 {
            return None;
        }
        let n = [int(h)?, int(w)?];
        let dd = int(d)?;
        let saved = buf.clone();
        let raw = {
            let _g = planner();
            let p = buf.raw();
            // SAFETY: `n` and the buffer outlive the call; the layout reads `h w d` samples of
            // the buffer, which holds exactly that many.
            unsafe { (a.plan_many_dft)(2, n.as_ptr(), dd, p, n.as_ptr(), dd, 1, p, n.as_ptr(), dd, 1, sign, flags) }
        };
        buf.copy_from_slice(&saved);
        (!raw.is_null()).then_some(Self { raw, len, in_place: true })
    }

    /// `fftwf_plan_dft_2d(h, w, input, output, sign, flags)`: the out-of-place transform of an
    /// `h` x `w` plane. Planning may overwrite both buffers; the input is put back.
    #[allow(unsafe_code)]
    pub fn dft_2d(h: usize, w: usize, input: &mut AlignedBuf, output: &mut AlignedBuf, sign: i32, flags: u32) -> Option<Self> {
        let a = api()?;
        let len = h.checked_mul(w)?;
        if input.len() != len || output.len() != len || len == 0 {
            return None;
        }
        let saved = input.clone();
        let raw = {
            let _g = planner();
            // SAFETY: both buffers hold `h w` samples and outlive the call.
            unsafe { (a.plan_dft_2d)(int(h)?, int(w)?, input.raw(), output.raw(), sign, flags) }
        };
        input.copy_from_slice(&saved);
        (!raw.is_null()).then_some(Self { raw, len, in_place: false })
    }

    /// Run an in-place plan on `buf` (`fftwf_execute_dft(plan, buf, buf)`).
    #[allow(unsafe_code)]
    pub fn run_in_place(&self, buf: &mut AlignedBuf) -> bool {
        let Some(a) = api() else { return false };
        if !self.in_place || buf.len() != self.len {
            return false;
        }
        let p = buf.raw();
        // SAFETY: the buffer has the length and the alignment the plan was made for.
        unsafe { (a.execute_dft)(self.raw, p, p) };
        true
    }

    /// Run an out-of-place plan from `input` into `output`; the input of a complex transform
    /// is left as it was.
    #[allow(unsafe_code)]
    pub fn run(&self, input: &mut AlignedBuf, output: &mut AlignedBuf) -> bool {
        let Some(a) = api() else { return false };
        if self.in_place || input.len() != self.len || output.len() != self.len {
            return false;
        }
        // SAFETY: both buffers have the length and the alignment the plan was made for and
        // are distinct (two exclusive borrows).
        unsafe { (a.execute_dft)(self.raw, input.raw(), output.raw()) };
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

    /// Run with `ASTROT_FFTW_DIR` set: the specified library loads, with its threads.
    #[test]
    #[ignore = "needs the FFTW library"]
    fn the_library_loads() -> Result<(), String> {
        let dir = PathBuf::from(std::env::var_os("ASTROT_FFTW_DIR").ok_or("set ASTROT_FFTW_DIR to the library directory")?);
        assert!(dir.is_absolute(), "ASTROT_FFTW_DIR must be an absolute path");
        let (main_name, threaded_names) = NAMES;
        let main_path = dir.join(main_name);
        assert!(main_path.is_file(), "{} is missing", main_path.display());
        let _main = open(&main_path).ok_or_else(|| format!("cannot load {}", main_path.display()))?;
        let _threaded = threaded_names
            .iter()
            .map(|name| dir.join(name))
            .find_map(|path| path.is_file().then(|| open(&path)).flatten())
            .ok_or("cannot load the specified FFTW threads library")?;
        assert!(available(), "FFTW not found");
        assert!(threaded(), "FFTW threads not initialised");
        assert!(version().is_some_and(|v| v.starts_with("fftw-3")), "{:?}", version());
        Ok(())
    }

    #[test]
    fn a_transform_comes_back_when_the_library_is_there() -> Result<(), &'static str> {
        if !available() {
            return Ok(());
        }
        let (h, w) = (6, 10);
        let mut buf = AlignedBuf::zeroed(h * w);
        for (i, c) in buf.iter_mut().enumerate() {
            *c = C32::new(i as f32, 0.0);
        }
        let orig = buf.clone();
        let fwd = Plan::many_2d_in_place(h, w, 1, &mut buf, FORWARD, ESTIMATE).ok_or("FFTW forward plan failed")?;
        let bwd = Plan::many_2d_in_place(h, w, 1, &mut buf, BACKWARD, ESTIMATE).ok_or("FFTW backward plan failed")?;
        assert!(fwd.run_in_place(&mut buf));
        assert!((buf[0].re - (0..60).sum::<i32>() as f32).abs() < 1e-3);
        assert!(bwd.run_in_place(&mut buf));
        for (a, b) in buf.iter().zip(orig.iter()) {
            assert!((a.re / 60.0 - b.re).abs() < 1e-4);
        }
        Ok(())
    }
}
