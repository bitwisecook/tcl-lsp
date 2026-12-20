# Validation of chunk 09 (#1710 PR #3057, #3039 PR #3055)

Verdict: **PARTIAL** (all reproducible claims PASS; native Tk controls unverified; one side finding).

Build under test: /home/user/rc detached HEAD 566b5b4cfe50 (rebuilt binaries mtime 2026-12-16T17:41Z, `--require-fresh` accepted). Binary sha256 differs from chunk 09's recorded digests (different checkout path; rebuild is not byte-identical) - not meaningful, noted only.
Positions: CLI = 1-based line:col; LSP = 0-based line:col. (chunk 09's JSON stores 0-based for both; my CLI values are exactly +1 line/+1 col of theirs, LSP identical.)
Fixtures: copied from /home/user/audit/notes/1710/repros and notes/3039 into ./fx/ (this directory). Scripts: run1710.py, ca.py, t3039.py. Raw outputs: diag-tcl*.txt, hc-*.txt, hco-*.txt, ca.txt, t3039.txt. Profiles selected via fixture `package require Tk` + `--dialect tclX.Y` / `--language-id tclX.Y` (what chunk 09 used).

## Claim 1: #1710 / PR #3057

| Check | Observed | Result |
|---|---|---|
| 39 inventory cases, CLI vs settled LSP, 5 profiles (8.4,8.5,8.6,9.0,9.1) | all 39 pairs agree (diag-tcl*.txt); also equal to chunk 09's inventory-products.json | PASS |
| canvas `rotate` | 8.4/8.5/8.6: W001 CLI 5:4 / LSP 4:3 (no hover, no completion). 9.0/9.1: clean, hover "canvas rotate", completion has rotate | PASS |
| canvas `imove` | 8.4/8.5: W001 CLI 4:4 / LSP 3:3. 8.6, 9.0, 9.1: clean, hover + completion | PASS |
| canvas `image` word | 8.4-8.6: W001 CLI 3:4 / LSP 2:3. 9.0/9.1: E002 CLI 3:1 / LSP 2:0 (bare `.c image`), hover "canvas image" | PASS |
| menu `id` | 8.4-8.6: W001 CLI 4:4 / LSP 3:3. 9.0/9.1: clean, hover "menu id", completion has id | PASS |
| frame `-backgroundimage -tile` | 8.4-8.6: W136 CLI 3:10, 3:30 / LSP 2:9, 2:29; 9.0/9.1 clean | PASS |
| panedwindow `-proxy*` | 8.4: W136 x3 (CLI 2:16, 2:37, 2:57 / LSP 1:15, 1:36, 1:56); 8.5+ clean | PASS |
| radiobutton `-offrelief` | clean on all 5 | PASS |
| ttk::scale set (inventory extra) | 8.4: W135 CLI 2:1 / LSP 1:0; others clean (matches chunk 09 count of 39) | PASS |
| Hover/completion option floors (all 13 option words x 5 profiles, LSP 0-based) | hover returns option doc on all profiles; completion offers the option only at/above floor (frame 9.0+, panedwindow 8.5+, radiobutton all). e.g. frame `-tile` at LSP 2:30: has_word False on 8.4-8.6, True on 9.0/9.1 | PASS |
| #3038 eight class/alias pairs (tcl9.1) | shadow, multiline-shadow, qualified, later, alias, real-alias, moved: clean both. define-control: W302 CLI 4:1 / LSP 3:0 | PASS |
| Own control: canvas rotate / menu id on Tcl 8.6 profile still flagged | W001 CLI 5:4 / LSP 4:3 (rotate); W001 CLI 4:4 / LSP 3:3 (id) | PASS |
| Own control: `--dialect tk` | rotate and menu id clean (tk profile behaves like Tk 9.x) | observation |
| GitHub: PR 3057 merged, base rust, merge_commit_sha | 566b5b4cfe50db76477145484420812affc4a0ad | PASS |
| #1710 closed | state closed, state_reason completed, 2026-12-16T17:37:10Z | PASS |
| Comments 7779903387, 7771504623 text | match claims (7771504623 refers to #3038 merge 7a6e1cc00) | PASS |
| findings.json C237/C238/C239 | all "verified complete" (github_issue 1710) | PASS |
| status.json 1710 | "verified complete" | PASS |
| Native Tk controls (64 inventory + 3 photo/alias + 136 class/path) | NOT RUN: Tk not built here | UNVERIFIED |

## Claim 2: #3039 / PR #3055

| Check | Observed | Result |
|---|---|---|
| actual-providers (loaded) 8.6/9.0/9.1 | CLI none, LSP none | PASS |
| missing-providers 8.6/9.0/9.1 | W120 CLI 1:42, 2:44, 3:44, 4:14 / LSP 0:41, 1:43, 2:43, 3:13; messages name tcl::chan::core, tcl::chan::events, tcl::transform::core, fileutil::magic::filetype (actual packages, not parent namespaces) | PASS |
| channel-factory-control: no W120 | no W120 on all 3 profiles, CLI and LSP agree | PASS (but see finding) |
| Own control: commands with NO `package require` (own-no-require.tcl) | W120 for ::tcl::chan::core (CLI 1:42 / LSP 0:41) and fileutil::magic::filetype (CLI 2:8 / LSP 1:7) | PASS |
| Own control: partial require (own-partial.tcl, only core required) | W120 only for ::tcl::chan::events (CLI 3:44 / LSP 2:43); core clean | PASS |
| Native Tcllib 2.0 (found at /home/user/tcl-lsp/tmp/tcllib-2.0/modules; TCLLIBPATH) on tclsh 8.6, 9.0, 9.1 (18 of the 36 runs) | loaded prints `1`; factory prints `::tcl::chan::core ::tcl::chan::events ::tcl::transform::core`; missing fails at first superclass; `package require tcl::chan`/`tcl::transform`/`fileutil::magic` all fail | PASS (partial) |
| Remaining native runs (8.6.16, 9.0.4, 9.1b0 etc.) | only the three default-named pins exist here | UNVERIFIED |
| GitHub: PR 3055 merged, SHA | df34b7b46b0b44f0dd4c3923722d75fd8ec7a32b, ancestor of HEAD | PASS |
| #3039 closed | closed, completed, 2026-12-16T16:08:20Z | PASS |
| Comment 7777328973 | matches claim | PASS |
| status.json 3039 | "verified complete" | PASS |

## Finding (not a failed claim)
`channel-factory-control.tcl` (loaded, requires present) draws **E003 "Too many arguments for '::tcl::chan::core': expected at most 1, got 2"** at CLI 6:37 (also 7:41, 8:47) / LSP 5:36 (6:40, 7:46) on 8.6, 9.0, 9.1, CLI and LSP agree. Chunk 09's results list it as clean/pass, evidently by looking at W120 only. The native script runs fine (exit 0). Root cause is the pre-existing registry row `Arity::exact(1)` for these class names (misc_ext.rs, unchanged semantics by #3055), so `Cls create name` is mis-modelled. It does not contradict "W120 no longer reported", but "stay clear" wording overstates; a follow-up issue is warranted.

## Unverified
- Native Tk controls (Tk not built; sources only).
- Native Tcllib controls on 8.6.16/8.6.18/9.0.4/9.0.5/9.1b0 and the 8.4/8.5 index probes (only unversioned pins 8.6, 9.0, 9.1 available here; 8.4/8.5 not attempted).
- CI runs and review comments (not queried).

## Commands
- CLI: `cd /home/user/rc; python3 .claude/skills/tcl-probe/tcl_probe.py diag FX/F.tcl --dialect D --require-fresh --show-suppressed --tcl-bin target/debug/tcl --json`
- LSP: `... lsp diagnostics FX/F.tcl --settle --language-id D --require-fresh --server-bin target/debug/tcl-lsp-server --json`; hover/completion: `... lsp hover|completion FX/F.tcl --at=WORD --offset N --language-id D --server-bin target/debug/tcl-lsp-server --json` (no --settle; it is diagnostics only)
- Native: `TCLLIBPATH=/home/user/tcl-lsp/tmp/tcllib-2.0/modules ~/.local/bin/tclshX actual-providers.tcl` etc.
- GitHub: `gh api repos/bitwisecook/tcl-lsp/pulls/{3057,3055}`, `.../issues/{1710,3039}`, `.../issues/comments/{7779903387,7771504623,7777328973}`; audit files /home/user/audit/findings.json, status.json.

### Steward follow-up on 20 December

The #1710 owner receipt at #3057 merge `566b5b4cfe50db76477145484420812affc4a0ad` includes 64 native Tk inventory checks, 136 class, alias and path checks, and three Tk 9 photo and frame-alias checks. The reviewed head `046ea9c2a17921699998eb6210922c6f6f6c4880` passed exact CI, and the clean merge product replay is archived. [Owner replay](../../../1710/chunk-09-merged/README.md) · [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49852501562) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3057#issuecomment-7777857201)

A fresh independent headless replay used a disposable Xorg dummy display, explicit Tk library path and private Fontconfig cache. The eight archived Tk inventory fixtures matched stdout, stderr and exit status in all 16 executions. Tcl 8.6.16 and manifest-pinned Tcl 8.6.18 both ran with installed Tk 8.6.16. The archived expectations for these rows used Tk 8.6.18. The other Tk series and Tk 9 photo and frame-alias controls were verified from the owner receipts. [Fresh comparisons](native-tk-8.6-replay.json) · [Fixtures](../../../1710/repros)

#3039 covers Tcllib. Its clean #3055 merge replay at `df34b7b46b0b44f0dd4c3923722d75fd8ec7a32b` includes 36 native controls and five package-index probes. Exact CI passed at `d9095555ed8e9eadbbfac535bfd4bf60cc488dba`. #1710 and #3039 are closed after replay. The handoff keeps #2955 and #2957 open in the pool. [Owner replay](../../../3039/chunk-09/README.md) · [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49834298587)
