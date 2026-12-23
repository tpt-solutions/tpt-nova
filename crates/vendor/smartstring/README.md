# smartstring (in-house replacement)

Replaces the MPL-2.0 `smartstring` crate, which `rhai` pulls in unconditionally. It is
patched into the workspace with `[patch.crates-io]`, so rhai uses this copy.

It keeps the upstream names rhai uses: `SmartString<Mode>`, the `LazyCompact`, `Compact`,
and `Boxed` modes, and `alias::String`. It stores a heap `String`, so it has no inline
optimisation. Rhai's behaviour does not depend on that.
