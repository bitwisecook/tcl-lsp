# Chunk 14 (#3010 C141 / C149, PR #3141 at `7a35a27d`) validation

## Verdict: PARTIAL

What the PR set out to fix works and nothing regressed in the 412-iRule corpus. The claim "verified" is true only for the exact witnesses.

- Part 1 replay passes on CLI and settled LSP. The corpus shows one change, an improvement.
- C149: 28 of 95 fixtures were right on base and 89 of 95 are right on fixed. The one new defect is a false call edge from a braced literal nested inside a substitution (N1).
- C141 fixes `if`/`elseif`/`while`/`for` conditions that read a variable directly. It does not cover a read inside a command substitution in the condition (`[string match … $v]`, `[call proc $v]`, `[HTTP::header value $v]`, `[class match $v …]`, `[llength $v]` and others). That is the dominant iRules idiom.
- For those reads, `tcl diag` still gives false W210 (warning) and W211, and `tcl opt` still deletes the earlier event's write (O126). That is a miscompile (E1).
- Loop conditions, `switch [call p]`, `foreach x [call p]` and an array-index `[call p]` still get a wrong O124, which comments out a live proc (E2, E3).
- C179 is deferred, as stated.

No product code changed, nothing committed or pushed, and nothing filed.

## Binaries

| Role | Path | Version | mtime |
|---|---|---|---|
| fixed | `/home/user/rc/target/debug/tcl`, `tcl-lsp-server` | `tcl 2.2.7-790+g20e45ead` (contains #3141, and #3149) | 2026-12-18 03:55 |
| base | `/home/user/rc4/target/debug/tcl`, `tcl-lsp-server` | `tcl 2.2.7-773+gf8ff63d6` (first parent of `7a35a27d`) | 2026-12-18 01:59 |

- Nothing was built. All runs were with the debug binaries.
- Host load average was 35-96 on 4 cores, so wall times are meaningless. CPU seconds are reported instead.
- Steward's note about a broad `pkill -f "tcl diag --dialect"`: my invocations are `tcl diag --json --dialect …`, which that pattern does not match. I also re-checked every output after the notice and found it complete:
  - fixtures: 494 of 494 files;
  - fixtures2: 74 of 74;
  - corpus: 412 of 412 per binary;
  - all exit codes were 0 or 1 (1 means "diagnostics found");
  - no timeouts.
- Nothing needed re-running.

## Part 1: replay of chunk 14's receipts (`/home/user/audit/notes/3010/merged-7a35a27d/`)

Witnesses are copied to `part1/`. Raw results: `results/part1-cli.json`, `lsp/p1-*.json`.

| Witness | Claim | base | fixed | Result |
|---|---|---|---|---|
| `c141.irul` diag | 0 diagnostics | W211 2:9, W210 5:8, W220 6:9 | none | PASS |
| `c141.irul` settled LSP (`tcl-irule`) | 0 diagnostics | W211, W210, W220 | 0 | PASS |
| `c141.irul` opt full | both writes kept, no O126/O109 | O126 (writes removed) | writes kept | PASS |
| `c141-control.irul` (read in `log`) | no W21x/W220; LSP IRULE5001 hint only | same | same | PASS |
| `c149.irul` `log … [call echo [HTTP::uri]]` diag and LSP | hints only | same | same | PASS |
| `c149.irul` opt | `proc echo` kept, no O124 | O124 | no O124; call graph edge `::when::HTTP_REQUEST -> ::echo` | PASS |
| `c149-assigned.irul` | `echo` kept | kept | kept | PASS |
| `c149-uncalled.irul` | O124 still fires | O124 | O124 | PASS |
| `c149-tcl.tcl` `puts [helper]` | `helper` kept | no edge `::a -> ::helper` | edge present | PASS |
| `c179.irul`, `bang.irul` | unchanged (deferred) | IRULE6001 only | identical | PASS (still undiagnosed, as stated) |
| Regressions "fail on pre-fix, pass on fix" | claimed | the witnesses reproduce the pre-fix wrong output on base | correct on fixed | PASS by behaviour |

I could not run `cargo test` because building was forbidden. The pre-fix versus fixed contrast is shown by the two binaries on the regression programs.

## Part 2: adversarial fixtures

Fixtures: 568, in `fixtures/` (494), `fixtures2/` (74) and `corpus/` (412).
- Primary fixtures: 334. Statement-read twins used as the oracle: 234.
  - 202 + 37 are C141 condition forms, and 95 are C149.
- Generators: `scripts/gen_fixtures.py` and `scripts/gen_fixtures2.py`.
- Oracle for C141: the same program with the read in a `log` statement (the `_t` twin) must give identical W210/W211/W220/IRULE4005. Statement reads were already handled before the fix. Explicit expectations are in `manifest.json`: import, warn, quiet, or same as twin.
- Oracle for C149: from the `manifest.json` live/dead sets. A live proc must be reachable from `::when::*` in `tcl callgraph --json`, and the set of O124 procs must equal the dead set.
- Event semantics: variables persist across events of one connection. A variable set only in a later event, or in `CLIENT_CLOSED`, must warn. Static and table state is cross-connection.
- Per-binary scoring (expected / unexpected):

| Group | n | base | fixed |
|---|---|---|---|
| C141 condition fixtures (fixtures) | 202 | 61 / 141 | 166 / 36 |
| C141 condition fixtures (fixtures2: binders, loops, phi) | 37 | 28 / 9 | 34 / 3 |
| C149 fixtures | 95 | 28 / 67 | 89 / 6 |
| Twins (statement reads) | 234 | no change between binaries (0 of 234) | |
| LSP subset, settled (`tcl-irule`) | 22 | agrees with CLI on every fixture | |
| Corpus diag (27 tracked + 385 `bigip-probes` rules; includes 50 `samples/` and test-fixture iRules) | 412 | 1 differs | |
| Corpus `opt` plus `callgraph` | 51 | 1 differs | |

- Of the 36 fixed C141 failures: 3 shapes are listed as "pre-existing in both forms" (no cond/twin difference). The other 33 and the 3 loop failures are gaps E1 and E2 below.
- Of the 6 fixed C149 failures:
  - 1 is N1;
  - 4 are E3: a19, a21, a71, a82;
  - 1 is `a53_rule_init`, unchanged, where O124 reports nothing for a RULE_INIT-only rule.
  - The fixture `a77` was scored wrongly and has been corrected (my fixture had no call).
- Timing: no hang, no timeout.
  - The longest CPU time was 27 s, for the 150-deep `[string cat …]` nest, on both binaries (25.5 vs 27.1 s). Other stress cases: 400-argument line 14 s, 400 statements 10 s, 300 `if` 10.4 s.
  - Base versus fixed was within noise for every case (largest ratio 1.18 on a single sample).
  - 18 of 780 CLI runs exceeded 5 s CPU, all of them the stress fixtures. Debug-binary start-up is about 3 s CPU for iRules.

### Changes between base and fixed (`results/changes.tsv`, 334 rows)

| Change | Count | Verdict |
|---|---|---|
| C141 cond fixtures: W210+W211 (and W220) removed, now equal to the twin | 104 | improvement |
| C141 cond fixtures: static racy cond: W220 removed, IRULE4005 added, now equal to the twin | 3 | improvement |
| C141 `opt` full: O126/O109 gone, writes kept (the condition forms sampled) | 96 | improvement |
| C149 call-graph edges added | 68 | improvement (67); 1 is a false edge: N1 |
| C149 O124 no longer reported on a proc that is called | 63 | improvement (62); 1 is a wrong absence: N1 |
| Plain Tcl `puts [helper]`: call graph edge `a -> helper` added | 1 | improvement |
| Twin (statement read) fixtures changed | 0 | neutral |
| Any new diagnostic code introduced | 0 | none |
| Corpus: `samples/irules/diagnostics_style_perf.irul` | 1 | see below |

Corpus case: the sample says "OK: gated behind a debug flag set in CLIENT_ACCEPTED". Base reported W211 61:9 and W210 71:8, and `tcl opt` deleted `set debug 0`. Fixed reports neither and keeps the write. That is an improvement. The other 411 rules, and 50 of the 51 opt/call-graph runs, are byte-identical.

## Problems

### New with #3141

**N1. A braced literal nested inside a substitution is treated as a call site.**
- Repro `repro/n1.irul`:
  ```
  proc p {} { return 1 }
  when HTTP_REQUEST {
      log local0. [string length {[call p]}]
  }
  ```
- `tcl callgraph` on base: no edge. On fixed: `::when::HTTP_REQUEST -> ::p`, and O124 on `p` disappears.
- `{[call p]}` at 3:32-3:40 (1-based) is a braced word and is never substituted, so `p` is never called.
- Why it is wrong: the PR's own comment says "a braced word is not substituted". Only top-level braced arguments are skipped, not braced words inside a nested `[...]`.
- Plain Tcl is affected too: `proc a {} { puts [string length {[helper]}] }` gives edge `::a -> ::helper` on fixed and none on base (`repro/n1.tcl`).
- Impact: low. It is a conservative false negative (a dead proc kept, a spurious call-graph edge).

### Exposed (claimed area, unchanged)

**E1. C141 does not cover reads inside a command substitution in a condition.**
- Repro `repro/e1.irul`:
  ```
  when CLIENT_ACCEPTED {
      set mode "a1"
  }
  when HTTP_REQUEST {
      if {[string match "a*" $mode]} { log local0. one }
  }
  ```
- `tcl diag`, fixed and base alike: W211 2:9 "set but never used" and W210 5:8 "read before it is set".
- `tcl opt --profile full` deletes `set mode "a1"`.
- Expected: no diagnostics and the write kept, exactly as the `log local0. "mode=$mode"` twin.
- Affected shapes (cond differs from twin on fixed; each ran in 2 event pairs, 36 fixtures):
  - `[string match|length … $v]`
  - `[llength|lindex $v]`
  - `[class match $v …]`
  - `[HTTP::header value $v]`
  - `[call proc $v]` (`c141_proc_cond_0_c`)
  - `[expr {$v ? 1 : 0}]` inside `if {[…]}`
  - `[dict exists $v k]`
  - `switch -- [string tolower $v]`
  - `[catch {expr {$v}}]` (W211 only)
  - `if {"$v" eq "1"}` and `if "$v == 1"` (a quoted word)
  - `while {[incr v] < 3}`
  - `$v(a)` with a literal index (W210 gone, W211 `'mode(a)'` stays)
  - `[string match a* $static::v]` (false W220, IRULE4005 missing)
- Why it is wrong: these are ordinary reads of the earlier event's value. W210 is a warning-severity false positive. The O126 deletion changes rule behaviour.
- Likely cause: the PR collects the branch condition's variables through `condition.vars_with_config`, which does not walk command substitutions or quoted words.

**E2. Loop conditions where the variable has a phi at the loop head are still false positives.**
- Repro `repro/e3.irul`:
  ```
  when CLIENT_ACCEPTED { set mode 1 }
  when HTTP_REQUEST    { while {$mode < 3} { incr mode } }
  ```
  (the repro file has the usual line layout).
- Both binaries give W211 2:9 and W210 5:11, and `opt` removes the write.
- Same for `for {} {$mode < 3} {incr mode} {}` and `while {$mode < 3} { set mode [expr {$mode + 1}] }`.
- On the first iteration the condition reads the earlier event's value. The fix only counts a name whose `exit_versions` entry is 0, and a loop-header phi is nonzero.
- The statement read of a conditionally-set variable has the same limitation (see Older).

**E3. C149 call-edge gaps: calls in `switch`, `foreach`, array-index and quoted-brace substitutions.** `repro/e2.irul`, `repro/e5.irul`:
- `switch [call p] {…}` (e2 line 3, `[` at col 12)
- `foreach x [call p] {…}` (e2 line 4, `[` at col 15)
- `log local0. $a([call p])` (e5 line 4, `[` at col 20)
- `log local0. "{[call p]}"` (e5 line 5, `[` at col 19)
- On fixed there is no call-graph edge for any of them and O124 comments out `p`. `if`/`while` conditions work.
- Why it is wrong: `p` is called, and removing it breaks the rule. The PR only handles ordinary statements, not the control commands lowered separately.

**E4. C179** remains undiagnosed, as stated. `bang.irul` is unchanged on both binaries.

### Older (pre-existing, same in base and fixed, same for statement reads)

- **Phi hides a cross-event import.**
  - Case: `if {…} { set v 1 }` in the reading event, then a read of `$v` that is also set by an earlier event. Fixtures `c141_condsetB_*` and `c141b_bind_set_in_one_branch`.
  - Result: W210 and W211 fire, in the statement form too.
- **`$::mode` is not equated with `mode`.** `c141_globalread_*` gives W211 in both forms.
- **A non-static RULE_INIT variable is silently treated as visible to later events.** `c141b_ruleinit_*` gives no W210; only the IRULE6001 hint shows. Statement form is the same. Semantics need an F5 source.
- **`c149_a53_rule_init`:** O124 reports neither `p` nor `q` when the only event is RULE_INIT.
- **`proc gate {} { if {$mode} …}` reading an event variable:** the earlier write is still removed by O126. Not reproduced with a statement twin, so the semantics are unconfirmed.

## Files

- Fixtures: `fixtures/`, `fixtures2/`, `corpus/`, `part1/`, `repro/`.
- Scripts: `scripts/`
  - `gen_fixtures.py`, `gen_fixtures2.py`;
  - `runall.py` (CLI over all fixtures);
  - `runcorpus.py`;
  - `runlsp.sh`;
  - `check.py`, `check2.py`, `summ.py`, `lspsum.py`.
- Raw results: `results/`
  - `diag-batch.json`, `diag-single.json`, `diag2-*.json`, `opt-cg.json`;
  - `corpus-*.json`, `lsp-summary.json`, `part1-cli.json`;
  - `scores.json`, `changes.tsv`, `check.out`, `repro-run.txt`.
- LSP raw output: `lsp/`.
- Batching note: one `tcl diag` call over many files gives per-file results identical to individual runs, checked on `part1/`. Call graph and `opt` were run per file.
