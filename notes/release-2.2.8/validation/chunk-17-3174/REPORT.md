# Validation: #3185 (#3174 C337), merged as 5f2833b8, compared with base 821877b7

The validator was Sonnet. The steward spot-checked the LSP diagnostics on a CRLF, UTF-8 and emoji edge file (identical between the two builds) and the `tcl symbols` nondeterminism.

**Verdict: PASS** for the speed-up and the CLI output. The LSP hover and definition comparison over the edge files did not finish.

## Performance
CPU seconds for `tcl diag`, debug builds, median of 3 alternating runs:

| File | Base | Merged | Change |
| --- | --- | --- | --- |
| httpd | 8.88 | 7.41 | -17% |
| clay | 21.27 | 19.48 | -8% |
| tool | 14.35 | 12.39 | -14% |
| practcl (tcl9.0) | 86.07 | 57.33 | -33% |

- LSP first diagnostics on httpd: merged is about 3–5 s faster, and the output is byte-identical.
- The results agree with chunk 17's replay.

## Equivalence
- `tcl diag --json`, exit status and `tcl symbols` agree on 262 of 263 files. The files are 246 from tcllib and tests, plus 17 hand-crafted edge cases: CRLF, a lone `\r`, BOM, invalid UTF-8, emoji and CJK, tabs, multi-line words, and unterminated words at EOF.
- The one exception, `doctools/api.tcl`, is in `tcl symbols` only. The output order changes from run to run on both binaries, which predates this PR. It is filed as #3192 (C350).
- There are no panics.

### Steward follow-up on 20 December

Merge `5f2833b855e537b7b731caa0bee8540f604ac757` is an ancestor of the replay build `fdeecbe762` and has the same tree as PR head `145898901cbf94157e73a673a1f6c64efc788e39`. CI and Performance passed on that head. Exact review found no findings and GitHub showed zero review threads. GitHub auto-closed #3174 at merge and the owner subsequently posted the clean merge replay. The scoped finding remains verified. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50295137006) · [Performance](https://github.com/bitwisecook/tcl-lsp/actions/runs/50295136804) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3185#issuecomment-7838201520) · [Merged replay](https://github.com/bitwisecook/tcl-lsp/issues/3174#issuecomment-7842741591)

A fresh LSP spot check on `fdeecbe762` with the archived g8 TclOO fixture queried `Foo` at zero-based 5:5. Definition returned 2:21–2:24 and hover returned `oo::class create ::ns::Foo` with method `m`. The original 17-case independent edge fixtures, query positions and expected responses are absent from the audit history examined. The 106-file owner logs are a separate corpus. Q00.12 remains open for the original artifacts or their handoff. [g8 fixture](../chunk-01-1956/fixtures/p2/g8-oo-class-create-ns/f.tcl) · [Definition](steward-g8-definition.json) · [Hover](steward-g8-hover.json)

### Representative edge-position replay

Fresh LSP on `fdeecbe762` passed eight hover and definition requests across four new independent fixtures. The fixtures cover an ASCII control, CRLF with an astral emoji, CJK and tab, BOM with a multiline word, and a valid call before an unterminated EOF quote. Definition results matched each exact zero-based UTF-16 declaration span and hover returned the same canonical procedure signature in every fixture. The fixture bytes and expected and actual values are recorded together. The replay used `tcl_probe.py lsp` with `--language-id tcl8.6 --require-fresh --json` and the fresh server for that revision. [Fixture and result records](steward-edge-probes.json)

The owner's clean #3185 merge comparison covers definition and references, diagnostics and document symbols on its separate corpus. Product tests cover definition after a multibyte prefix and recovery with CRLF or malformed EOF. The fresh spot checks add hover at representative source positions. The original 17 fixtures and exact before/after comparison remain absent. Lone CR, invalid UTF-8 transport and lookups inside malformed words remain outside these spot checks. Q00.12 remains open for the original artifact handoff.
