//! Plain-text rendering of diagnostics.

use std::io;

use crate::diagnostic::{Diagnostic, LabelStyle};
use crate::files::{Error, Files};

/// Layout options. Only the defaults are used by naga.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Columns a tab counts as when placing carets.
    pub tab_width: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config { tab_width: 4 }
    }
}

/// Terminal colour support, in the shape of the `termcolor` crate's API. This
/// renderer never emits colour, so `set_color` and `reset` are no-ops.
pub mod termcolor {
    use std::io::{self, Write};

    /// A colour specification. Ignored by this renderer.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct ColorSpec;

    /// A writer that may support colour.
    pub trait WriteColor: Write {
        fn supports_color(&self) -> bool {
            false
        }
        fn set_color(&mut self, _spec: &ColorSpec) -> io::Result<()> {
            Ok(())
        }
        fn reset(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A writer that never emits colour.
    #[derive(Debug, Clone, Default)]
    pub struct NoColor<W> {
        inner: W,
    }

    impl<W: Write> NoColor<W> {
        pub const fn new(inner: W) -> Self {
            NoColor { inner }
        }

        pub fn into_inner(self) -> W {
            self.inner
        }

        pub fn get_ref(&self) -> &W {
            &self.inner
        }
    }

    impl<W: Write> Write for NoColor<W> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.inner.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.inner.flush()
        }
    }

    impl<W: Write> WriteColor for NoColor<W> {}

    /// Whether to use colour on a stream.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ColorChoice {
        Always,
        Never,
        Auto,
    }

    /// Standard error, as a `WriteColor`.
    pub struct StandardStream;

    impl StandardStream {
        /// Colour is never used, so the choice is ignored.
        pub fn stderr(_choice: ColorChoice) -> Self {
            StandardStream
        }

        pub fn lock(&self) -> NoColor<io::StderrLock<'static>> {
            NoColor::new(io::stderr().lock())
        }
    }

    impl Write for StandardStream {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            io::stderr().write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            io::stderr().flush()
        }
    }

    impl WriteColor for StandardStream {}
}

/// Render `diagnostic` to `writer` as plain text.
pub fn emit_to_io_write<'files, F, W>(
    writer: &mut W,
    config: &Config,
    files: &'files F,
    diagnostic: &Diagnostic<F::FileId>,
) -> Result<(), Error>
where
    F: Files<'files> + ?Sized,
    W: io::Write + ?Sized,
{
    let text = render(config, files, diagnostic)?;
    writer
        .write_all(text.as_bytes())
        .map_err(|_| Error::FileMissing)
}

/// Same as [`emit_to_io_write`], for a `WriteColor` writer (colour is not used).
pub fn emit_to_write_style<'files, F, W>(
    writer: &mut W,
    config: &Config,
    files: &'files F,
    diagnostic: &Diagnostic<F::FileId>,
) -> Result<(), Error>
where
    F: Files<'files> + ?Sized,
    W: termcolor::WriteColor + ?Sized,
{
    let text = render(config, files, diagnostic)?;
    writer
        .write_all(text.as_bytes())
        .map_err(|_| Error::FileMissing)
}

/// Render `diagnostic` by appending it to `writer`.
pub fn emit_to_string<'files, F>(
    writer: &mut String,
    config: &Config,
    files: &'files F,
    diagnostic: &Diagnostic<F::FileId>,
) -> Result<(), Error>
where
    F: Files<'files> + ?Sized,
{
    let text = render(config, files, diagnostic)?;
    writer.push_str(&text);
    Ok(())
}

use std::fmt::Write as _;

fn render<'files, F>(
    config: &Config,
    files: &'files F,
    diagnostic: &Diagnostic<F::FileId>,
) -> Result<String, Error>
where
    F: Files<'files> + ?Sized,
{
    let mut out = String::new();
    let header = match &diagnostic.code {
        Some(code) => format!(
            "{}[{}]: {}",
            diagnostic.severity.name(),
            code,
            diagnostic.message
        ),
        None => format!("{}: {}", diagnostic.severity.name(), diagnostic.message),
    };
    out.push_str(&header);
    out.push('\n');

    for label in &diagnostic.labels {
        let name = files.name(label.file_id)?;
        let source_owned = files.source(label.file_id)?;
        let source = source_owned.as_ref();
        let start = label.range.start.min(source.len());
        let end = label.range.end.clamp(start, source.len());
        let line_index = files.line_index(label.file_id, start)?;
        let line_range = files.line_range(label.file_id, line_index)?;
        let line_text = source
            .get(line_range.clone())
            .unwrap_or("")
            .trim_end_matches(['\n', '\r']);
        let column = source
            .get(line_range.start..start)
            .map_or(0, |s| s.chars().count());
        let caret_end = end.min(line_range.start + line_text.len());
        let caret_len = source
            .get(start..caret_end.max(start))
            .map_or(1, |s| s.chars().count().max(1));
        let line_no = (line_index + 1).to_string();
        let pad = " ".repeat(line_no.len());
        let caret_char = match label.style {
            LabelStyle::Primary => '^',
            LabelStyle::Secondary => '-',
        };
        let expanded: String = line_text
            .chars()
            .map(|c| {
                if c == '\t' {
                    " ".repeat(config.tab_width)
                } else {
                    c.to_string()
                }
            })
            .collect();
        let tab_offset = line_text
            .chars()
            .take(column)
            .map(|c| if c == '\t' { config.tab_width } else { 1 })
            .sum::<usize>();

        let _ = writeln!(out, "{pad}--> {name}:{}:{}", line_index + 1, column + 1);
        let _ = writeln!(out, "{pad} |");
        let _ = writeln!(out, "{line_no} | {expanded}");
        let caret_line = format!(
            "{}{}",
            " ".repeat(tab_offset),
            caret_char.to_string().repeat(caret_len)
        );
        if label.message.is_empty() {
            let _ = writeln!(out, "{pad} | {caret_line}");
        } else {
            let _ = writeln!(out, "{pad} | {caret_line} {}", label.message);
        }
    }

    for note in &diagnostic.notes {
        let _ = writeln!(out, "  = note: {note}");
    }
    if !diagnostic.labels.is_empty() || !diagnostic.notes.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::{Diagnostic, Label};
    use crate::files::SimpleFile;

    #[test]
    fn renders_message_location_and_carets() {
        let file = SimpleFile::new("shader.wgsl", "let x = 1;\nlet y = bad;\n");
        let diagnostic = Diagnostic::error()
            .with_message("unknown name")
            .with_labels(vec![Label::primary((), 19..22).with_message("here")])
            .with_notes(vec!["check spelling".into()]);
        let mut text = String::new();
        emit_to_string(&mut text, &Config::default(), &file, &diagnostic).unwrap();
        assert!(text.starts_with("error: unknown name\n"), "{text}");
        assert!(text.contains("--> shader.wgsl:2:9"), "{text}");
        assert!(text.contains("2 | let y = bad;"), "{text}");
        assert!(text.contains("^^^ here"), "{text}");
        assert!(text.contains("= note: check spelling"), "{text}");
    }

    #[test]
    fn io_and_colour_writers_emit_the_same_text() {
        let file = SimpleFile::new("f", "abc\n");
        let d = Diagnostic::warning().with_message("w");
        let mut a = Vec::new();
        emit_to_io_write(&mut a, &Config::default(), &file, &d).unwrap();
        let mut b = termcolor::NoColor::new(Vec::new());
        emit_to_write_style(&mut b, &Config::default(), &file, &d).unwrap();
        assert_eq!(a, b.into_inner());
    }
}
