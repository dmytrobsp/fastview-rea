//! The values of a record, shared by its copies.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// A `Vec` whose copies are one until either is changed: a copy of a record (for its flags, for the history, for a save on
/// another thread) costs no memory for the samples it leaves as they are (#596). Changing one that is shared copies it
/// first, so nobody else sees the change.
pub struct Series<T>(Arc<Vec<T>>);

impl<T> Series<T> {
    /// Whether the two are the same values in memory, not only equal ones.
    pub fn is_shared_with(&self, other: &Series<T>) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> Clone for Series<T> {
    fn clone(&self) -> Self {
        Series(self.0.clone())
    }
}

impl<T> Default for Series<T> {
    fn default() -> Self {
        Series(Arc::new(Vec::new()))
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Series<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl<T> Deref for Series<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}

impl<T: Clone> DerefMut for Series<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        Arc::make_mut(&mut self.0)
    }
}

impl<T> From<Vec<T>> for Series<T> {
    fn from(v: Vec<T>) -> Self {
        Series(Arc::new(v))
    }
}

impl<T: Clone> From<Series<T>> for Vec<T> {
    fn from(s: Series<T>) -> Self {
        Arc::unwrap_or_clone(s.0)
    }
}

impl<T> FromIterator<T> for Series<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Vec::from_iter(iter).into()
    }
}

impl<'a, T> IntoIterator for &'a Series<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut Series<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl<T: PartialEq> PartialEq for Series<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T: PartialEq> PartialEq<Vec<T>> for Series<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        *self.0 == *other
    }
}

impl<T: PartialEq> PartialEq<Series<T>> for Vec<T> {
    fn eq(&self, other: &Series<T>) -> bool {
        *self == *other.0
    }
}

impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for Series<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        *self.0 == *other
    }
}

impl<T: PartialEq> PartialEq<[T]> for Series<T> {
    fn eq(&self, other: &[T]) -> bool {
        **self.0 == *other
    }
}

impl<T: PartialEq> PartialEq<&[T]> for Series<T> {
    fn eq(&self, other: &&[T]) -> bool {
        *self.0 == **other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy is the same values until one of the two is changed, and then only that one changes.
    #[test]
    fn a_change_is_seen_in_one_copy_only() {
        let a: Series<i32> = vec![1, 2, 3].into();
        let mut b = a.clone();
        assert!(a.is_shared_with(&b) && a == b);
        b[1] = 7;
        assert!(!a.is_shared_with(&b));
        assert_eq!((a, b), (vec![1, 2, 3].into(), vec![1, 7, 3].into()));
    }
}
