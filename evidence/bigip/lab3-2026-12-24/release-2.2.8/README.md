# Lab questions from the 2.2.8 work

**All fifteen questions were answered on 24 December 2026** on lab3 (BIG-IP VE 21.1.0.4 build 0.0.3), by chunk 00. The twelve files here hold their answers. The answers to the three questions on the register (`evidence/bigip/questions/` on `bigip-21-question-answers`) are in [register-answers-2026-12-24.md](register-answers-2026-12-24.md), until they may be copied there.

The later test of 154 shortened command forms is in [irule-abbreviations/](irule-abbreviations/README.md) (#3490).

The [second round](second-round/README.md) of the same day covers every open issue and the chunks' later questions.

Two answers differ from what was expected:

- **The rule loader refuses every shortened `lsearch` option** (`-e`, `-ex`, `-g`, ...): `invalid switch: "-e"`. A minified iRule that has one does not load.
- **`incr` in TMM adds in 64 bits.** The 32-bit wrap of stock Tcl 8.4 does not happen, so #3240 cannot occur in an iRule.

| # | Question | Asked by | Rules |
|---|---|---|---|
| 1 | [Does `[catch {pool $mode}]` in `HTTP_REQUEST` read a variable that `CLIENT_ACCEPTED` set, and what does the client see when the `set` is missing?](pool-name-from-earlier-event.md) | chunk 02, LAB (7); #3358, #3166 | 2 |
| 2 | [Does a variable written in `HTTP_RESPONSE` or `LB_SELECTED` reach the next request, and one written in `HTTP_REQUEST` reach `CLIENT_CLOSED`?](variable-written-in-later-event.md) | chunk 02, LAB (1) and (2); #3390 | 3 |
| 3 | [Does an `after` script read the value a variable has when the script runs, and may `after` be used in `CLIENT_ACCEPTED`?](after-callback-reads-current-value.md) | chunk 02, LAB (5); #3358 | 2 |
| 4 | [Do `upvar 0`, `set $n`, `info vars` and `array names` in `HTTP_REQUEST` see variables that `CLIENT_ACCEPTED` set?](linked-and-computed-reads-across-events.md) | chunk 02, LAB (9); #3397 | 3 |
| 5 | [When is an unbraced `elseif $x==1` condition substituted: before the first test, or when it is reached?](unbraced-elseif-condition.md) | chunk 08, LAB; #3340 | 1 |
| 6 | [Does `expr $s` in an iRule read a variable that is named in the text of `s`?](expr-reads-variable-from-text.md) | chunk 11, LAB (c); #3296 | 1 |
| 7 | [Does `upvar 0 ::n m` in a `call`ed proc write the global?](upvar-zero-global-through-call.md) | chunk 11, LAB (b); #3436 | 1 |
| 8 | [Does `[call p]` run once in a `switch` subject, a `foreach` list, an array index and a quoted word?](call-result-in-switch-and-foreach.md) | chunk 02, LAB (8); #3167 | 1 |
| 9 | [Does `CLIENTSSL_HANDSHAKE` fire again after `SSL::renegotiate` and see a variable from `HTTP_REQUEST`?](handshake-event-after-request.md) | chunk 02, LAB (6); #3390 | 1 |
| 10 | [Which variable do a nested script, a computed `foreach` name and a computed `upvar` element write in a proc on TMM?](nested-script-and-computed-name-writes.md) | chunk 01, LAB; #3271, #3272 | 1 |
| 11 | [Does `trace variable` load in an iRule, and does the trace run?](trace-in-irule.md) | chunk 08, LAB 4; #3294 | 1 |
| 12 | [Does `incr` overflow differently when `foreach`, not `set`, stored the number?](incr-overflow-after-foreach.md) | chunk 03, LAB-03.1; #3240 | 1 |

## Already answered on 21.1.0.1, do not run again

These were on the chunks' lists. The answers are in `evidence/bigip/questions/` on `bigip-21-question-answers`.

| Asked | Answer | File |
|---|---|---|
| 02 (4): order of default-priority handlers for one event in one rule | The loader refuses them: `Duplicate event`. An explicit `priority 500` beside a default one is refused too. 02 expected them to run in file order; such a rule never loads, so the order in #3402 does no harm | `hud-two-handlers-one-rule.md` |
| 08 (3): a proc writes the caller's variable through `upvar 1` | It does. So #3457 is a real miscompile. #3432 fixes it | `proc-upvar-frame.md` |
| 02 (12): do two iRules on one virtual server share variables? | Yes, also for the next keep-alive request. This is the premise of the maintainer question on O126 | `hud-event-disable-scope.md` |
| 02 (11): `static::` across connections | Each TMM keeps its own value from connection to connection | `ts01-per-tmm-state.md` |
| 02 (10): an uncaught error in a handler | The client is reset and later handlers do not run | `irules-error-codes.md` |
| 11 (a): `errorCode` and `errorInfo` after a caught `error` | Both are set | `irules-error-codes.md` |
| First row of #3390: a variable from `HTTP_REQUEST` in the next request | It is still set | `field-lifetimes-keepalive.md` |
| #3352: a top-level `set` | It is refused before the rule loader | `rule-loader-top-level-statements.md` |

02 (3), whether `CLIENT_ACCEPTED` runs once per client connection, is covered by `both-leg-event-order.md`.

## Older questions still open there

- `expr-other-prefix-operators-before-word-comparison.md` (#2165): answered in the second round.
- `bare-variable-name-high-bytes.md` (#2667, C23): answered in the second round.
- Partly answered: `21-1-shipped-base-objects.md`, `21-1-shipped-profile-defaults.md`, `21-1-reference-edge-evidence.md`, `corpus-f5-rule-procedures.md`.
