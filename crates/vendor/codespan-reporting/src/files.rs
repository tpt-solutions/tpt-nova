//! Source files and byte-offset to line/column lookup.

use std::fmt;
use std::ops::Range;

/// Errors from looking up a file, line, or byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No file with this id.
    FileMissing,
    /// A byte index past the end of the file.
    IndexTooLarge { given: usize, max: usize },
    /// A line index past the last line.
    LineTooLarge { given: usize, max: usize },
    /// A byte index inside a UTF-8 character.
    InvalidCharBoundary { given: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::FileMissing => write!(f, "file missing"),
            Error::IndexTooLarge { given, max } => {
                write!(f, "byte index {given} is out of range (max {max})")
            }
            Error::LineTooLarge { given, max } => {
                write!(f, "line index {given} is out of range (max {max})")
            }
            Error::InvalidCharBoundary { given } => {
                write!(f, "byte index {given} is inside a character")
            }
        }
    }
}

impl std::error::Error for Error {}

/// A source of named files that diagnostics can point into.
pub trait Files<'a> {
    type FileId: Copy + PartialEq;
    type Name: fmt::Display;
    type Source: AsRef<str>;

    fn name(&'a self, id: Self::FileId) -> Result<Self::Name, Error>;
    fn source(&'a self, id: Self::FileId) -> Result<Self::Source, Error>;
    /// The zero-based line containing byte `byte_index`.
    fn line_index(&'a self, id: Self::FileId, byte_index: usize) -> Result<usize, Error>;
    /// The byte range of zero-based line `line_index`, including its line ending.
    fn line_range(&'a self, id: Self::FileId, line_index: usize) -> Result<Range<usize>, Error>;
}

/// One file held in memory. Its file id is `()`.
#[derive(Debug, Clone)]
pub struct SimpleFile<Name, Source> {
    name: Name,
    source: Source,
    line_starts: Vec<usize>,
}

impl<Name: fmt::Display, Source: AsRef<str>> SimpleFile<Name, Source> {
    pub fn new(name: Name, source: Source) -> Self {
        let text = source.as_ref();
        let mut line_starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        SimpleFile {
            name,
            source,
            line_starts,
        }
    }
}

impl<'a, Name: fmt::Display + 'a, Source: AsRef<str> + 'a> Files<'a> for SimpleFile<Name, Source> {
    type FileId = ();
    type Name = &'a Name;
    type Source = &'a str;

    fn name(&'a self, _: ()) -> Result<&'a Name, Error> {
        Ok(&self.name)
    }

    fn source(&'a self, _: ()) -> Result<&'a str, Error> {
        Ok(self.source.as_ref())
    }

    fn line_index(&'a self, _: (), byte_index: usize) -> Result<usize, Error> {
        let len = self.source.as_ref().len();
        if byte_index > len {
            return Err(Error::IndexTooLarge {
                given: byte_index,
                max: len,
            });
        }
        Ok(match self.line_starts.binary_search(&byte_index) {
            Ok(line) => line,
            Err(next) => next - 1,
        })
    }

    fn line_range(&'a self, _: (), line_index: usize) -> Result<Range<usize>, Error> {
        let text_len = self.source.as_ref().len();
        let start = *self
            .line_starts
            .get(line_index)
            .ok_or(Error::LineTooLarge {
                given: line_index,
                max: self.line_starts.len() - 1,
            })?;
        let end = self
            .line_starts
            .get(line_index + 1)
            .copied()
            .unwrap_or(text_len);
        Ok(start..end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_bytes_to_lines() {
        let f = SimpleFile::new("a.wgsl", "ab\ncd\n");
        assert_eq!(f.line_index((), 0).unwrap(), 0);
        assert_eq!(f.line_index((), 3).unwrap(), 1);
        assert_eq!(f.line_range((), 1).unwrap(), 3..6);
        assert!(matches!(
            f.line_index((), 100),
            Err(Error::IndexTooLarge { .. })
        ));
    }
}
