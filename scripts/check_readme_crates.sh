#!/usr/bin/env bash
#
# check_readme_crates.sh — fail if a workspace member is missing from README.md.
#
# Every crate listed in the root Cargo.toml's [workspace] `members` array must
# appear as a backticked name in README.md's crate table. This catches a new
# crate that was added to the workspace without a README row. It does not catch
# semantic drift (a row whose description is wrong).
#
# Usage:
#   ./scripts/check_readme_crates.sh            # from anywhere inside the repo

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cargo_toml="$repo_root/Cargo.toml"
readme="$repo_root/README.md"

# Extract the members array: take lines between `members = [` and the closing `]`,
# keep the quoted paths, and reduce each to its final path component.
members="$(awk '
    /^members = \[/ { inside = 1; next }
    inside && /^\]/ { inside = 0 }
    inside { print }
' "$cargo_toml" | grep -oE '"[^"]+"' | tr -d '"' | sed 's|.*/||')"

if [ -z "$members" ]; then
    echo "error: no workspace members found in $cargo_toml" >&2
    exit 1
fi

missing=0
while IFS= read -r crate; do
    if ! grep -qF "\`$crate\`" "$readme"; then
        echo "missing from README.md crate table: $crate" >&2
        missing=1
    fi
done <<< "$members"

if [ "$missing" -ne 0 ]; then
    exit 1
fi

count="$(printf '%s\n' "$members" | wc -l | tr -d ' ')"
echo "ok: all $count workspace members appear in README.md"
