# codespan-reporting (in-house replacement)

Replaces the Apache-2.0 `codespan-reporting` crate, which `naga` depends on unconditionally.
It is patched into the workspace with `[patch.crates-io]`.

It keeps the API that naga uses: `files::{Files, SimpleFile, Error}`,
`diagnostic::{Diagnostic, Label, Severity}`, and `term::{Config, emit_to_string,
emit_to_io_write, emit_to_write_style}`, plus `term::termcolor::{WriteColor, NoColor,
StandardStream, ColorChoice}`.

The renderer writes plain text, with no colour. Shader errors print with their line,
column, and carets. Only the error output format differs from upstream.
