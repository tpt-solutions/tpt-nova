//! Diagnostics: a message, a severity, and labels that point into files.

use std::ops::Range;

/// How serious a diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Bug,
    Error,
    Warning,
    Note,
    Help,
}

impl Severity {
    /// The lowercase name printed before the message.
    pub fn name(self) -> &'static str {
        match self {
            Severity::Bug => "bug",
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
            Severity::Help => "help",
        }
    }
}

/// Whether a label is the main location or a supporting one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LabelStyle {
    Primary,
    Secondary,
}

/// A span in one file, with an optional message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label<FileId> {
    pub style: LabelStyle,
    pub file_id: FileId,
    pub range: Range<usize>,
    pub message: String,
}

impl<FileId> Label<FileId> {
    pub fn new(style: LabelStyle, file_id: FileId, range: impl Into<Range<usize>>) -> Self {
        Label {
            style,
            file_id,
            range: range.into(),
            message: String::new(),
        }
    }

    pub fn primary(file_id: FileId, range: impl Into<Range<usize>>) -> Self {
        Label::new(LabelStyle::Primary, file_id, range)
    }

    pub fn secondary(file_id: FileId, range: impl Into<Range<usize>>) -> Self {
        Label::new(LabelStyle::Secondary, file_id, range)
    }

    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }
}

/// A message with its labels and notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic<FileId> {
    pub severity: Severity,
    pub code: Option<String>,
    pub message: String,
    pub labels: Vec<Label<FileId>>,
    pub notes: Vec<String>,
}

impl<FileId> Diagnostic<FileId> {
    pub fn new(severity: Severity) -> Self {
        Diagnostic {
            severity,
            code: None,
            message: String::new(),
            labels: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn bug() -> Self {
        Self::new(Severity::Bug)
    }

    pub fn error() -> Self {
        Self::new(Severity::Error)
    }

    pub fn warning() -> Self {
        Self::new(Severity::Warning)
    }

    pub fn note() -> Self {
        Self::new(Severity::Note)
    }

    pub fn help() -> Self {
        Self::new(Severity::Help)
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    pub fn with_labels(mut self, labels: Vec<Label<FileId>>) -> Self {
        self.labels = labels;
        self
    }

    pub fn with_notes(mut self, notes: Vec<String>) -> Self {
        self.notes = notes;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_diagnostic() {
        let d = Diagnostic::error()
            .with_message("bad")
            .with_labels(vec![Label::primary((), 1..3).with_message("here")])
            .with_notes(vec!["why".into()]);
        assert_eq!(d.severity.name(), "error");
        assert_eq!(d.labels[0].message, "here");
        assert_eq!(d.notes, vec!["why".to_string()]);
    }
}
