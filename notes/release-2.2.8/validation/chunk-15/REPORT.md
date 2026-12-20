# Validation of chunk 15 (C86 / C17 / C189)

Verdict: PARTIAL. Fingerprinting of the autoload tclIndex metadata, replay exit codes and the VS Code isolation all check out. But with a LINE:COL position on an outside autoload command, the raw absolute outside path still appears in the report bundle (definition and references URIs).

Binaries: /home/user/rc/target/debug/{tcl,tcl-lsp-server}, checkout HEAD 3cc1251d (both merge SHAs are ancestors: `git merge-base --is-ancestor 44ce7128 HEAD`, same for 80e36c3f; both true).

## Checks
| # | Check | Result |
|---|---|---|
| 1 | Outside tclIndex, no position (`HOME=$S/home tcl report main.tcl --root $S/ws`, source adds outside dir by relative path) | PASS: `grep -c <outside dir>` = 0 on whole output. tclIndex = `[external]/dfb1f576.../tclIndex`, target stays `out.tcl`, targetBase=tclIndex |
| 2 | Same fixture, source with literal absolute `lappend auto_path <outside>/lib` | PASS for metadata (tclIndex fingerprinted). The only raw hits are the user's own source text (markdown source block and bundle "text" field), which is the documented verbatim-source behaviour. Not counted as a leak |
| 3 | Same, with position `main.tcl:3:1` on `outproc` | FAIL: 4 raw occurrences of `<outside>/lib/out.tcl` as `file://` URIs in the Definition and References sections and the bundle's definition/references JSON (r1.md lines ~182, 215, 455, 477). Outside the workspace and home, not redacted or fingerprinted. Violates "no raw absolute outside path anywhere in it" |
| 4 | Workspace-local tclIndex | PASS: `"tclIndex": "local/tclIndex"`, loc.tcl relative |
| 5 | Home-local tclIndex (HOME=scratch) | PASS: `"tclIndex": "~/hl/tclIndex"`; only raw home hits are the source text |
| 6 | Replay unchanged (absolute auto_path source) | PASS: exit 0, "no differences" |
| 7 | Replay after changing outside file content (out.tcl and tclIndex text edited, same path) | exit 0, "no differences". Not a failure: replay rebuilds from the bundle and the claim concerns the index mapping, not file content. Recorded as an observation |
| 8 | Replay with bundle's index-relative target changed to `alternate/out.tcl` (same basename) | PASS: exit 1, diff shows target change |
| 9 | Side observation: source using a relative `../outside/lib` auto_path | unchanged replay exits 1 (outside edge lost in the temp workspace). Likely expected, since the relative outside dir cannot be rebuilt. Not investigated |
| 10 | `cargo test -p tcl-cli --test report` (uses /home/user/rc/target) | PASS: 15 passed, 0 failed (includes replay_keeps_the_identity_of_an_outside_autoload_target). Log: cargo-report.log |
| 11 | GitHub: #3051 merged, merge_commit_sha 44ce7128..., #3052 merged, 80e36c3f..., base rust | PASS (REST `gh api repos/bitwisecook/tcl-lsp/pulls/N`) |
| 12 | #2593 and #2995 closed (completed) | PASS |
| 13 | Comments cited exist and belong to the right issues (7775300455 on #2593, 7776043607 on #2995) | PASS. Latest #2593 comment text matches the claims |
| 14 | /home/user/audit/findings.json C86, C17, C189 | status "verified complete" for all three. C86 has no github_issue field (minor) |
| 15 | C189 static: runnerWatchdog.ts runWatchedSuite now creates one mkdtemp user-data dir and passes `--user-data-dir` plus extensionTestsEnv TCL_LSP_TEST_USER_DATA_DIR, XDG_CONFIG_HOME, XDG_CACHE_HOME, XDG_STATE_HOME (all under it), TCL_LSP_SPEC_CACHE_DIR and TCL_LSP_INDEX_CACHE_DIR. runTest.ts and runMultiFolderTest.ts both go through it, so both are covered | PASS (static). tcl_userdirs (rust/tcl-userdirs/src/lib.rs) gives XDG_* priority on every platform for cache/config/state; the server config path also honours XDG_CONFIG_HOME first. The strengthened exportConfig test asserts the path equals `<userDataDir>/tcl-config/tcl-lsp/config.ini` |
| 16 | C17: `cargo test -p tcl-spectcl --lib a_pack_loading_test_leaves_no_cache` | PASS (1 passed). Test is in rust/tcl-spectcl/src/bundled.rs:631 and asserts no user-cache writes and an empty TMPDIR. Per the README the C17 fix itself came from #2830, not #3052 |

## Static-only / unverified
- Native VS Code tests (export test, 14 multi-folder tests, "caller dirs received no files"): not run, since there is no X server or VS Code here and the instructions said not to install anything. Only the code was read.
- Did not run the full tcl-spectcl suite (259) or the CLI child test `a_spawned_tcl_keeps_its_pack_cache_out_of_the_user_cache`.
- Static gaps: runScreenshots.ts calls runTests directly with its own persistent user-data dir (screenshots, not tests, likely intended). If HOME is the only profile variable on a platform that ignores XDG, nothing overrides HOME, but tcl_userdirs honours XDG first, so no real-profile fallback was found.
- The LSP issue-report builder was exercised only via the CLI (same bundle); the raw-URI leak was seen in the CLI output. Not separately confirmed through LSP stdio.
- Five pinned tclsh runs were not repeated.

## Commands
- Fixture: /tmp/claude-0/s/252694261972/scratchpad/validate-15/{ws,outside,home}. `cd $S/ws && HOME=$S/home /home/user/rc/target/debug/tcl report main.tcl[:3:1] --root $S/ws -o $S/X.md`; `tcl report --replay $S/X.md; echo $?`
- `sed 's|"target": "out.tcl"|"target": "alternate/out.tcl"|' b.md > b-alt.md` then replay.
- `grep -n "$S/outside" r1.md` (the position run) lists the leaking URIs.
- `cd /home/user/rc && source scripts/dev/agent-build-env.sh && cargo test -p tcl-cli --test report`
- `git -C /home/user/rc show 80e36c3f --stat`; `git diff 80e36c3f^1 80e36c3f -- editors/vscode/src/test/`

### Steward follow-up on 20 December

The C189 owner receipt records native VS Code 1.151.0 export on exact `30bba44ddb299a19d4887effff04ade3d47dd602` CLI and server. The fresh merge build at `80e36c3f8cf1fddb5890fe23d616850776141999` repeated the native export and passed all 14 native multi-folder tests. The owner checked the private export path and content, caller configuration bytes and optimiser output, and absence of writes to caller cache, index and state. All five pinned Tcl releases agreed on the source and optimised results. The issue closed after the merged product replay. [Owner exact and merged receipts](../../../2995/chunk15/README.md) · [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2995#issuecomment-7776043607)

Exact CI independently passed both native extension hosts and exact review found no issues or unresolved review threads. The shared launch path isolates user data and the Tcl config, cache, index and state directories. The audit contains the owner's ambient before-and-after assertions. Raw filesystem transcripts were unavailable and this workspace had no VS Code or Electron executable for an independent fresh GUI replay. Prior separate independent records cover the SpecTcl and CLI child-cache controls. [Export CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49825825408/job/153529624381) · [Multi-folder CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49825825408/job/153529624329) · [Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3052#issuecomment-7774985459)
