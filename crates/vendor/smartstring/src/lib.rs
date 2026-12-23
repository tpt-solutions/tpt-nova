//! In-house replacement for `smartstring`. See `README.md`.

use std::borrow::{Borrow, BorrowMut};
use std::fmt::{self, Display};
use std::hash::{Hash, Hasher};
use std::iter::FromIterator;
use std::marker::PhantomData;
use std::ops::{Add, AddAssign, Deref, DerefMut};

/// Storage-mode marker, as in upstream. All modes here store a heap `String`.
pub trait SmartStringMode {}

/// Upstream's default mode. Here it is only a marker.
#[derive(Debug, Clone, Copy, Default)]
pub struct LazyCompact;
/// Upstream's compact mode. Here it is only a marker.
#[derive(Debug, Clone, Copy, Default)]
pub struct Compact;
/// Upstream's boxed mode. Here it is only a marker.
#[derive(Debug, Clone, Copy, Default)]
pub struct Boxed;

impl SmartStringMode for LazyCompact {}
impl SmartStringMode for Compact {}
impl SmartStringMode for Boxed {}

/// Type aliases with upstream's names.
pub mod alias {
    /// A `String` in the default mode.
    pub type String = super::SmartString<super::LazyCompact>;
}

/// A growable string with a mode marker. Behaves like `String`.
pub struct SmartString<Mode: SmartStringMode = LazyCompact> {
    inner: String,
    _mode: PhantomData<Mode>,
}

impl<Mode: SmartStringMode> SmartString<Mode> {
    pub fn new() -> Self {
        Self::new_const()
    }

    /// `const` constructor, as upstream provides for rhai's static uses.
    pub const fn new_const() -> Self {
        SmartString {
            inner: String::new(),
            _mode: PhantomData,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        SmartString {
            inner: String::with_capacity(capacity),
            _mode: PhantomData,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.inner
    }

    pub fn as_mut_str(&mut self) -> &mut str {
        &mut self.inner
    }

    pub fn into_string(self) -> String {
        self.inner
    }

    pub fn push(&mut self, ch: char) {
        self.inner.push(ch);
    }

    pub fn push_str(&mut self, s: &str) {
        self.inner.push_str(s);
    }

    pub fn pop(&mut self) -> Option<char> {
        self.inner.pop()
    }

    pub fn insert(&mut self, idx: usize, ch: char) {
        self.inner.insert(idx, ch);
    }

    pub fn insert_str(&mut self, idx: usize, s: &str) {
        self.inner.insert_str(idx, s);
    }

    pub fn truncate(&mut self, len: usize) {
        self.inner.truncate(len);
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }

    pub fn reserve(&mut self, additional: usize) {
        self.inner.reserve(additional);
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.inner.capacity()
    }
}

impl<Mode: SmartStringMode> Default for SmartString<Mode> {
    fn default() -> Self {
        Self::new_const()
    }
}

impl<Mode: SmartStringMode> Clone for SmartString<Mode> {
    fn clone(&self) -> Self {
        SmartString {
            inner: self.inner.clone(),
            _mode: PhantomData,
        }
    }
}

impl<Mode: SmartStringMode> Deref for SmartString<Mode> {
    type Target = str;
    fn deref(&self) -> &str {
        &self.inner
    }
}

impl<Mode: SmartStringMode> DerefMut for SmartString<Mode> {
    fn deref_mut(&mut self) -> &mut str {
        &mut self.inner
    }
}

impl<Mode: SmartStringMode> AsRef<str> for SmartString<Mode> {
    fn as_ref(&self) -> &str {
        &self.inner
    }
}

impl<Mode: SmartStringMode> AsMut<str> for SmartString<Mode> {
    fn as_mut(&mut self) -> &mut str {
        &mut self.inner
    }
}

impl<Mode: SmartStringMode> Borrow<str> for SmartString<Mode> {
    fn borrow(&self) -> &str {
        &self.inner
    }
}

impl<Mode: SmartStringMode> BorrowMut<str> for SmartString<Mode> {
    fn borrow_mut(&mut self) -> &mut str {
        &mut self.inner
    }
}

impl<Mode: SmartStringMode> Display for SmartString<Mode> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.inner, f)
    }
}

impl<Mode: SmartStringMode> fmt::Debug for SmartString<Mode> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.inner, f)
    }
}

impl<Mode: SmartStringMode> fmt::Write for SmartString<Mode> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.inner.write_str(s)
    }
    fn write_char(&mut self, c: char) -> fmt::Result {
        self.inner.write_char(c)
    }
}

impl<Mode: SmartStringMode> Hash for SmartString<Mode> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Hash as str, so a SmartString and a &str with the same text hash alike, as `Borrow<str>` requires.
        self.inner.as_str().hash(state);
    }
}

impl<Mode: SmartStringMode> PartialEq for SmartString<Mode> {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl<Mode: SmartStringMode> Eq for SmartString<Mode> {}

impl<Mode: SmartStringMode> PartialOrd for SmartString<Mode> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<Mode: SmartStringMode> Ord for SmartString<Mode> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.inner.cmp(&other.inner)
    }
}

impl<Mode: SmartStringMode> PartialEq<str> for SmartString<Mode> {
    fn eq(&self, other: &str) -> bool {
        self.inner == other
    }
}

impl<Mode: SmartStringMode> PartialEq<&str> for SmartString<Mode> {
    fn eq(&self, other: &&str) -> bool {
        self.inner == *other
    }
}

impl<Mode: SmartStringMode> PartialEq<String> for SmartString<Mode> {
    fn eq(&self, other: &String) -> bool {
        &self.inner == other
    }
}

impl<Mode: SmartStringMode> PartialEq<SmartString<Mode>> for str {
    fn eq(&self, other: &SmartString<Mode>) -> bool {
        self == other.inner
    }
}

impl<Mode: SmartStringMode> PartialEq<SmartString<Mode>> for &str {
    fn eq(&self, other: &SmartString<Mode>) -> bool {
        *self == other.inner
    }
}

impl<Mode: SmartStringMode> From<&str> for SmartString<Mode> {
    fn from(s: &str) -> Self {
        SmartString {
            inner: s.to_owned(),
            _mode: PhantomData,
        }
    }
}

impl<Mode: SmartStringMode> From<&String> for SmartString<Mode> {
    fn from(s: &String) -> Self {
        SmartString::from(s.as_str())
    }
}

impl<Mode: SmartStringMode> From<String> for SmartString<Mode> {
    fn from(inner: String) -> Self {
        SmartString {
            inner,
            _mode: PhantomData,
        }
    }
}

impl<Mode: SmartStringMode> From<char> for SmartString<Mode> {
    fn from(c: char) -> Self {
        SmartString::from(c.to_string())
    }
}

impl<Mode: SmartStringMode> From<Box<str>> for SmartString<Mode> {
    fn from(s: Box<str>) -> Self {
        SmartString::from(s.into_string())
    }
}

impl<Mode: SmartStringMode> From<SmartString<Mode>> for String {
    fn from(s: SmartString<Mode>) -> String {
        s.inner
    }
}

impl<Mode: SmartStringMode> FromIterator<char> for SmartString<Mode> {
    fn from_iter<I: IntoIterator<Item = char>>(iter: I) -> Self {
        SmartString::from(iter.into_iter().collect::<String>())
    }
}

impl<Mode: SmartStringMode> FromIterator<String> for SmartString<Mode> {
    fn from_iter<I: IntoIterator<Item = String>>(iter: I) -> Self {
        SmartString::from(iter.into_iter().collect::<String>())
    }
}

impl<Mode: SmartStringMode> FromIterator<SmartString<Mode>> for SmartString<Mode> {
    fn from_iter<I: IntoIterator<Item = SmartString<Mode>>>(iter: I) -> Self {
        SmartString::from(iter.into_iter().map(|s| s.inner).collect::<String>())
    }
}

impl<'a, Mode: SmartStringMode> FromIterator<&'a str> for SmartString<Mode> {
    fn from_iter<I: IntoIterator<Item = &'a str>>(iter: I) -> Self {
        SmartString::from(iter.into_iter().collect::<String>())
    }
}

impl<Mode: SmartStringMode> Extend<char> for SmartString<Mode> {
    fn extend<I: IntoIterator<Item = char>>(&mut self, iter: I) {
        self.inner.extend(iter);
    }
}

impl<'a, Mode: SmartStringMode> Extend<&'a char> for SmartString<Mode> {
    fn extend<I: IntoIterator<Item = &'a char>>(&mut self, iter: I) {
        self.inner.extend(iter);
    }
}

impl<Mode: SmartStringMode> Extend<String> for SmartString<Mode> {
    fn extend<I: IntoIterator<Item = String>>(&mut self, iter: I) {
        self.inner.extend(iter);
    }
}

impl<'a, Mode: SmartStringMode> Extend<&'a str> for SmartString<Mode> {
    fn extend<I: IntoIterator<Item = &'a str>>(&mut self, iter: I) {
        self.inner.extend(iter);
    }
}

impl<Mode: SmartStringMode> Add<&str> for SmartString<Mode> {
    type Output = SmartString<Mode>;
    fn add(mut self, rhs: &str) -> SmartString<Mode> {
        self.inner.push_str(rhs);
        self
    }
}

impl<Mode: SmartStringMode> AddAssign<&str> for SmartString<Mode> {
    fn add_assign(&mut self, rhs: &str) {
        self.inner.push_str(rhs);
    }
}

#[cfg(feature = "serde")]
impl<Mode: SmartStringMode> serde::Serialize for SmartString<Mode> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.inner)
    }
}

#[cfg(feature = "serde")]
impl<'de, Mode: SmartStringMode> serde::Deserialize<'de> for SmartString<Mode> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(SmartString::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn behaves_like_a_string() {
        let mut s: alias::String = SmartString::new_const();
        s.push_str("ab");
        s.push('c');
        assert_eq!(s.as_str(), "abc");
        assert_eq!(s.len(), 3);
        assert_eq!(&*s, "abc");
        assert_eq!(s.pop(), Some('c'));
        assert_eq!(format!("{s}"), "ab");
    }

    #[test]
    fn hashes_and_compares_like_str() {
        let mut set: HashSet<SmartString> = HashSet::new();
        set.insert(SmartString::from("x"));
        assert!(set.contains("x"));
        assert_eq!(SmartString::<LazyCompact>::from("q"), "q");
    }

    #[test]
    fn converts_both_ways() {
        let s: SmartString = "hi".into();
        let owned: String = s.into();
        assert_eq!(owned, "hi");
        let c: SmartString = 'z'.into();
        assert_eq!(c.as_str(), "z");
    }
}
