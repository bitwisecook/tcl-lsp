# Validation: #3195 (#3191 C348 and #3190 C349), merged as 3d01e59e, compared with base 2f0d5f22

Validator: Opus. The steward hand-verified the remaining miscompile with tclsh 8.6 and 9.1 and `tcl opt` on merged, base and b1051336.

**Verdict: PARTIAL.** The fix works for every targeted form and causes no regression. A neighbouring miscompile is still present; it is older and filed as #3198 (C351).

- **PR tests:** 64/64 pass.
- **Old fixtures:** 386 fixtures, 1841 runs. Merged has 0 mismatches, compared with 24 on base and 245 on b1051336. All 8 tailcall fixtures are fixed, and none went from correct to wrong.
- **New fixtures:** 72 new tailcall fixtures, covering chains, control-flow bodies, aliases, ensembles, TclOO, `apply`, `yieldto`, recursion and dead-store elimination. Merged has 0 mismatches.
- **#3198 (C351), older:** a tailcalled command's relative `uplevel 1`/`upvar 1`, or a target's `upvar 2`, reaches the caller's caller. That frame's read is still folded, and so are its dead stores. Merged, base and b1051336 all have this.
- **Lost folds:**
  - The 6 legal folds lost in the old fixtures and 3 in the new ones all come from widening every tailcall, including tailcalls to pure targets.
  - This is a conservative precision loss and is recorded in #3198.
  - Outputs for non-tailcall fixtures are byte-identical.
