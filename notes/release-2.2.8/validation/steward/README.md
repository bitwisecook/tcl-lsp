# Steward's program sets

Used to check merges independently of the chunk that made them. Each folder `wNNNN` belongs to PR or issue `NNNN` and holds a generator (`p.py`, mostly) and its hand-written cases. `w77` and `w92` are older general sets, packed; run `w77/run.sh` with `bash`. `w299` is the set for #3299.

- The scripts contain paths of the old session (`/tmp/claude-0/s/297483460055/scratchpad`) and names of binaries there. Change both before use.
- Run a script from its own folder. Split the large sets and run the parts in the background: `w3271n` is 4,050 programs per release.
- A program counts only if tclsh gives a result for the original. Compare the original with the output of `tcl opt` or `tcl minify` under the same tclsh.
- `w3358/h.tcl` stands in for the connection of a BIG-IP. It needs the namespaces `HTTP`, `IP` and `LB`; without them every program "agrees" because both sides fail.
- First run a set on a build that is known to be wrong. If nothing fails, the set is broken.

## Last results

| Set | Result |
| --- | --- |
| `w3392` on `b1337f041` | `tclvm` 531 of 533 on 8.6, 9.0 and 9.1 (435 before), 352 of 354 on 8.4, 293 of 293 after `tcl opt`. The two left on 8.6 to 9.1 are #3443; the two on 8.4 are a `continue` in a `for` step. Accepted |
| `w3410` on `b1337f041` | 561 of 565 on 8.4, 8.6 and 9.0 (364 before). Not run on 9.1. The four left are #3444. Accepted |
| `w3358` on `08636d0f1` (#3402) | 564 iRules, 0 wrong; 267 wrong on `b1337f041`. With `NEW=1`, 1,080 more: 16 differ, all `uplevel #0`, which on BIG-IP does not see event variables. Accepted. Right on `efd65ec11` too (276 run) |
| `w3391` on `efd65ec11` (#3391) | 1,400 programs on each of 8.4, 8.6 and 9.0: 174 wrong, all #3271; 825 wrong before on 8.6, none worse. Accepted |
| `w3424` on `470e0631f` (#3424) | 900 programs on 8.6 and 300 on 8.4, 0 wrong; 56 of the first 150 wrong on `08636d0f1`. Accepted |
| `w3448` on `2268368753` (#3448) | 3,997 programs in `tclvm` on 8.6: 67 wrong, all #3505; 1,651 wrong on `470e0631f`, none newly wrong. A quarter on 8.4 (17 of 1,000) and 9.0 (18 of 999) shows the same family. Accepted |
| `w3417` on `113a5c631f` (#3417) | 2,040 runs on 8.6 and 292 each on 8.4 and 9.0, `opt` and `minify`: 0 wrong. On `2268368753` 13 of 292 wrong, on v2.2.7 all 292. Accepted |
| #3509 on `bdd432388a` | `cross_version_vars_e2e` 44 of 44 under `C`, Latin-1 and UTF-8; the old test file fails under each. Accepted |
| `w3271n` on `a377c93fd` with `b1337f041` (#3419, not merged) | 3,690 of 4,050 on 8.6, 2,640 of 2,896 on 8.4, 3,280 of 3,600 on 9.0. Every failure is #3346. **Run again after the merge** |
| `w3439`, `w3446` on `b1337f041` | 30 of 150 and 42 of 135 wrong. Not fixed yet |

`cycle.sh` collects the facts for one watch cycle.
