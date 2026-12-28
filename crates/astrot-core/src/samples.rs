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

//! Samples shared by their copies: a copy costs nothing until one of the two is changed.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use rayon::prelude::*;

/// The samples of an image or of a mask. Its copies hold the same ones; the first change of a copy
/// takes samples of its own, so the others never see it.
#[derive(Clone, Default)]
pub struct Samples(Arc<Vec<f32>>);

impl Samples {
    /// Whether another copy holds the same samples.
    pub fn is_shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }

    /// What tells apart the samples of two copies: equal when they are the same ones.
    pub fn id(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }

    /// The samples, without a copy when nobody else holds them.
    pub fn into_vec(self) -> Vec<f32> {
        Arc::try_unwrap(self.0).unwrap_or_else(|shared| copy(&shared))
    }

    /// Applies `f` to every sample, on every core.
    pub fn map(&mut self, f: impl Fn(f32) -> f32 + Sync) {
        match Arc::get_mut(&mut self.0) {
            Some(own) => own.par_chunks_mut(BLOCK).for_each(|block| block.iter_mut().for_each(|v| *v = f(*v))),
            None => self.0 = Arc::new(fresh(&self.0, |to, from| to.iter_mut().zip(from).for_each(|(a, b)| *a = f(*b)))),
        }
    }
}

const BLOCK: usize = 1 << 14;

/// New samples written block by block from `from`, on every core.
fn fresh(from: &[f32], write: impl Fn(&mut [f32], &[f32]) + Sync) -> Vec<f32> {
    let mut out = vec![0.0f32; from.len()];
    out.par_chunks_mut(BLOCK).zip(from.par_chunks(BLOCK)).for_each(|(a, b)| write(a, b));
    out
}

fn copy(from: &[f32]) -> Vec<f32> {
    if from.len() <= 4 * BLOCK { from.to_vec() } else { fresh(from, |to, from| to.copy_from_slice(from)) }
}

impl FromIterator<f32> for Samples {
    fn from_iter<T: IntoIterator<Item = f32>>(values: T) -> Self {
        values.into_iter().collect::<Vec<_>>().into()
    }
}

impl From<Vec<f32>> for Samples {
    fn from(v: Vec<f32>) -> Self {
        Self(Arc::new(v))
    }
}

impl Deref for Samples {
    type Target = Vec<f32>;
    fn deref(&self) -> &Vec<f32> {
        &self.0
    }
}

impl DerefMut for Samples {
    fn deref_mut(&mut self) -> &mut Vec<f32> {
        if Arc::get_mut(&mut self.0).is_none() {
            self.0 = Arc::new(copy(&self.0));
        }
        Arc::make_mut(&mut self.0)
    }
}

impl PartialEq for Samples {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl PartialEq<Vec<f32>> for Samples {
    fn eq(&self, other: &Vec<f32>) -> bool {
        **self == *other
    }
}

impl std::fmt::Debug for Samples {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl<'a> IntoIterator for &'a Samples {
    type Item = &'a f32;
    type IntoIter = std::slice::Iter<'a, f32>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_never_reaches_the_other_copies() {
        for n in [10usize, 5 * BLOCK + 3] {
            let v: Vec<f32> = (0..n).map(|i| i as f32).collect();
            let mut a = Samples::from(v.clone());
            let b = a.clone();
            assert!(a.is_shared() && a.id() == b.id());
            a[3] = -1.0;
            assert!(!a.is_shared() && a.id() != b.id());
            assert_eq!((a[3], a[4], b[3]), (-1.0, 4.0, 3.0));
            let c = b.clone();
            let mut d = b.clone();
            d.map(|v| v + 1.0);
            assert!(d.iter().zip(&v).all(|(x, y)| *x == y + 1.0));
            let (held, before) = (d.id(), d[5]);
            d.map(|v| v * 2.0);
            assert_eq!((d.id(), d[5]), (held, before * 2.0), "alone, it changes in place");
            assert_eq!(c, v);
            assert_eq!(c.into_vec(), v);
            assert_eq!(b.into_vec(), v);
        }
    }
}
