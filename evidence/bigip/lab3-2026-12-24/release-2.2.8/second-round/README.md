# Second round on lab3, 2026-12-24

BIG-IP VE 21.1.0.4 build 0.0.3, `info patchlevel` 8.4.6. All open issues and all chunk sections were read for questions that only a device can settle.

| Rule | Question | Result |
|---|---|---|
| `pfx.irul` | Do `~`, unary `-` and `+` bind tighter than a word comparison (register: `expr-other-prefix-operators-before-word-comparison`)? | Yes, all three, on every TMM. `PFX1` `1 1 -1`; `PFX2` `1 1 0`; `PFX3` two errors `can't use non-numeric string as operand of "+"` (`"-"`), then `1`. #3499 |
| `cs.tmsh` | Does `$متغير` read `م` (register: `bare-variable-name-high-bytes`, #2667)? | In scriptd yes, as in Tcl 8.4.20: 10 characters, `prefix` and the rest; `$é` stays text; `$م*3` is 6 |
| `hb1`, `hb3`, `na1`, `na5` | The same in an iRule | It cannot occur. `tmsh load … merge` refuses a rule with a character outside ASCII, even in a comment (`braces are required around the expression`). REST changes `م` to other bytes and refuses `é` (`can't parse TCL script`). The GUI was not tried |
| `hx.irul`, `hx.tcl` | How many hex digits does `\x` take? | Two in words, lists and `subst`, in TMM and scriptd. All in a regular expression. #3497 |
| `lac.irul` | Do `call $q`, `upvar 1`, `[uplevel 1 …]`, `eval $s` with `upvar`, `$t([incr i])` work in an event as in tclsh (#3452, #3457, #3478, #3495, #3405)? | Yes, all |
| `lacv.irul` | `HTTP::respond -v` for `-version` | Loads with a warning; the client gets headers `-v` and `content` and no body. #3490 |
| `smp.irul`, minified | Does a minified rule load over REST? | Not with a proc: `proc p {n}{…}` is refused, every other join loads. #3498 |
| `e11.irul` | 11's cases (a), (b), (c) | `code=A B info=boo`, `n=77`, `s=5` |

`esc.irul`: `08 + 1` in an expression is refused by the loader; `0x7fffffff + 1` is 2147483648.
