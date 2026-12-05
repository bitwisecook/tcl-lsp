---
name: tcl-probe
description: >
  Use whenever you check what the analyser or the LSP server does: reading
  `tcl diag` output, asking "does it flag this?", confirming a diagnostic,
  reference, rename, code lens, code action, hover or definition, writing a repro, or
  verifying (or filing) a bug report. Reads `tcl diag --json` and raw LSP
  JSON only, labels every position 0- or 1-based, names the binary and its
  mtime, proves empty results are real, and puts tclsh's verdict beside the
  analyser's. Declarative TOML cases give PASS/FAIL with a precise diff.
allowed-tools: Bash, Read
---

# Tcl probe

Deterministic answers to "what does the analyser / server say about this
code?". It exists because agents misread results: a regex over `tcl diag`'s
human text silently dropped every `error` (the text pads severity to seven
columns, `error   E003`), 1-based CLI columns were mixed with 0-based LSP
ones, an empty references list was reported as "no references", unresolved
lens titles were counted, and a stale cached binary answered for code it had
never seen.

Run from the repo root (Python 3.11+, standard library only):

```bash
python3 .claude/skills/tcl-probe/tcl_probe.py diag  FILE... [options]
python3 .claude/skills/tcl-probe/tcl_probe.py lsp   OP FILE [LINE0 COL0 | --at NEEDLE]
python3 .claude/skills/tcl-probe/tcl_probe.py cases CASEFILE.toml [--only NAME]
```

Every subcommand takes `--json` (machine output; parse that, never the table)
and `--require-fresh`. Exit codes: `0` ok, `1` a case check failed (or
`lsp --strict` saw lens/references disagree), `2` the probe could not get a
trustworthy answer — missing binary, crash, non-zero exit without JSON,
unparseable or inconsistent JSON, an input missing from the output, a server
that died or never published diagnostics. Exit 2 is never "no results".

## The rules

1. **Always JSON, never regex over text.** Use `tcl diag --json` (this tool
   does) or `tcl_probe.py ... --json`. The text format is for humans; its
   padding and wording change.
2. **Say which base every position is in.** `tcl diag` prints **1-based**
   `line:column`; LSP sends **0-based** `line`/`character`. Both count
   columns in **UTF-16 code units** (the server advertises no
   `positionEncoding`, so the LSP default UTF-16 applies; an astral
   character such as an emoji is two columns). The probe names fields
   `line1`/`col1` and `line0`/`col0`; keep those labels in anything you write.
3. **Prove an empty result is real.** An empty diagnostics list is real only
   when `tcl diag` exited 0 or 1 with valid JSON that contains the file — the
   summary table states it. For references, the server returns *nothing at
   all, not even the declaration* when the cursor is not on a symbol; the
   probe reports that as `NOT_ON_SYMBOL?`, never "0 references". Check
   `position ... on 'word'` in the header to see what the cursor hit.
4. **Count lenses only after `codeLens/resolve`.** Reference-count lenses
   arrive without a title; the probe resolves each one (as an editor does),
   shows the unresolved and resolved titles, parses the count, and
   cross-checks it against Find References with `includeDeclaration: false`.
   `AGREE NO` / `LENS_REFS_DISAGREE` is itself a bug signal.
5. **Check the binary is fresh.** The header prints the binary path, its
   mtime, and the newest file under `rust/`, `specs/`, `Cargo.toml` and
   `Cargo.lock`. `STALE` means the source changed after the build: rebuild
   (`cd rust && cargo build -p tcl-cli -p tcl-lsp-server`) or pass
   `--require-fresh` to make staleness fatal. Never trust a cached MCP server
   or an old `target/release` binary over a fresh `target/debug` one; the
   probe picks the newer of the two and says which. Never `cargo clean`.
6. **Explain a missing diagnostic with `--show-suppressed`.** It lists what
   policy hid (a `# noqa`, a disabled code, the optimiser not running) with
   a reason. If the code is in neither list, the analyser did not compute
   it — for example a second dispatch on the same object in the same file
   can go unflagged after the first. That is a finding, not a filter.
7. **Confirm behaviour claims with tclsh.** `--oracle` runs each file under
   `tclsh8.4 … tclsh9.1` from `TCL_PROBE_TCLSH_DIR`,
   `TCL_LSP_TCL_BIN_DIR`, or `~/.local/bin`, matching the dialect (`auto` →
   8.6; no oracle for non-core dialects) and sets `ok` / the first error
   line beside the diagnostics. The oracle stops at the first error, and
   `ERR_LINE1` is the line of the *top-level* command that raised.

## Quick start

```bash
P=.claude/skills/tcl-probe/tcl_probe.py
# Diagnostics in two dialects, errors only, with the tclsh verdict
python3 $P diag repro.tcl --dialect tcl8.6 --dialect tcl9.0 --severity error --oracle
# Inline snippet; why did W308 not fire?
python3 $P diag --source 'oo::class create C {}; [C new] nosuch' --show-suppressed --code W308
# References from the call `$o m` — the position is found by text, offset 3 into the needle
python3 $P lsp references repro.tcl --at '$o m' --offset 3
# The 2nd occurrence; or a raw 0-based position
python3 $P lsp definition repro.tcl --at 'my m' --nth 2 --offset 3
python3 $P lsp hover repro.tcl 6 3
python3 $P lsp rename repro.tcl --at 'method m' --offset 7 --new-name mm
python3 $P lsp code-lens repro.tcl           # resolved titles + references cross-check
python3 $P lsp symbols repro.tcl
python3 $P lsp diagnostics repro.tcl         # first publish, as used by the VS Code tests
python3 $P lsp diagnostics repro.tcl --settle # latest publish after the workspace settles
python3 $P lsp code-action repro.tcl --at '[incr i]' --select \
    --apply 'Extract into variable' --language-id tcl9.0 --json --require-fresh
python3 $P cases .claude/skills/tcl-probe/examples/tcloo-references.toml
```

`diag` output columns: `FILE DIALECT LINE1:COL1 LINE0:COL0 SEVERITY CODE
MESSAGE`, sorted by file, dialect, position, code. Then one summary row per
file and dialect (`RUN_EXIT`, counts), then the oracle table with a
`VERDICT`: `RUNTIME_ERROR_NO_DIAG` (tclsh fails, no diagnostic),
`DIAG_ERROR_RUNS_OK` (error diagnostic, tclsh is happy), `AGREE (...)`,
`BOTH (...)`, `AGREE_CLEAN`. Flags: `--dialect` (repeatable, one run each),
`--code`, `--severity` (repeatable filters; a positionless suppressed row has
no severity and never matches `--severity`), `--show-suppressed`, `--oracle`,
`--source CODE` (repeatable, `<inline:N>`), `--enable`/`--disable`,
`--tcl-bin`.

`lsp` options: `--at NEEDLE` (first occurrence, `--nth N` is 1-based,
`--offset K` moves K code points into the needle; the column is converted to
UTF-16), `--server-dir` (workspace root, default the file's directory — keep
it small, the scan covers all of it), `--also-open FILE`, `--server-bin`,
`--scan-timeout`, `--new-name`. Diagnostics report the publication mode in
the text output and JSON `result.publish`. The default shows the first
`publishDiagnostics` for the requested file. `--settle` waits for the
workspace scan, an analysis completion for every open file, a quiet period
with no further publications and confirmation that the workspace's diagnostics
workers have finished. Use a rebuilt server with this mode. A timeout is a
probe error.
Locations are `{file (relative to the server
dir), line0, col0, end_line0, end_col0, text}` with the source text under the
range, sorted. References add `status` (`OK`, `NOT_ON_SYMBOL?`,
`DECLARATION_MISSING`), the definition, and `declaration_included`.

For `code-action`, select the whole `--at` needle with `--select`, or supply
`--end LINE0 COL0` for an explicit selection. Without either, the request uses
an empty selection at the cursor. `--language-id` sets the document dialect
when opening it. `--apply TITLE_PREFIX` selects one action, resolves its edit
if needed, and returns `APPLIED`, `DISABLED`, or `NOT_OFFERED`. JSON output
includes the exact 0-based request range, the server's actions, and
`transformed_source` for an applied edit. The preview applies edits in memory
and leaves the input file intact. To check a refactoring, run the original
and the preview source under the same interpreter and compare their output
and result.

The module API is importable (`import tcl_probe`): `run_tcl_diag`,
`normalise_diag`, `filter_rows`, `run_oracle`, `locate`, `LspSession`,
`op_references`, `op_code_lens`, `op_code_action`, `load_cases`, `run_case`.

## Case files

A case is a set of inline files run in a fresh temp directory: `tcl diag
--json --show-suppressed` once per dialect over all its files, tclsh on
`main` per dialect, and one LSP session (rooted at the temp dir, workspace
scan awaited, every file opened) for the `lsp` checks. LSP positions are
needles, never columns.

```toml
[[case]]
name = "method-refs"                  # unique; --only takes a name or glob
description = "optional"
dialects = ["tcl8.6", "tcl9.0"]       # default ["tcl8.6"]
main = "main.tcl"                     # default: the first file
# diag_main_only = true               # run tcl diag on main alone, leaving other files on disk
oracle = 'unknown method "nosuch"'    # "ok" | "error" | an error substring
# oracle = { "tcl8.6" = "ok", "tcl8.5" = 'invalid command name "oo::class"' }

[case.files]
"main.tcl" = '''
oo::class create C {
    method m {a} { return $a }
    method go {} { my m 1 }
}
set o [C new]
$o m 1
$o nosuch
'''

[[case.diag]]                         # a table or an array of tables
codes = ["W308@7:4"]                  # CODE, CODE@LINE1 or CODE@LINE1:COL1 (1-based, as tcl diag prints)
absent = ["E003"]                     # none of these may fire
only = true                           # nothing beyond `codes`
# none = true                         # no diagnostics at all
# suppressed = ["W308@7:4"]           # must appear among the suppressed rows
# file = "main.tcl"                   # scope to one file; dialects = [...] to a subset

[[case.lsp]]
op = "references"                     # references definition rename completion hover code-lens symbols diagnostics
at = { needle = "my m", offset = 3 }  # or "file:needle#nth+offset", e.g. "main.tcl:my m#1+3"
expect = ["method m#1+7", "my m#1+3", "$o m#1+3"]   # exact set of start positions; [] = empty
expect_declaration = true
# expect_status = "NOT_ON_SYMBOL?"

[[case.lsp]]
op = "code-lens"
at = "method m#1+7"                   # selects the lens anchored there
expect_title = "2 references"         # resolved title
expect_count = 2
expect_agree = true                   # lens count == Find References (excl. declaration)

[[case.lsp]]
op = "definition"
at = "$o m#1+3"
expect = ["method m#1+7"]
# hover: expect_contains = "::C::m"; completion: expect_labels = ["m"];
# rename: new_name = "mm" with expect = [...]; any op: expect_count = N

[[case.lsp]]
op = "diagnostics"
settle = true
expect_diagnostics = ["W308@7:4"]      # exact set; use 1-based positions as for case.diag
```

A needle reference `file:needle#N+K` names a case file only when the prefix
is one (so `::C::m` stays a needle); `#N` is the 1-based occurrence, `+K` the
code-point offset into the needle. Output is one `PASS`/`FAIL` line per check
with an indented diff (missing / unexpected positions with both bases and
source text, same-code diagnostics elsewhere, suppressed rows with reasons,
the tclsh transcript), then `summary: N check(s) ...`; exit 1 on any failure.
Worked examples in `examples/` (TclOO diagnostics, `my`/`$o` references and
lenses, cross-file definition) pass against the current build.

## Presenting findings in an issue

- The exact commands, copy-pasteable, and the binary path + mtime from the
  header (and whether it was `fresh`).
- The minimal repro file inline, or the case file.
- Every position labelled: `line 7 col 4 (1-based, tcl diag)` or
  `6:3 (0-based LSP)`. Never a bare `7:4`.
- Actual vs expected, as the probe printed them (`--json` excerpts are best).
- The tclsh transcript (`--oracle`, or the case's oracle detail) for any
  claim about what Tcl does, with the tclsh version.
- For a missing diagnostic, the `--show-suppressed` output. For an empty
  references result, the `NOT_ON_SYMBOL?` status and the word under the
  cursor. For lens counts, resolved titles and the references cross-check.

## Tests

```bash
uv run --no-project --with pytest -- python -m pytest .claude/skills/tcl-probe -q
```

Integration tests skip when `target/*/tcl` or `tcl-lsp-server` is absent.

$ARGUMENTS
