# Chunk 04: optimiser constants and structure

Each case file holds small programs after `### name` lines. `diff.py` runs a program and its `tcl opt --profile full` output under the pinned tclsh and compares exit code, output and error text. Set `TCL_TREES` to the folder that holds the built `tcl8.4.20` to `tcl9.1.0` trees:

```bash
TCL_TREES=tmp python3 diff.py -b path/to/tcl -r 8.4,8.5,8.6,9.0,9.1 -m opt g22.tcl
```

| Key | Issue | PR | `rust` | Title |
|---|---|---|---|---|
| C408 | [#3301](https://github.com/bitwisecook/tcl-lsp/issues/3301#issuecomment-8009566952) | #3360 | `3dcd25f30` | Miscompile: `(a ? b : c) ? d : e` loses its parentheses in `tcl opt` and `tcl minify` |
| C409 | [#3302](https://github.com/bitwisecook/tcl-lsp/issues/3302#issuecomment-8025753699) | #3410 | `b1337f041` | Miscompile: O122 turns recursion into a loop that keeps the previous call's locals |
| C410 | [#3303](https://github.com/bitwisecook/tcl-lsp/issues/3303#issuecomment-8009567371) | #3360 | `3dcd25f30` | Miscompile: O115 unwraps `[expr {A}] - [expr {B}]` as if it were one `[expr {…}]` |
| C411 | [#3304](https://github.com/bitwisecook/tcl-lsp/issues/3304#issuecomment-8009567859) | #3360 | `3dcd25f30` | Miscompile: O101 folds a string `expr` into a command argument without quoting it |
| C412 | [#3306](https://github.com/bitwisecook/tcl-lsp/issues/3306#issuecomment-8009568289) | #3360 | `3dcd25f30` | Miscompile: O100 forwards a braced list into `foreach` as a quoted word, so its `$` and `[…]` run |
| C413 | [#3307](https://github.com/bitwisecook/tcl-lsp/issues/3307#issuecomment-8009568656) | #3360 | `3dcd25f30` | Miscompile: O100 puts an unbalanced brace inside a braced procedure body |
| C414 | [#3308](https://github.com/bitwisecook/tcl-lsp/issues/3308#issuecomment-8025754360) | #3410 | `b1337f041` | Miscompile: removing the last command of a procedure changes its return value |
| C415 | [#3309](https://github.com/bitwisecook/tcl-lsp/issues/3309#issuecomment-8009569149) | #3360 | `3dcd25f30` | Miscompile: O104 drops leading and trailing whitespace when it folds `append l "$x "` |
| C416 | [#3310](https://github.com/bitwisecook/tcl-lsp/issues/3310#issuecomment-8025755005) | #3410 | `b1337f041` | Miscompile: O108 deletes a constant but keeps the later command that reads it |
| C417 | [#3312](https://github.com/bitwisecook/tcl-lsp/issues/3312#issuecomment-8025755779) | #3410 | `b1337f041` | Miscompile: O107 deletes an unbraced `break` or `continue` body and leaves `if {0}` with no body |
| C418 | [#3334](https://github.com/bitwisecook/tcl-lsp/issues/3334#issuecomment-8025756463) | #3410 | `b1337f041` | Miscompile: O112 lets a comment swallow the next command and re-indents strings |
| C381 | [#3336](https://github.com/bitwisecook/tcl-lsp/issues/3336#issuecomment-8009569574) | #3360 | `3dcd25f30` | Miscompile: O100 forwards a quoted `foreach` list that opens on a brace as literal text |
| C419 | [#3339](https://github.com/bitwisecook/tcl-lsp/issues/3339#issuecomment-8025757130) | #3410 | `b1337f041` | Miscompile: O112 unwraps a `switch` whose quoted clause list holds an escaped `$` |
| C420 | [#3350](https://github.com/bitwisecook/tcl-lsp/issues/3350#issuecomment-8025757968) | #3410 | `b1337f041` | Miscompile: O112 deletes a `switch` on an array element with a computed index |
| C421 | [#3357](https://github.com/bitwisecook/tcl-lsp/issues/3357#issuecomment-8009569980) | #3360 | `3dcd25f30` | Miscompile: O101 folds a quoted `expr` that calls a user math function to its own text |
| C385 | [#3367](https://github.com/bitwisecook/tcl-lsp/issues/3367#issuecomment-8009570429) | #3360 | `3dcd25f30` | Miscompile: O115 unwraps an unbraced `[expr $c]`, so the text in `c` is no longer evaluated |
| C422 | [#3382](https://github.com/bitwisecook/tcl-lsp/issues/3382#issuecomment-8013530945) | #3398 | `36697f943` | Miscompile: O113 treats two elements of one array as the same value (`$d(a) < $d(b)` becomes `0`) |

Results on a clean build of `b1337f041`, five releases:

| Files | Programs | Wrong |
|---|---|---|
| `g8`, `g9`, `g22` to `g25`, `gsw`, `gret` (#3410) | 115 | `o100` (#3361) and `d8` (#3386), on every release |
| `t9` (procedures that replace themselves) | 6 | `a5` (#3385) |

`g3`, `gr`, `gn` and `gnan` were replayed on `3dcd25f30` and `g3382` on `36697f943`. In `gr`, `r6` and `r6b` belong to #3340 and `r8name` to #3341. In `gn`, the programs for #3354 and #3356 are fixed later, in #3440.
