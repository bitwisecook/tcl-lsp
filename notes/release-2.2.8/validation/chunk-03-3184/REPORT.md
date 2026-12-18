# Validation: #3193 (#3184 C345), merged as c994f2eb, compared with base 7d3c0a8b

The validator was Opus. The steward spot-checked `u1_if` with tclsh 8.6 and the base and merged `tcl opt` output: tclsh 7, merged 7, base 1.

**Verdict: PASS.**
- The PR's tests pass, 63/63.
- 295 new fixtures (about 1,470 cells, tclsh 8.4–9.1) show 0 mismatches on merged. Base is wrong on 45 of them at 8.6: `if`/`elseif` condition-call shapes and dropped stores ahead of a reader.
- The old 85 fixtures from the #3183 validation are unchanged. The only failures there are the known `tailcall` cases, #3190 and #3191.
- No legal folds were lost, and the 8 controls fold as before.

One conservative over-keep, not filed: a callee that only links (`upvar 1 $v x; return 1`) now keeps the caller's dead stores, because of `has_unresolvable_caller_target` in `caller_frame_barrier`. It is safe.
