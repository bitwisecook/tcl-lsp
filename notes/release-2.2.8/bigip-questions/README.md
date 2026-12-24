# Lab questions from the 2.2.8 work

Fifteen open questions, most useful first. Each file has the rules to load, the traffic, the expected log lines and what another result means. They use the template of `evidence/bigip/questions/` on `bigip-21-question-answers` and can be copied there unchanged. **None blocks a merge or the release**, but a refusal in number 1 or 2 would make a new (2.2.8) issue, because it breaks minified rules.

Replace `VS`, `PORT` and `POOL`. The `bq` driver (`scripts/dev/bigip-probes/bq/`) creates and removes its own objects.

| # | Question | Asked by | Rules |
|---|---|---|---|
| 1 | [Does the rule loader accept a minified iRule: `proc p {n}{…}` with no space, and `};when` on one line?](minified-rule-loads.md) | chunk 14, board item L14.3; #3352 (closed by #3388) | 4 |
| 2 | [Does TMM accept the shortened words that `tcl minify` writes: `switch -g`, `lsearch -e`, `clock se`, `info ex`, `string tol`, `string le`?](minified-option-and-subcommand-words.md) | chunk 14, board item L14.4; #3388 | 1 |
| 3 | [Does `[catch {pool $mode}]` in `HTTP_REQUEST` read a variable that `CLIENT_ACCEPTED` set, and what does the client see when the `set` is missing?](pool-name-from-earlier-event.md) | chunk 02, LAB (7); #3358, #3166 | 2 |
| 4 | [Does `upvar 1` in a `call`ed proc read a variable that an earlier event set, and do the computed forms load?](upvar-in-called-proc-from-later-event.md) | chunk 14, L14.1 and L14.2; chunk 08, LAB 2; #3393, #3293, #3452 | 5 |
| 5 | [Does a variable written in `HTTP_RESPONSE` or `LB_SELECTED` reach the next request, and one written in `HTTP_REQUEST` reach `CLIENT_CLOSED`?](variable-written-in-later-event.md) | chunk 02, LAB (1) and (2); #3390 | 3 |
| 6 | [Does an `after` script read the value a variable has when the script runs, and may `after` be used in `CLIENT_ACCEPTED`?](after-callback-reads-current-value.md) | chunk 02, LAB (5); #3358 | 2 |
| 7 | [Do `upvar 0`, `set $n`, `info vars` and `array names` in `HTTP_REQUEST` see variables that `CLIENT_ACCEPTED` set?](linked-and-computed-reads-across-events.md) | chunk 02, LAB (9); #3397 | 3 |
| 8 | [When is an unbraced `elseif $x==1` condition substituted: before the first test, or when it is reached?](unbraced-elseif-condition.md) | chunk 08, LAB; #3340 | 1 |
| 9 | [Does `expr $s` in an iRule read a variable that is named in the text of `s`?](expr-reads-variable-from-text.md) | chunk 11, LAB (c); #3296 | 1 |
| 10 | [Does `upvar 0 ::n m` in a `call`ed proc write the global?](upvar-zero-global-through-call.md) | chunk 11, LAB (b); #3436 | 1 |
| 11 | [Does `[call p]` run once in a `switch` subject, a `foreach` list, an array index and a quoted word?](call-result-in-switch-and-foreach.md) | chunk 02, LAB (8); #3167 | 1 |
| 12 | [Does `CLIENTSSL_HANDSHAKE` fire again after `SSL::renegotiate` and see a variable from `HTTP_REQUEST`?](handshake-event-after-request.md) | chunk 02, LAB (6); #3390 | 1 |
| 13 | [Which variable do a nested script, a computed `foreach` name and a computed `upvar` element write in a proc on TMM?](nested-script-and-computed-name-writes.md) | chunk 01, LAB; #3271, #3272 | 1 |
| 14 | [Does `trace variable` load in an iRule, and does the trace run?](trace-in-irule.md) | chunk 08, LAB 4; #3294 | 1 |
| 15 | [Does `incr` overflow differently when `foreach`, not `set`, stored the number?](incr-overflow-after-foreach.md) | chunk 03, LAB-03.1; #3240 | 1 |

## Already answered on 21.1.0.1, do not run again

These were on the chunks' lists. The answers are in `evidence/bigip/questions/` on `bigip-21-question-answers`.

| Asked | Answer | File |
|---|---|---|
| 02 (4): order of default-priority handlers for one event in one rule | The loader refuses them: `Duplicate event`. An explicit `priority 500` beside a default one is refused too. 02 expected them to run in file order; such a rule never loads, so the order in #3402 does no harm | `hud-two-handlers-one-rule.md` |
| 08 (3): a proc writes the caller's variable through `upvar 1` | It does. The rewrite that 08 describes on #3393 is therefore wrong on the device | `proc-upvar-frame.md` |
| 02 (12): do two iRules on one virtual server share variables? | Yes, also for the next keep-alive request. This is the premise of the maintainer question on O126 | `hud-event-disable-scope.md` |
| 02 (11): `static::` across connections | Each TMM keeps its own value from connection to connection | `ts01-per-tmm-state.md` |
| 02 (10): an uncaught error in a handler | The client is reset and later handlers do not run | `irules-error-codes.md` |
| 11 (a): `errorCode` and `errorInfo` after a caught `error` | Both are set | `irules-error-codes.md` |
| First row of #3390: a variable from `HTTP_REQUEST` in the next request | It is still set | `field-lifetimes-keepalive.md` |
| #3352: a top-level `set` | It is refused before the rule loader | `rule-loader-top-level-statements.md` |

02 (3), whether `CLIENT_ACCEPTED` runs once per client connection, is covered by `both-leg-event-order.md`.

## Older questions still open there

- `expr-other-prefix-operators-before-word-comparison.md` (#2165): complete, needs only `RULE_INIT`.
- `bare-variable-name-high-bytes.md` (#2667, C23).
- Partly answered: `21-1-shipped-base-objects.md`, `21-1-shipped-profile-defaults.md`, `21-1-reference-edge-evidence.md`, `corpus-f5-rule-procedures.md`.
