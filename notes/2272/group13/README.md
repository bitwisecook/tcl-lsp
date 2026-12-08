# #2272 — group 13 evidence

Base: origin/rust 0f9271d8. Branch `claude/group13-2272`.

Scan (words of the leading comment block, comment markers dropped, must contain the three
AGPL paragraphs) over tracked `.rs` with an `AGPL-3.0-or-later` SPDX line, excluding the gate's
exempt paths: 99 files fail on current rust (88 at audit time; new files copied the short
form). Shapes: 39 title+copyright+`//`+SPDX; 34 title+copyright+SPDX; 17+2+1 with only the
first paragraph; 3 missing only the last; 1 with a /tcl-lsp copyright URL; 2 tcloo examples
with a descriptive title and no copyright line.

`cargo xtask licence-headers` on rust today accepts all 99 (it only asks for an SPDX line).

Archived draft review: `patches/2272/candidate.patch` (base 559c1d2a, 89 files, never run)
— the gate logic is kept in substance (Rust under AGPL must contain the notice words in the
leading block); the per-file repairs are stale (11 newer files missing), so the repair was
redone by script on current rust, keeping each file's own title and copyright lines.

Separate finding, out of #2272's Rust scope: 116 non-Rust AGPL files (sh 45, ts 19, js 13,
kt 12, mjs 11, py 7, pyi 5, css 4) also carry a truncated notice; CONTRIBUTING asks for the
full notice on all of them.
