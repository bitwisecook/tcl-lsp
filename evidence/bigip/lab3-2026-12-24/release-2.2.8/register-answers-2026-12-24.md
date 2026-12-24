# Answers to the three register questions

Run on 2026-12-24 on lab3, BIG-IP VE 21.1.0.4 build 0.0.3, by chunk 00. Rules loaded with `tmsh load sys config merge`. **Loading through REST was not tried.**

## `rule-loader-minified-spelling`

All six rules load, and each logs what was expected, once per TMM (4): M0 `BNMIN|M0|x`, M1 `BNMIN|M1|x`, M2 `BNMIN|M2|x`, M3 `BNMIN|M3|a` and `BNMIN|M3|b`, M4 `BNMIN|M4|ab|01|2`, M5 `BNMIN|M5|x`. The minifier may write `{n}{` and `};when`.

## `builtin-option-prefixes`

The rule as written is refused:

```
01070151:3: Rule [/Common/tl228_OPT] error: /Common/tl228_OPT:5: error: [invalid switch: "-e"][-e]
/Common/tl228_OPT:6: error: [invalid switch: "-g"][-g]
```

Lines 5 and 6 are `ls-e` and `ls-g`. Without them the rule loads, and the other 18 labels give return code 0 and the expected value.

More forms, one rule each: `lsearch` with `-e`, `-ex`, `-exa`, `-exac`, `-g`, `-gl`, `-glo`, `-r`, `-re` and `-regex` is refused every time, always `invalid switch`. An option in a variable (`lsearch $o {a b} b`) is refused too, with `wrong # args`.

**An `lsearch` option must stay whole in an iRule.** `switch` and `lsort` options, and the subcommands of `clock`, `info`, `array` and `string` that were tested, may be shortened.

## `proc-call-frame-in-later-event`

The rule loads, `$c 1 {...}` included. One `GET /`:

| Label | Result |
|---|---|
| `req-literal`, `req-computed`, `req-uplevel` | `0`, `0` |
| `req-missing` | `1`, `can't read "x": no such variable` |
| `resp-literal`, `resp-uplevel` | `0`, `0` |

All as expected. A proc run by `call` reaches the caller's variables in a later event too, so #3432 is right to keep them.
