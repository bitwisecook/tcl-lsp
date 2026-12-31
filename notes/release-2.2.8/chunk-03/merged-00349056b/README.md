# PR #3748 on `rust` `00349056b5`: #3675 and the 8.4 doubles

Clean `ci` build (`tcl 2.2.7-3358+g00349056`). `replay.py` compares each program with its `tcl opt` output, by default and with `--profile full`; both give the same numbers. "Before" is `e7bc2978d0`. Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

| Set | Before | On the merge |
| --- | ---: | ---: |
| `names`, Tcl 8.5 to 9.1, Tcllib 2.0 | 520/660 | 636/660 |
| `names`, Tcl 8.4, stand-ins for the packages (`lib84`) | 115/165 | 115/165 |
| `doubles`, Tcl 8.4 | 537/594 | 568/594 |
| `doubles`, Tcl 8.5 to 9.1, error wording aside | 2376/2376 | 2376/2376 |

Left:

1. The 24 `names` on 8.5 to 9.1 are 6 programs where `append` builds the name, so the file never spells it. The rule of #3675 doesn't cover that.
2. With `--dialect tcl8.4` nothing has changed, and a literal name (#3514) is wrong too. `CfgBuilder::extend_passed_names` returns when the command doesn't resolve in the dialect, and the Tcllib entries don't on 8.4. `f5-iapps` and `f5-irules` do the same.
3. The 26 `doubles` are `+($b)` and `!!$b`, simplified to `$b` (O113, O110), and `$b + 0` for `1e400`.

Names: `names.txt`, `names-8.4.txt`, `doubles.txt`.
