# #3338: a store read only by an expression built at run time

21 programs. On `rust` `569b1f540` with the #3240 branch, 17 lose a store that the text in `$c` reads; `r` (a braced control), `s`, `t` and `u` (`subst`) are right.

Stopping O125 alone is not enough: O102 then forwards the visible read and O109 or O126 deletes the store, as in #3296. Recording the read in `script_mentions.rs` covers O109, O125 and O126 together. `h` also needs #3367 (O115). The O125-only attempt is on `claude/chunk-03-3338` (`d5530471a`).
