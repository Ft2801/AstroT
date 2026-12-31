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

//! The states of the history: an image and its mask as they were before or after a step. A state
//! is in memory, or in a temporary file when the histories take more memory than they may, or in
//! the snapshot file of the project it was opened with, and is read back when it is needed. The
//! system deletes a temporary file with its last use, also when the program is killed.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use astrot_core::{Image, Metadata, SampleFormat, Samples};

use crate::session::Snapshot;

/// What stays free on the disk of the temporary files.
const SPARE_DISK: u64 = 10 << 30;
const PREFIX: &str = "astrot_history_";
const SUFFIX: &str = ".tmp";

/// The bytes on their way to the disk, which their memory still holds.
static LEAVING: AtomicU64 = AtomicU64::new(0);
/// A temporary file could not be written: the states stay in memory from then on.
static DISK_FAILED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone)]
pub struct Frame {
    pub image: Image,
    pub mask: Option<Samples>,
}

/// A file of a project, as it was when it was written or read: another one of the same name later
/// is not taken for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    path: PathBuf,
    time: std::time::SystemTime,
}

impl Saved {
    pub fn new(path: PathBuf) -> Option<Self> {
        let time = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
        Some(Self { path, time })
    }

    /// Its name, when it is in `dir` and still the same.
    pub fn name_in(&self, dir: &Path) -> Option<String> {
        let same = self.path.parent() == Some(dir) && Self::new(self.path.clone()).as_ref() == Some(self);
        self.path.file_name().filter(|_| same).map(|n| n.to_string_lossy().into_owned())
    }
}

/// What a snapshot file of a project does not tell about its image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub size: (usize, usize, usize),
    pub top_down: bool,
    pub format: Option<SampleFormat>,
    pub masked: bool,
}

impl Look {
    pub fn of(image: &Image, masked: bool) -> Self {
        Self {
            size: (image.width(), image.height(), image.channels()),
            top_down: image.meta.display_top_down,
            format: image.meta.source_format,
            masked,
        }
    }

    /// The bytes of the samples and of the mask.
    pub fn bytes(&self) -> u64 {
        let (w, h, c) = self.size;
        (w * h * (c + usize::from(self.masked)) * 4) as u64
    }

    pub fn dress(&self, image: &mut Image) {
        image.meta.display_top_down = self.top_down;
        image.meta.source_format = self.format;
    }
}

#[derive(Debug)]
enum Place {
    Here(Arc<Frame>),
    /// In memory, and in the queue of the disk.
    Moving(Arc<Frame>),
    Disk(Arc<(File, Metadata)>),
    /// The files of a project: the image and its mask.
    Project(Arc<(File, Option<File>)>),
}

#[derive(Debug)]
struct Inner {
    place: Mutex<Place>,
    look: Look,
    /// The frame read last, as long as somebody uses it.
    last: Mutex<Weak<Frame>>,
    /// The file of a project that holds this state.
    saved: Mutex<Option<Saved>>,
}

/// A state of the history. Its copies share the pixels.
#[derive(Debug, Clone)]
pub struct State(Arc<Inner>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    pub fn new(image: Image, mask: Option<Samples>) -> Self {
        let look = Look::of(&image, mask.is_some());
        Self::made(Place::Here(Arc::new(Frame { image, mask })), look, None)
    }

    fn made(place: Place, look: Look, saved: Option<Saved>) -> Self {
        Self(Arc::new(Inner { place: Mutex::new(place), look, last: Mutex::new(Weak::new()), saved: Mutex::new(saved) }))
    }

    /// A state left in the files of its project until it is needed; `None` when one is missing.
    pub fn in_project(image: &Path, mask: &Path, look: Look) -> Option<Self> {
        let mask = if look.masked { Some(File::open(mask).ok()?) } else { None };
        let place = Place::Project(Arc::new((File::open(image).ok()?, mask)));
        Some(Self::made(place, look, Saved::new(image.to_path_buf())))
    }

    pub fn look(&self) -> Look {
        self.0.look
    }

    /// The memory it holds, without what is leaving for the disk.
    pub fn bytes(&self) -> u64 {
        if matches!(*lock(&self.0.place), Place::Here(_)) { self.0.look.bytes() } else { 0 }
    }

    /// The samples it holds in memory, each part with what tells it from the others and its bytes:
    /// states that share their pixels hold them once.
    pub fn parts(&self) -> [Option<(usize, u64)>; 2] {
        let part = |s: &Samples| (s.id(), s.len() as u64 * 4);
        match &*lock(&self.0.place) {
            Place::Here(f) => [Some(part(f.image.samples())), f.mask.as_ref().map(part)],
            _ => [None, None],
        }
    }

    /// Whether its pixels are in a temporary file, or on their way.
    pub fn on_disk(&self) -> bool {
        matches!(*lock(&self.0.place), Place::Moving(_) | Place::Disk(_))
    }

    /// The image and the mask, read back when they are not in memory; `None` when they cannot be.
    pub fn frame(&self) -> Option<Arc<Frame>> {
        // One reading at a time; the place is free meanwhile, for who only asks where it is.
        let mut last = lock(&self.0.last);
        let (disk, project) = match &*lock(&self.0.place) {
            Place::Here(f) | Place::Moving(f) => return Some(f.clone()),
            Place::Disk(d) => (Some(d.clone()), None),
            Place::Project(p) => (None, Some(p.clone())),
        };
        if let Some(f) = last.upgrade() {
            return Some(f);
        }
        let look = self.0.look;
        let frame = if let Some(d) = disk {
            read_back(&d.0, look, &d.1)?
        } else {
            let p = project?;
            let mut image = astrot_io::load_snapshot_bytes(&whole(&p.0)?).ok()?;
            look.dress(&mut image);
            let mask = match &p.1 {
                Some(file) => Some(astrot_io::load_snapshot_bytes(&whole(file)?).ok()?.into_samples()),
                None => None,
            };
            Frame { image, mask }
        };
        let frame = Arc::new(frame);
        *last = Arc::downgrade(&frame);
        Some(frame)
    }

    /// The image and the mask, without a copy when nobody else holds them.
    pub fn into_frame(self) -> Option<Frame> {
        let frame = match Arc::try_unwrap(self.0) {
            Ok(inner) => match inner.place.into_inner().unwrap_or_else(PoisonError::into_inner) {
                Place::Here(f) | Place::Moving(f) => f,
                place => Self::made(place, inner.look, None).frame()?,
            },
            Err(shared) => Self(shared).frame()?,
        };
        Some(Arc::try_unwrap(frame).unwrap_or_else(|f| (*f).clone()))
    }

    /// Sends the pixels to a temporary file, in the background.
    pub fn park(&self) {
        let mut place = lock(&self.0.place);
        let Place::Here(frame) = &*place else { return };
        let frame = frame.clone();
        *place = Place::Moving(frame);
        drop(place);
        LEAVING.fetch_add(self.0.look.bytes(), Relaxed);
        if writer().send((Arc::downgrade(&self.0), self.0.look.bytes())).is_err() {
            LEAVING.fetch_sub(self.0.look.bytes(), Relaxed);
            stay(&self.0);
        }
    }

    pub fn saved(&self) -> Option<Saved> {
        lock(&self.0.saved).clone()
    }

    pub fn set_saved(&self, file: Option<Saved>) {
        *lock(&self.0.saved) = file;
    }
}

/// Waits for the states on their way to the disk while less than `room` of the memory is really
/// free: steps made one right after the other would fill it faster than the disk takes them.
pub(crate) fn settle(room: u64) {
    let start = std::time::Instant::now();
    let short = || astrot_core::host::available_memory_bytes().is_some_and(|free| free < room);
    while LEAVING.load(Relaxed) > 0 && short() && start.elapsed().as_secs() < 5 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// A state that could not leave stays in memory.
fn stay(inner: &Inner) {
    DISK_FAILED.store(true, Relaxed);
    let mut place = lock(&inner.place);
    if let Place::Moving(f) = &*place {
        let f = f.clone();
        *place = Place::Here(f);
    }
}

type Leaving = (Weak<Inner>, u64);

/// The thread that writes the temporary files, one after the other.
fn writer() -> Sender<Leaving> {
    static WRITER: OnceLock<Mutex<Sender<Leaving>>> = OnceLock::new();
    let start = || {
        let (tx, rx) = channel::<Leaving>();
        // without the thread the channel closes, and the states stay in memory
        let _ = std::thread::Builder::new().name("astrot-history".into()).spawn(move || {
            for (inner, bytes) in rx {
                if let Some(inner) = inner.upgrade() {
                    write_out(&inner);
                }
                LEAVING.fetch_sub(bytes, Relaxed);
            }
        });
        Mutex::new(tx)
    };
    lock(WRITER.get_or_init(start)).clone()
}

fn write_out(inner: &Inner) {
    let frame = match &*lock(&inner.place) {
        Place::Moving(f) => f.clone(),
        _ => return,
    };
    let write = || -> std::io::Result<File> {
        let mut file = temporary()?;
        let mut bytes = vec![0u8; 1 << 20];
        for part in [frame.image.data(), frame.mask.as_ref().map_or(&[][..], |m| &m[..])] {
            for chunk in part.chunks(1 << 18) {
                let bytes = &mut bytes[..chunk.len() * 4];
                crate::parx::each_mut_zip(bytes.as_chunks_mut::<4>().0, chunk, |b, v| *b = v.to_le_bytes());
                file.write_all(bytes)?;
            }
        }
        Ok(file)
    };
    match write() {
        Ok(file) => *lock(&inner.place) = Place::Disk(Arc::new((file, frame.image.meta.clone()))),
        Err(_) => stay(inner),
    }
}

/// A temporary file that the system deletes when it is closed.
fn temporary() -> std::io::Result<File> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = astrot_core::scratch::folder().join(format!("{PREFIX}{}_{}{SUFFIX}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
    let mut options = File::options();
    options.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        options.custom_flags(DELETE_ON_CLOSE);
    }
    let file = options.open(&path)?;
    #[cfg(not(windows))]
    std::fs::remove_file(&path)?;
    Ok(file)
}

/// The temporary files a power cut left behind go. One of a program that has been running for
/// more than a day can go too: who holds it open keeps reading it.
pub(crate) fn sweep() {
    for entry in std::fs::read_dir(astrot_core::scratch::folder()).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 86_400);
        if old && name.starts_with(PREFIX) && name.ends_with(SUFFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn whole(mut file: &File) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(file.metadata().ok()?.len() as usize);
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn read_back(mut file: &File, look: Look, meta: &Metadata) -> Option<Frame> {
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut read = |n: usize| -> Option<Vec<f32>> {
        let mut out = Vec::with_capacity(n);
        let mut bytes = vec![0u8; (1usize << 20).min(n * 4)];
        while out.len() < n {
            let part = &mut bytes[..((n - out.len()) * 4).min(1 << 20)];
            file.read_exact(part).ok()?;
            out.extend(part.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
        }
        Some(out)
    };
    let (w, h, c) = look.size;
    let mut image = Image::from_planar(w, h, c, read(w * h * c)?).ok()?;
    image.meta = meta.clone();
    let mask = if look.masked { Some(read(w * h)?.into()) } else { None };
    Some(Frame { image, mask })
}

// ---------------------------------------------------------------------- the room

/// The memory other programs and AstroT can still take, with what is leaving for the disk.
pub(crate) fn free_memory() -> u64 {
    astrot_core::host::available_memory_bytes().map_or(u64::MAX, |m| m.saturating_add(LEAVING.load(Relaxed)))
}

/// Whether the disk of the temporary files takes `bytes` more.
pub(crate) fn disk_takes(bytes: u64) -> bool {
    let free = || astrot_core::host::free_disk_bytes(&astrot_core::scratch::folder()).unwrap_or(0);
    !DISK_FAILED.load(Relaxed) && free() > bytes + LEAVING.load(Relaxed) + SPARE_DISK
}

/// What making steps again needs beside the states: three pictures at work and a margin.
fn work(image: u64) -> u64 {
    3 * image + (1 << 30)
}

/// The states an edit of the history sets aside leave the memory when the new ones need it.
pub(crate) fn make_room(steps: &[Snapshot], image: u64) {
    let bytes: u64 = steps.iter().map(|s| s.state.bytes()).sum();
    if bytes > 0 && bytes + work(image) + (1 << 30) > free_memory() && disk_takes(bytes) {
        steps.iter().for_each(|s| s.state.park());
    }
}

/// The memory that making steps again on pictures of `image` bytes needs, with `bytes` of states
/// that have to stay, and the free one, when it is not enough.
pub(crate) fn short_of_memory(bytes: u64, image: u64) -> Option<(u64, u64)> {
    let memory = free_memory();
    // the states that go to the disk make room for the new ones
    let needed = work(image) + if disk_takes(bytes) { 0 } else { bytes };
    (needed > memory).then_some((needed, memory))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn frame(k: usize, mask: bool) -> Frame {
        let data: Vec<f32> = (0..700 * 500 * 3).map(|i| (i * (k + 3)) as f32 * 0.37 - 9.0).collect();
        let mut image = Image::from_planar(700, 500, 3, data).unwrap();
        image.meta.icc_profile = Some(vec![k as u8; 9]);
        image.meta.display_top_down = true;
        Frame { image, mask: mask.then(|| (0..700 * 500).map(|i| i as f32 / 350_000.0).collect()) }
    }

    #[test]
    fn a_state_comes_back_from_the_disk_as_it_was() {
        for (k, mask) in [(0, false), (1, true)] {
            let was = frame(k, mask);
            let state = State::new(was.image.clone(), was.mask.clone());
            assert_eq!(state.bytes(), was.image.data().len() as u64 * 4 + if mask { 1_400_000 } else { 0 });
            state.park();
            assert_eq!((state.bytes(), state.on_disk()), (0, true));
            let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while !matches!(*lock(&state.0.place), Place::Disk(_)) && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(matches!(*lock(&state.0.place), Place::Disk(_)), "it left the memory");
            let a = state.frame().unwrap();
            assert!(Arc::ptr_eq(&a, &state.frame().unwrap()), "one reading for all who look at it");
            drop(a);
            let back = state.into_frame().unwrap();
            assert!(back.image.data() == was.image.data() && back.mask == was.mask);
            assert_eq!(back.image.meta.icc_profile, was.image.meta.icc_profile);
            assert!(back.image.meta.display_top_down);
        }
    }

    #[test]
    fn a_state_that_leaves_can_be_used_at_once() {
        let was = frame(2, true);
        let state = State::new(was.image.clone(), was.mask.clone());
        let copy = state.clone();
        state.park();
        assert!(state.into_frame().unwrap().image.data() == was.image.data());
        assert!(copy.into_frame().unwrap().mask == was.mask);
    }
}
