# Validation of #2263 / PR #3058 (nested `[unset x]` kill)

**Verdict: PASS** (fix verified; two non-blocking observations below, both outside the fix's scope or conservative).

## Binaries used (no run straddled the switch)
| Part | Commit of /home/user/rc | Binary mtime | Window |
|---|---|---|---|
| Chunk replay rerun (450), W210 diag, my 1675-run matrix (`run.py`) | `d2c967d87e` (#3058 merge) | `tcl` 21:27:09Z | finished 21:42Z / 21:45Z / 21:57:30Z |
| Post-switch spot check: `tcl opt` full+aggressive, tcl9.0, all 67 fixtures (134 runs), optimised source compared to the stored results | `d457b2d05f` (#3058 + #3068, runtime array subcommands) | `tcl` 21:58:25Z | after 21:58Z; 0 differences |
| v33 single probe | `d457b2d05f` | 21:58:25Z | same output as stored |

Steward moved rc at ~21:57Z; `results.json` was written 21:57:30Z, before the 21:58:25Z rebuild, so nothing was re-run in full. #3068 is unrelated to the optimiser; the spot check confirms identical output. `--require-fresh` was not used (it checks the tcl-lsp checkout, not rc); freshness rests on rc HEAD plus binary mtimes. Pinned tclsh: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

## 1. Chunk replay (notes/2263)
- **The shipped `replay.sh` is broken as written.** The inner `for f in err res` overwrites the outer loop variable `f`; run verbatim it reports `total=450 changed=432` (the `cp: cannot stat 'res'` errors). The recorded `replay-d2c967d8.txt` claims changed=0, so it came from a different copy of the script. Renaming the inner variable (`ext`) in a scratch copy gives **total=450 changed=0**, so the 450/450 claim reproduces.
- **Normalisation:** one `sed` turns `opt.tcl` into `orig.tcl` in stderr and in the `source` result. It is only applied to stderr and the result file. Stdout and rc are compared raw. Raw stderr differs in 280 dirs, and every one contains `opt.tcl` in the trace. After the sed all match, so it hides nothing but the file name.
- **Weak coverage:** only 44/450 replay runs rewrote anything (control-16, control-18, existence-13). The 11 host fixtures are left unrewritten, which is the correct outcome but tests only "does not fold".

## 2. My matrix
67 fixtures in `fx/` (proc and top level), 5 releases, 5 profiles = **1675 runs, 0 mismatches** (stdout, stderr normalised the same way, rc; `stderr_eq_raw` kept in results.json). 270 runs had a rewritten source. 0 `tcl opt` failures. Nesting covered: cmd subst, `if`/`elseif`/`while`/`for`-init conditions, `switch` subject and arms, `expr` (incl. `&&` and `?:`), `foreach` list and body, `catch`, `try` body/finally/on error, `eval`, `uplevel`, `upvar`, `global`, computed names (`$n`, `${n}a`), `-nocomplain`, multi-variable `unset a x b`, array element and whole array, `array unset`, `dict unset`, list-in-list nesting, string interpolation, `return [unset x]`, `info exists` after, re-`set` after.
Controls that must still fold did fold O102: v16, v32, v40, v41, v43, v61 (re-set then read gives 2/9 as tclsh).

## 3. W210 (tcl diag, 8.6 and 9.1, 1-based)
W210 appears for statement-form `unset` and for `unset` in `catch`/`try`/`foreach` bodies and `for` init (v08, v10, v14, v42, v48); tclsh raises "no such variable" on every one of those reads, so these are correct. **No W210** for a read after a nested `[unset x]` in a command substitution, `if`/`while` condition, `switch` subject, `expr`, `&&`, `?:`, `upvar`, `global`, computed name, array element (v01-v07, v12, v13, v15, v19-v23, v27-v31, v34, v36, v44-v47, v49, v50): tclsh raises an error on each (false negatives). This is the stated, conservative residual (a bound prior version is only a may-definition). It is a missed warning, not a miscompile, and is out of scope of #2263 as scoped by the chunk.

## Mismatch table
None found. Observations:

| # | Repro (full profile, any release) | Original | Optimised | In scope? |
|---|---|---|---|---|
| 1 | v33: `proc p {} { set x 1; puts [unset x]; set x 2; puts [expr {$x + 1}] }; p` | `\n3` | identical (no fold) | Missed optimisation only. `set x 2; puts [expr {$x + 1}]` alone folds to `puts 3`; after a nested unset it does not, although v32/v43 do fold `puts $x`. Conservative, outside the bug. |
| 2 | shipped `replay.sh` | claims 450/450 | prints changed=432 | Receipt defect, not product. |

## Files
`run.py`, `results.json`, `w210.py`, `w210.json`, `fx/*.tcl`. Scratch: /tmp/claude-0/s/252694261972/scratchpad/v2263.
