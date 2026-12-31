# Replay of merged `rust` fad9e09c7c (#3775) by the steward

Clean build of exactly that commit on Linux, next to 63039a618b (before the merge) and v2.2.7. `result.txt` is the whole output (`m31` is fad9e09c7c, `m30` 63039a618b, `r227` v2.2.7). The programs of the editor's edits and of the earlier issues are in `../merged-63039a618b/`.

## W210 after `scan` and `regexp` (#3770)

`br.py` writes 1,984 programs with a read next to `scan`, `binary scan`, `regexp` and `regexp -inline`, runs each with tclsh and compares with `tcl diag`:

| | False W210 | Reads that fail without a W210 |
|---|---|---|
| fad9e09c7c | 95 | 95 |
| 63039a618b | 877 | 95 |
| v2.2.7 | 182 | 301 |

No true W210 of 63039a618b is lost here, and no false one is left where v2.2.7 is silent. `b2.py` has the near forms; `expr {[scan …] + $r}` is in #3743.

## Editor edits (#3709, #3713)

- **"Extract selection into proc" in 8 loops:** 244 edits, none changes the result.
- **"Inline proc" with 19 forms of a call in the body:** 460 edits, none changes the result.
- **The 37 programs of #3702 to #3715 and 12 more:** 1,609 edits, 26 change the output. 22 are meant so or repair the program, as in the replay before. 4 are wrong and in #3772: "Extract" with `$x eq {$q}`, and "Inline proc" with a function in the namespace's own `tcl::mathfunc`, each on 8.6 and 9.0.

## Repeats

#3734 9 of 9 right, #3729 22 of 22, #3617 no rename breaks a program except the one known form (`def.meth`), #3692, #3715, #3736 and #3741 as before.
