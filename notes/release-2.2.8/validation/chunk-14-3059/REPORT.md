# Chunk 14 validation: #3059 / PR #3129 (issue-report external URI fingerprint)

Validator run, 2026-12-17/18. Nothing was built, committed, pushed, commented or filed. `<SCRATCH>` stands for the session scratchpad (`.../scratchpad/v3059`). The real home (`<HOME>`) and username (`<USER>`) were never put in any report: every run used `HOME=<scratch>/.../h` (a fake home) so that `~` redaction could be told apart. A grep of all outputs for the real `<HOME>`, `<USER>` and the hostname found nothing (the word `root` only occurs in prose such as "workspace root").

## Verdict: PASS (for the claimed fix), with exposed items outside it

- The claimed fix holds. In 23 layouts, on CLI and on the LSP `tcl-lsp.generateIssueReport` command, no definition or reference URI outside workspace and home is left as `file://`. Each reads `[external]/<64-hex>/<basename>`, and the fingerprint equals the one on the `tclIndex` label in the same report. `--replay` is clean on every case where the base also replays clean.
- Workspace-internal reports are byte-identical to base (apart from version and commit), so no regression there.
- Not true in the strict sense of the claim "the outside path appears only in verbatim source": the Load tree line and the edge `target` repeat the absolute path a script wrote in `source /abs/path` (unchanged from base, and documented in the contract as `targetBase: "written"`). There are also unchanged exposures of bare external directories, of external hover text, and the fingerprint is a plain unsalted SHA-256. See "Exposed" below.
- The e2e and C86 control tests were not run: there are no pre-built test binaries in `/home/user/rc2/target/debug` (no `deps/`), and `cargo test` would have built. Skipped as instructed.

## Binaries

| Role | CLI / LSP | `tcl --version` | Contains #3129 |
|---|---|---|---|
| fixed | `/home/user/rc2/target/debug/tcl`, `tcl-lsp-server` | `2.2.7-711+ged81f841` | yes |
| base | `/home/user/rc/target/debug/tcl`, `tcl-lsp-server` | `2.2.7-687+g504254ba` (report `tclLsp.version`) | no |

Diffing fixed against base on workspace-internal layouts (C, J, 3 positions each) shows only the `tclLsp.version` and `commit` lines differ. So #3119, #3127 and #3130 have no visible effect on issue reports here.

## Part 1: replay of chunk 14's receipts on fixed

Files: `part1/` (`p1-fixed.txt`, `p1-base.txt`, `fixed-pos.md`, `fixed-nopos.md`, `base-pos.md`), script `scripts/repro.sh` (the issue's repro, run once per binary, root `<SCRATCH>/r1-*`).

| Claim | Result | Evidence |
|---|---|---|
| Definition and References URIs read `[external]/<fp>/out.tcl`, same fp as the `tclIndex` entry | Confirmed. fp `66182a09...5562` on lines 161, 194, 405, 427 (definition/references, Markdown and bundle) and on the `tclIndex` label (line 373) | `part1/p1-fixed.txt` |
| No `file://` anywhere | Confirmed: 0 in `pos.md`, 0 in `nopos.md`. Base: 4 in `pos.md` | `part1/p1-fixed.txt`, `p1-base.txt` |
| Outside path only in verbatim source | Confirmed for the issue's repro: the only matches of the outside dir are the verbatim `main.tcl` text (lines 128 and 385). For `source /abs/outside.tcl` see Exposed E1 | `part1/p1-fixed.txt` |
| `--replay` no differences | Confirmed, rc 0 for pos and nopos | `part1/p1-fixed.txt` |
| LSP e2e + C86 controls | Not run (needs a build). The LSP path was driven by hand instead, see Part 2 | n/a |
| Fingerprint = chunk 14's own number | `9086b128...` in the receipt is for its own scratch root; mine differs by root, as expected. `sha256("file://" + dir)` reproduces mine exactly | `summaries/fp_check.txt` |

## Part 2: adversarial results

Scripts: `scripts/layouts.py` (builds 18 layouts plus F/G/H/I/J and runs the CLI on fixed and base, with replay on a subset), `scripts/lsp_report.py` (the same layouts through `tcl-lsp.generateIssueReport` on a stdio server, using the `lsp-client` skill's client), `scripts/lsp_one.py`, `scripts/lsp_extfile.py`, `scripts/mk_k.py`, `scripts/mk_m.py`, `scripts/aggregate.py`, `scripts/show.py`, `scripts/fp_guess.py`. Raw reports are in `raw/cli/<layout>/{fixed,base}/<label>.md` and `raw/lsp/{fixed,base}/<layout>/<label>.md` (labels name the position: `def-outproc`, `ref-srcproc`, `ref-pkproc`, `ref-nsproc`, `import-line`, `pkg-require`, `source-word`, `hover-puts`, `nopos`). Machine-readable leak scans: `summaries/*.json`, `summaries/aggregate.txt`.

Layout main.tcl (for A to E): `lappend auto_path {EXT/lib}`; `package require pk 1.0`; `source {EXT/src.tcl}`; `namespace import ::nsx::nsproc`; then calls `outproc` (autoload via `tclIndex`), `pkproc` (package), `srcproc` (sourced), `nsproc` (imported). Reports were requested at each of those token positions and with no position.

### Results by layout (definition of `outproc`, LSP, fixed vs base)

(From `summaries/table.md`; CLI gives the same URIs. The last column is CLI `--replay` on fixed: reports with rc 0 out of reports replayed.)

| layout | fixed definition | base definition | fixed `file://` | base `file://` | fixed replay rc 0 |
|---|---|---|---|---|---|
| A outside both (`/tmp/..`) | `[external]/88ab0f74.../out.tcl` | `file://<SCRATCH>/L/A-outside/ext/lib/out.tcl` | 0 | 4 | 3/3 |
| A2 `/opt/tcl3059-ext` | `[external]/939ca7ac.../out.tcl` | `file:///opt/tcl3059-ext/lib/out.tcl` | 0 | 4 | 3/3 |
| B1 in home, workspace outside home | `~/mylib/lib/out.tcl` | same | 0 | 0 | 3/3 |
| B2 in home, workspace in home | `~/mylib/lib/out.tcl` | same | 0 | 0 | 3/3 |
| C inside workspace | `vendor/lib/out.tcl` | same | 0 | 0 | 0/3 (older, see O1) |
| D1 workspace symlink to outside | `link/lib/out.tcl` | same | 0 | 0 | 0/3 (older, O1) |
| D2 outside symlink to workspace | `vendor/lib/out.tcl` | same | 0 | 0 | 3/3 |
| D3 home symlink to outside | `~/hlink/lib/out.tcl` | same | 0 | 0 | 3/3 |
| E1 spaces | `[external]/79aa3061.../out.tcl` | `file://.../my%20lib%20dir/lib/out.tcl` | 0 | 4 | 3/3 |
| E2 unicode dir | `[external]/c050f80f.../out.tcl` | `file://...%C3%BC...` | 0 | 4 | 3/3 |
| E3 literal `%20` dir name | `[external]/c313f85a.../out.tcl` | `file://.../a%2520b/...` | 0 | 4 | 3/3 |
| E4 `100%25 x%2Fy` dir name | `[external]/20d04265.../out.tcl` | `file://...` | 0 | 4 | 3/3 |
| E5 `x/../ext/lib` | `[external]/3b4c55f0.../out.tcl` | `file://...` | 0 | 4 | 3/3 |
| E6 relative `../ext/lib` | `[external]/82ad6f40.../out.tcl` | `file://...` | 0 | 4 | 0/3 (older, O1) |
| E7 trailing slash | `[external]/1566c9f8.../out.tcl` | `file://...` | 0 | 4 | 3/3 |
| E8 `//` doubled slashes | `[external]/84105890.../out.tcl` | `file://...` | 0 | 4 | 3/3 |
| E9 `~/mylib` spelling | `~/mylib/lib/out.tcl` | same | 0 | 0 | 3/3 |
| E10 dir named `ext#frag?q` | `[external]/58fea440.../out.tcl` | `file://...%23frag%3Fq...` | 0 | 4 | not run |
| G two external dirs, same file names | two distinct fps `e5ccf974...`, `7fbe6fbe...`, each equal to its `tclIndex` label | two `file://` | 0 | 8 | 2/2 |
| H same dir reached 3 ways | two fps, see N1 | two `file://` | 0 | 8 | 1/1 |
| I external file that is also a `tclIndex` source | one fp `051012d5...`, same on both index edges | `file://` | 0 | 4 | 1/1 |
| J workspace internal, relative paths (control) | `vendor/lib/out.tcl` | same | 0 | 0 | 3/3 |
| M1 to M7 dirs with `( ) ' \` < > "` and space | `[external]/<fp>/out.tcl` for each | `file://...%28...` | 0 | n/a | LSP only |

Further checks:

- **Percent-encoding and odd characters**: the URI forms are `%`-encoded for space, `( ) ' " < > \`` and `#?`. The redactor ends a URI at whitespace, `" ' \` < > ( ) [ ]`, but since all of those are percent-encoded in a real `file://` URI, no case truncated early (M1 to M7). M2 (`cust[acme]`) and M8 (`a,b;c=d&e+f@g$h!i~j*k`) gave no definition on either build (path not usable by the resolver), so were not testable.
- **Fingerprint input**: in all of A, E1 to E8, E10 the fp equals `sha256("file://" + percent_encode(dir))` with `..`, trailing and doubled slashes folded (`summaries/fp_check.txt`). CLI and LSP give identical fingerprints for the same directory.
- **Determinism**: the same report regenerated, replayed, and produced via CLI and LSP gives the same fp.
- **Home and workspace-internal**: `~/...` for home, workspace-relative for internal paths, unchanged from base (D2 shows an outside symlink into the workspace resolves to the workspace-relative path).
- **Windows and UNC (layout F)**: `C:/Users/jdoe/src.tcl`, `//corp-fs01/share/x.tcl`, `file:///C:/Users/jdoe/y.tcl` are accepted by the parser as plain strings; they are all echoes of the `source` text (E1 below). No Definition/References URI is involved, so nothing is fingerprinted or leaked beyond what the script said. Note the edge `target` for the `file:///C:` source is rewritten to `file:/C:/Users/jdoe/y.tcl` (single slash), a form the redactor's `file://` scan would not match (see N2).
- **Report on the external file itself**: CLI refuses (`error: <path> is not under the workspace root`, rc 2, nothing written). The LSP command accepts it, takes the file's directory as the root, includes the file's own source (by design) and, in the base, listed the real workspace's `main.tcl` as a raw `file://` URI in References. Fixed gives `[external]/e45a274f.../main.tcl` (`summaries/ext-file-lsp-*.json`).
- **Hover, diagnostics, symbols, environment**: scanned in every report. The only remaining paths are in the rows below.

### Leak scan summary (fixed): every remaining path-like string

All counts are over every report in the table (about 9 per layout per tool). Search terms: layout root, `file://`, fake home, real home, `<USER>`, hostname, the string `/opt/tcl3059`.

| Section | Leak in fixed? | Base | Class |
|---|---|---|---|
| Definition / References (Markdown + `outputs.*`) | none | `file://` in all external layouts | fixed by #3129 |
| Load tree (Markdown line) | `source /abs/outside.tcl` echoed, twice per line | same | unchanged (E1) |
| `loadTree.edges[].target` | same absolute path, `targetBase: written` | same | unchanged (E1) |
| Hover | text of comments in the external definition file | same | unchanged (E3) |
| Environment `auto_path`, `settings.library_paths`, `ini` | configured bare dirs | same | unchanged (E2) |
| Diagnostics, code lenses, symbols, `index`, `tclLsp`, specPacks | none | none | none |

## Problems

### New with #3129

No new leak found. Two behavioural notes, neither a privacy problem:

- **N1: the same directory reached through a symlink gets a different fingerprint.** Repro: layout H (`<SCRATCH>/L/H-twice`): `lappend auto_path {EXT/lib}` and `lappend auto_path {ALIAS/lib}` where `ALIAS -> EXT`; request a report at `outproc`. Output (LSP and CLI): Definition has two entries, `[external]/4dbb0bd3.../out.tcl` and `[external]/d978112d.../out.tcl`. `..`, trailing-slash and doubled-slash spellings collapse to one fp; a symlink alias does not. The contract says the fingerprint is "stable across replay roots"; it is, but one physical directory can appear under two names. (Base shows two `file://` entries, so it is the same shape of duplication.)
- **N2: the redactor keys on the literal `file://`.** `external_uris` finds `file://` only. A `file:/path` form would pass through. I could only produce one from a `source file:///C:/...` echo (`target: "file:/C:/Users/jdoe/y.tcl"`), which is already a verbatim echo of the script. No Definition/References path produces it today. Hardening suggestion only.
- The `tclIndex` label changed meaning: base hashed the index file path (`sha256(<dir>/tclIndex)`), fixed hashes the directory URI (`sha256("file://"+dir)`). A report made by base and replayed on fixed therefore differs on that line (and on version), exit 1: `<SCRATCH>/r1-base/pos.md` replayed with the fixed binary. Cross-version replay always differs on version, so this is informational.

### Exposed (in the claimed area, unchanged)

- **E1: `source` with an absolute outside path is echoed outside verbatim fields.** Repro: layout A (`mkdir -p ext; printf 'proc srcproc {a b} {}\n' > ext/src.tcl; printf 'source {%s/ext/src.tcl}\n' $PWD > w/main.tcl`; `HOME=<fake> tcl report main.tcl --root w`). Leaking lines, Markdown Load tree and bundle edge:
  `  3:8 source <SCRATCH>/L/A-outside/ext/src.tcl → unresolved: outsideWorkspace (<SCRATCH>/L/A-outside/ext/src.tcl)` and `"target": "<SCRATCH>/L/A-outside/ext/src.tcl"`, `"targetBase": "written"`.
  Present in base and fixed, CLI and LSP (`raw/cli/A-outside/fixed/nopos.md`, `raw/lsp/fixed/A-outside/nopos.md`). It is an echo of `written`, which is in the `text` the report carries anyway, and the contract says so (Redaction item 1). Computed paths are relative (`source [file join $d .. ext src.tcl]` gives `target: ../ext/src.tcl`, see `raw/k-fixed.md`), so it only repeats what the user typed. Impact is low but it contradicts the plain-reading claim "outside path appears only in verbatim source". With a home-relative path the second copy is `~/...` while the first stays absolute (layout B1).
- **E2: bare external directories are kept** (contract Redaction item 2, last sentence). With `.tcl-lsp.ini` containing `libraryPaths = /opt/tcl3059-ext/lib` and a second line `/opt/tcl3059-ext/other`: `raw/n-fixed.md` lines 19, 72-73 and 243 (Environment `auto_path     /opt/tcl3059-ext/other`, Settings `library_paths`, bundle `settings`), and the `.ini` is carried verbatim at line 594. Identical in base. `TCLLIBPATH` is correctly excluded. The fingerprinting rule from #3129 is not applied to these bare paths, so an outside directory configured by the user still shows by path while the same directory reached by a definition is fingerprinted.
- **E3: hover text of an external definition is carried.** Repro: `<SCRATCH>/L/K-misc`: external `out.tcl` has `# outproc: reads /home/alice/secret-project/data.txt for host build01.corp.example` above `proc outproc`; `tcl report main.tcl:6:8 --root w`. Output line (Hover, Markdown and bundle): `"value": "```tcl\nproc ::outproc {} {...}\n```\n\noutproc: reads /home/alice/secret-project/data.txt for host build01.corp.example\nauthor: alice"`. Same in base (`raw/k-base.md`). This is text from a file outside the workspace that the report says it does not carry.
- **E4: the fingerprint is a plain, full-length, unsalted SHA-256 of `file://<dir>`.** It does not reveal the path by itself, but it can be tested against guesses, and equal paths give equal values across users and reports. `scripts/fp_guess.py <fp>` confirmed `/opt/tcl3059-ext/lib` from a list of seven guesses on the first try (`summaries/fp_guess_out.txt`). A well-known path (`/usr/local/lib/...`, `/opt/<vendor>/lib`) is therefore recoverable by dictionary, and the labels also let two reports from different people be linked when they share a directory. The basename stays in clear text by design (`out.tcl`).

### Older (not from #3129)

- **O1: replay exits 1 on reports that did nothing wrong.** Three layouts fail on the fixed and the base binary alike (`--replay` on base reports gives the same diffs): C (workspace-internal files reached by an absolute path in the script: the replay moves the workspace, so `source /abs/ws/vendor/src.tcl` becomes outside), D1 (a symlink in the workspace to an outside directory: the replay copies files, not links), and E6 (relative `../ext/lib`, the one #3059 lists under "Also seen" and that PR #3129 left out). Repro for E6: `mkdir -p b/ext/lib b/w; ... lappend auto_path ../ext/lib` in `b/w/main.tcl`, `tcl report main.tcl:5:8 --root . -o r.md; tcl report --replay r.md` gives rc 1 (`raw/cli/E6-relative-dotdot/fixed/nopos.md`, diff in `summaries/E6-relative-dotdot.json`).
- **O2: LSP and CLI load trees differ, and the first LSP request differs from later ones.** In layout A the first LSP report in a session had `package require pk` as `packageNotFound` and no `autoLoad` edge (3 edges); later requests in the same session had the `pk` edge as `read`, the `autoLoad` edge as `outsideWorkspace` and 4 edges. The CLI reports `pk` as `outsideWorkspace` or `read` depending on the layout. Definition and References are stable and fingerprinted in all of them; this is a warm-up or resolver difference, not a privacy one. Compare `raw/lsp/fixed/A-outside/def-outproc.md` with `raw/lsp/fixed/A-outside/ref-srcproc.md`.
- **O3: `srcproc` and `nsproc` give no definition** when the file is `source`d from outside the workspace (`outsideWorkspace` edge is not read); only autoload and package-provided procs resolve across the boundary. Same in base.

## Reproducing

```bash
S=<scratch>; python3 scripts/layouts.py $S/run1          # CLI, fixed and base, about 40 min on a loaded 4-core box
python3 scripts/lsp_report.py $S/run1 fixed              # LSP command, fixed
python3 scripts/lsp_report.py $S/run1 base
python3 scripts/aggregate.py $S/run1                      # leak classes per layout
python3 scripts/mk_k.py $S/run1; python3 scripts/mk_m.py $S/run1
```

Layout directories themselves (about 250 MB, mostly index caches) are not kept; `layouts.py` rebuilds them. `layouts.py` also creates and leaves `/opt/tcl3059-ext` (removed by the validator at the end).
