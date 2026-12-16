# Validation of chunk 05 (PR #2927, C186 / C227 / C229)

**Verdict: PASS**

Products: /home/user/rc at 3cc1251deedde14edd4d6719ba40f47940fcc28e (parents df34b7b4, 142152217a), target/debug/tcl and
target/debug/tcl-lsp-server mtime 2026-12-16T16:47:48Z, probe `--require-fresh` reported not stale on every run.
Tcl oracles: ~/.local/bin/tclsh8.4, 8.5, 8.6, 9.0, 9.1. Raw data: results.json and run.log in this directory.

CLI = `tcl diag`, 1-based line:col, dialects tcl8.4/8.5/8.6/9.0/9.1 (identical on all five for every fixture).
LSP = settled `publishDiagnostics` (publish mode "settled" confirmed), 0-based line:col, language ids tcl8.6 and tcl9.0
(identical on both). tclsh = identical on all five releases for every fixture. Only unsuppressed W140 shown.

## Claimed checks

| Finding | Fixture | Expected (claim) | CLI W140 (1-based) | LSP W140 (0-based) | tclsh 8.4-9.1 | Result |
|---|---|---|---|---|---|---|
| C186 | 2911/repros/exact.tcl (original report) | CLI 1:13 2:20 3:19; LSP 0:12 1:19 2:18 | 1:13 2:20 3:19 | 0:12 1:19 2:18 | rc=1 could not find interpreter "missingA" | match |
| C186 | chunk-05/exact-line-1.tcl | 1:13 / 0:12 | 1:13 | 0:12 | rc=1 missingA | match |
| C186 | chunk-05/exact-line-2.tcl | 1:20 / 0:19 | 1:20 | 0:19 | rc=1 missingB | match |
| C186 | chunk-05/exact-line-3.tcl | 1:19 / 0:18 | 1:19 | 0:18 | rc=1 missingC | match |
| C227 | target-order/array-exact.tcl | clear | none | none | rc=0 `ok` / `1` | match |
| C227 | target-order/array-delete.tcl (deletion control) | CLI 1:103 / LSP 0:102 | 1:103 | 0:102 | rc=1 child missing | match |
| C227 | target-order/array-explicit.tcl | clear | none | none | rc=0 ok / 1 | match |
| C227 | target-order/array-read-stops.tcl | clear | none | none | rc=0 1 | match |
| C227 | chunk-05/array-nested-index-delete.tcl | warn | 1:98 | 0:97 | rc=1 child missing | match |
| C227 | chunk-05/array-quoted-delete.tcl | warn | 1:84 | 0:83 | rc=1 child missing | match |
| C227 | chunk-05/array-nested-read-before-delete.tcl | clear | none | none | rc=0 1 | match |
| C227 | chunk-05/array-read-before-delete.tcl | clear | none | none | rc=0 1 | match |
| C229 | target-order/delete-exact.tcl (missing first target) | clear | none | none | rc=0 1 | match |
| C229 | target-order/delete-first.tcl (first succeeds, later fails) | CLI 1:88 / LSP 0:87 | 1:88 | 0:87 | rc=1 child missing | match |
| C229 | target-order/delete-both.tcl | warn | 1:107 | 0:106 | rc=1 | match |
| C229 | target-order/delete-true-arm.tcl | warn | 1:116 | 0:115 | rc=1 | match |
| C229 | target-order/delete-duplicate.tcl | clear | none | none | rc=0 1 | match |
| C229 | target-order/delete-false-arm.tcl | clear | none | none | rc=0 1 | match |
| C229 | chunk-05/delete-empty-target.tcl | clear | none | none | rc=0 1 | match |
| C229 | chunk-05/delete-nested-earlier.tcl | clear | none | none | rc=0 1 | match |
| C229 | chunk-05/delete-optional-earlier.tcl | clear | none | none | rc=0 1 | match |
| C229 | chunk-05/delete-literal-true-arm.tcl | warn | 1:116 | 0:115 | rc=1 | match |

All 22 fixtures: W140 present exactly where tclsh fails with "could not find interpreter", absent wherever tclsh succeeds.
(Paths relative to /home/user/audit/notes/release-2.2.8/2911/.) Total: 22 fixtures x 5 CLI + 22 x 2 LSP + 22 x 5 tclsh.

## Own controls (fixtures in fx/ here)

| Fixture | Shape | CLI | LSP | tclsh 8.4-9.1 | Result |
|---|---|---|---|---|---|
| v1-proc-nested-create.tcl | child created in nested `[string length [list [interp create kid]]]` in a called proc body | none | none | rc=0 1 | correct |
| v2-caught-subst-delete.tcl | `catch {set r [list [interp delete kid]]}` then eval | 3:19 | 2:18 | rc=1 kid missing | correct |
| v3-caught-subst-delete-fails-first.tcl | `catch {set r [list [interp delete nope kid]]}` then eval | none | none | rc=0 1 | correct |
| v4-toplevel-nested-create.tcl | `puts [string toupper [list [interp create kid]]]` then eval | none | none | rc=0 KID / 1 | correct |
| v5-proc-nested-delete-called.tcl | deletion in caught substitution inside a called proc | none | none | rc=1 kid missing | false negative, but this is the C223 shape (called-procedure deletion; cf. deferred-deletion/called-delete-only.tcl) and C223 is deliberately deferred -- not counted against chunk 05 |
| v6-uncalled-proc-create.tcl | creation only inside an uncalled proc | 2:19 | 1:18 | rc=1 kid missing | correct |

## GitHub / audit state

- PR #2927 (REST): state closed, merged true, merged_at 2026-12-16T16:29:32Z, base `rust`, head 142152217a8a,
  merge_commit_sha 3cc1251deedde14edd4d6719ba40f47940fcc28e. `rust` tip currently equals 3cc1251d (compare: identical).
- Issue #2911: open (expected; C223/C225 deferred).
- /home/user/audit/findings.json (audit HEAD 1b76f6a4): C186, C227, C229 = "verified complete"; C223, C225 = "deferred".
- Cosmetic only: the accumulated evidence strings for C186/C227/C229 still carry earlier sentences such as
  "Deferred for 2.2.8" and "PR #2927 remains open" before the appended merged-replay sentence. Status fields are right.

## Not verified

- The worker's 450 rewrite comparisons and full 245-row matrix were not re-run (scope: exact fixtures + controls only).
- LSP checked only under tcl8.6 and tcl9.0 (as required), not 8.4/8.5/9.1.
- `gh pr view`/`gh issue view` are blocked (GraphQL 403); REST used instead.

## Commands

```sh
cd /home/user/rc
python3 .claude/skills/tcl-probe/tcl_probe.py diag FILE --dialect tcl$V --require-fresh --show-suppressed --tcl-bin target/debug/tcl --json   # V in 8.4 8.5 8.6 9.0 9.1
python3 .claude/skills/tcl-probe/tcl_probe.py lsp diagnostics FILE --settle --language-id tcl$V --require-fresh --server-bin target/debug/tcl-lsp-server --json  # V in 8.6 9.0
~/.local/bin/tclsh$V FILE
python3 /tmp/claude-0/s/252694261972/scratchpad/validate-05/run.py   # the whole matrix
gh api repos/bitwisecook/tcl-lsp/pulls/2927 --jq '{state,merged,merge_commit_sha,base:.base.ref}'
gh api repos/bitwisecook/tcl-lsp/issues/2911 --jq .state
```
