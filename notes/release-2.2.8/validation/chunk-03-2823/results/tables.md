## CLI totals (T100/T105 at the sink line; truth = tclsh per release)

| binary | dialect | TP | FN | TN | FP | N/A | ERR |
|---|---|---|---|---|---|---|---|
| base | tcl8.4 | 54 | 307 | 102 | 8 | 68 | 0 |
| base | tcl8.5 | 62 | 362 | 105 | 8 | 2 | 0 |
| base | tcl8.6 | 62 | 390 | 105 | 8 | 1 | 2 |
| base | tcl9.0 | 62 | 362 | 107 | 8 | 0 | 0 |
| base | tcl9.1 | 62 | 389 | 107 | 8 | 0 | 2 |
| **base** | **all** | 302 | 1810 | 526 | 40 | 71 | 4 |
| fixed | tcl8.4 | 232 | 129 | 100 | 10 | 68 | 0 |
| fixed | tcl8.5 | 282 | 142 | 103 | 10 | 2 | 0 |
| fixed | tcl8.6 | 309 | 143 | 103 | 10 | 1 | 2 |
| fixed | tcl9.0 | 282 | 142 | 104 | 11 | 0 | 0 |
| fixed | tcl9.1 | 309 | 143 | 104 | 11 | 0 | 1 |
| **fixed** | **all** | 1414 | 699 | 514 | 52 | 71 | 3 |

## CLI by fixture category (all five dialects)

| category | fixtures | base TP/FN/TN/FP | fixed TP/FN/TN/FP |
|---|---|---|---|
| A-alias-writer | 132 | 0/620/0/0 | 510/110/0/0 |
| B-toplevel | 39 | 10/131/48/0 | 96/45/48/0 |
| C-chain | 27 | 0/125/10/0 | 125/0/10/0 |
| D-array | 43 | 0/149/65/0 | 20/129/65/0 |
| E-sink | 48 | 39/197/0/0 | 156/80/0/0 |
| F-source | 36 | 28/131/0/0 | 99/60/0/0 |
| G-control | 44 | 0/0/189/30 | 0/0/189/30 |
| G-tp | 31 | 59/94/0/0 | 113/40/0/0 |
| H-crossproc | 20 | 0/79/20/0 | 0/79/20/0 |
| I-perf | 29 | 0/54/0/0 | 53/2/0/0 |
| K-fn-hunt | 19 | 5/85/2/0 | 56/34/0/2 |
| K-fp-hunt | 40 | 0/10/187/0 | 5/5/177/10 |
| L-direct | 36 | 101/75/0/0 | 101/75/0/0 |
| M-direct-analogue | 27 | 60/60/5/10 | 80/40/5/10 |

## Changed between base and fixed: 249 fixtures (1131 fixture x dialect cells)

verdict counts (cells): improvement=1111, neutral (no oracle truth)=8, regression=12

| fixture | dialects | base -> fixed | verdict |
|---|---|---|---|
| a-chain3-append-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-chain3-append-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-chain3-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-chain3-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-chain3-gets-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-chain3-gets-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-chain3-lappend-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-chain3-lappend-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-chain3-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-chain3-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-append-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-append-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-gets-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-gets-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-lappend-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-lappend-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-append-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-append-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-gets-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-gets-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-lappend-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-lappend-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-global_multi-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-append-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-append-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-gets-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-gets-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-lappend-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-lappend-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-set-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsupvar-set-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-append-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-append-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-gets-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-gets-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-lappend-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-lappend-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-nsvar-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-append-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-append-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-foreach-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-foreach-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-gets-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-gets-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-lappend-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-lappend-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-lassign-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-lassign-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-read-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-read-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar0-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_catch-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_catch-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-append-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-append-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-gets-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-gets-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-lappend-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-lappend-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_cmdsub-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-append-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-append-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-gets-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-gets-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-lappend-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-lappend-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_hash0-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-append-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-append-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-gets-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-gets-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-lappend-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-lappend-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_in_if-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-append-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-append-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-dictset-fwd | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-dictset-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-gets-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-gets-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-lappend-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-lappend-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-set-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| a-upvar_multi-set-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-global-toplevel-multi | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-global-toplevel-noop | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-global-toplevel-noop-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-namespace-upvar-abs | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-namespace-upvar-rel-toplevel | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-namespace-upvar-rev | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-nseval-sink-inside | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-nseval-sink-inside-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-nsupvar-relative-inside-nseval | 8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-root-colon-write-x | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-root-x-write-colon | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-upvar-0-toplevel | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-upvar-0-toplevel-colon | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-upvar-0-toplevel-colon-read | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-upvar-0-toplevel-relns-target | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-upvar-0-toplevel-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-upvar-hash0-toplevel | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| b-upvar-qualified-target-in-ns | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-10-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-10-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-12-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-12-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-16-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-16-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-2-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-2-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-20-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-20-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-3-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-3-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-32-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-32-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-5-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-5-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-64-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-64-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-8-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-8-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-global-upvar | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-global-upvar-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-hash0-then-0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-chain-relinked-reads-new | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| c-two-aliases-same-target | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| d-arr-append-var-key-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| d-arr-gets-var-key-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| d-arr-lappend-var-key-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| d-arr-set-var-key-fwd | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-apply-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP; NA->NA | improvement; neutral (no oracle truth) |
| e-sink-apply-root | 8.4,8.5,8.6,9.0,9.1 | FN->TP; NA->NA | improvement; neutral (no oracle truth) |
| e-sink-apply-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP; NA->NA | improvement; neutral (no oracle truth) |
| e-sink-eval-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-eval-root | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-eval-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-exec-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-exec-root | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-exec-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-expr-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-expr-root | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-expr-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-interp-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-interp-root | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-interp-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-source-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-source-root | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-source-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-subst-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-subst-root | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-subst-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-uplevel-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-uplevel-root | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| e-sink-uplevel-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-argv-top-root | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-argv-top-root-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-argv-top-via-alias | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-chan_gets-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP; NA->NA | improvement; neutral (no oracle truth) |
| f-src-chan_gets-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP; NA->NA | improvement; neutral (no oracle truth) |
| f-src-chan_read-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP; NA->NA | improvement; neutral (no oracle truth) |
| f-src-chan_read-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP; NA->NA | improvement; neutral (no oracle truth) |
| f-src-env_g-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-env_g-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-exec-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-exec-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-gets-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-gets-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-read-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| f-src-read-upvar0 | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-foreach-multi-var-alias | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-global-via-variable-top | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-link-in-branch-may-alias | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-link-in-branch-may-alias-other | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-link-in-loop | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-overwrite-in-untaken-branch | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-set-via-subst-link | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-shadowed-set | 8.4,8.5,8.6,9.0,9.1 | FN->TP; NA->NA | improvement; neutral (no oracle truth) |
| g-while-loop-alias | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-write-in-loop-read-after | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| g-write-in-loop-read-in-loop | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| i-branches-100 | 8.6,9.1 | FN->TP | improvement |
| i-branches-500 | 8.6,9.1 | FN->TP | improvement |
| i-chain-10-proc | 8.6,9.1 | FN->TP | improvement |
| i-chain-100-proc | 8.6,9.1 | FN->TP | improvement |
| i-chain-200-proc | 8.6,9.1 | FN->TP | improvement |
| i-chain-40-proc | 8.6,9.1 | FN->TP | improvement |
| i-diamonds-12 | 8.6,9.1 | FN->TP | improvement |
| i-diamonds-20 | 8.6,9.1 | FN->TP | improvement |
| i-diamonds-28 | 8.6,9.1 | FN->TP | improvement |
| i-diamonds-6 | 8.6,9.1 | FN->TP | improvement |
| i-loops-10 | 8.6,9.1 | FN->TP | improvement |
| i-loops-3 | 8.6,9.1 | FN->TP | improvement |
| i-loops-6 | 8.6,9.1 | FN->TP | improvement |
| i-many-aliases-one-cell-100 | 8.6,9.1 | FN->TP | improvement |
| i-many-aliases-one-cell-1000 | 8.6,9.1 | FN->TP | improvement |
| i-many-aliases-one-cell-400 | 8.6,9.1 | FN->TP | improvement |
| i-readers-100 | 8.6,9.1 | FN->TP | improvement |
| i-readers-1500 | 8.6,9.1 | FN->TP | improvement |
| i-readers-400 | 8.6,9.1 | FN->TP | improvement |
| i-root-many-300 | 8.6,9.1 | FN->TP | improvement |
| i-wide-200 | 8.6,9.1 | FN->TP | improvement |
| i-wide-50 | 8.6,9.1 | FN->TP | improvement |
| i-wide-600 | 8.6,9.1 | FN->TP | improvement |
| i-wide-global-200 | 8.6,9.1 | FN->TP | improvement |
| i-wide-global-50 | 8.6,9.1 | FN->TP | improvement |
| i-wide-global-600 | 8.6,9.1 | FN->TP | improvement |
| k-alias-in-try | 8.6,9.0,9.1 | FN->TP | improvement |
| k-alias-of-loop-var | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| k-eval-wrapped-link | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| k-eval-wrapped-relink-then-write | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| k-foreach-empty-write | 8.4,8.5,8.6,9.0,9.1 | TN->FP | regression |
| k-nseval-global-link-colon-read | 8.4,8.5,8.6,9.0,9.1 | FN->TP; TN->FP | improvement; regression |
| k-nsproc-variable-vs-global-pos | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| k-self-link-global | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| k-sink-braced-expr | 8.4,8.5,8.6,9.0,9.1 | TN->FP | regression |
| k-sink-eval-copy-after-pos | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| k-sink-eval-copy-of-alias | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| k-sink-list-eval | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| k-sink-quoted-eval | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| k-uplevel0-wrapped-link | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| m-alias-ns-abs | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| m-alias-ns-abs-rev | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| m-alias-ns-var-in-nsproc | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |
| m-alias-open-bare | 8.4,8.5,8.6,9.0,9.1 | FN->TP | improvement |

## Fixed: every FN / FP cell

| fixture | known | FN dialects | FP dialects | base FN/FP same? |
|---|---|---|---|---|
| a-dyn_alias-set-fwd | 3095-residual | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-dyn_alias-set-rev | 3095-residual | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-dyn_target-set-fwd | 3095-residual | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-dyn_target-set-rev | 3095-residual | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-binscan-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-binscan-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-incr-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-incr-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-regexp-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-regexp-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-regsub-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-regsub-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-scan-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar0-scan-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-append-fwd |  | 8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-append-rev |  | 8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-dictset-fwd |  | 8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-dictset-rev |  | 8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-gets-fwd |  | 8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-gets-rev |  | 8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-lappend-fwd |  | 8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-lappend-rev |  | 8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-set-fwd |  | 8.5,8.6,9.0,9.1 |  | same on base |
| a-upvar_level0_expand-set-rev |  | 8.5,8.6,9.0,9.1 |  | same on base |
| b-nseval-nested-rel |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| b-root-ns-qualified |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| b-root-ns-qualified-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| b-root-triple-colon-read |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| b-root-triple-colon-write |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| b-upvar-0-toplevel-ns-target |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| b-variable-in-nseval-abs-write |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| b-variable-in-nseval-write-abs-read |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| b-variable-toplevel |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-append-elem-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-append-elem-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-append-var-key-elem-alias |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-append-whole-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-append-whole-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-array-set |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-dict-through-alias |  | 8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-gets-elem-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-gets-elem-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-gets-var-key-elem-alias |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-gets-whole-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-gets-whole-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-global-array |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-global-array-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-lappend-elem-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-lappend-elem-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-lappend-var-key-elem-alias |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-lappend-whole-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-lappend-whole-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-ns |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-root |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-set-elem-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-set-elem-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-set-var-key-elem-alias |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-set-whole-fwd |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| d-arr-set-whole-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-after-direct |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-after-global |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-after-root |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-after-upvar0 |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-nseval-direct |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-nseval-global |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-nseval-root |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-nseval-upvar0 |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-open-direct |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-open-global |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-open-root |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-open-upvar0 |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-trace-direct |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-trace-global |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-trace-root |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| e-sink-trace-upvar0 |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-argv_c-direct |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-argv_c-global |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-argv_c-upvar0 |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-argv_g-direct |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-argv_g-global |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-argv_g-upvar0 |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-env-top-root |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-env-top-root-rev |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-env-top-via-alias |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-env_c-direct |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-env_c-global |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| f-src-env_c-upvar0 |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| g-clean-overwrite-chain | 3095 |  | 8.4,8.5,8.6,9.0,9.1 | same on base |
| g-clean-overwrite-global | 3095 |  | 8.4,8.5,8.6,9.0,9.1 | same on base |
| g-clean-overwrite-global-rev | 3095 |  | 8.4,8.5,8.6,9.0,9.1 | same on base |
| g-clean-overwrite-other-spelling | 3095 |  | 8.4,8.5,8.6,9.0,9.1 | same on base |
| g-clean-overwrite-root | 3095 |  | 8.4,8.5,8.6,9.0,9.1 | same on base |
| g-clean-overwrite-root2 | 3095 |  | 8.4,8.5,8.6,9.0,9.1 | same on base |
| g-global-cross |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| g-interp-alias-upvar |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| g-proc-arg-passed-by-name-upvar |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| g-trace-write |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| g-upvar-hash0-cross |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| g-upvar-level1-in-top |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| g-write-through-uplevel-alias |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| g-write-through-uplevel-global |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-apply-lambda-upvar |  | 8.5,8.6,9.0,9.1 |  | same on base |
| h-caller-writes-helper-sinks |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-caller-writes-helper-sinks-byname |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-helper-global-write-proc-sink |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-helper-global-write-proc-sink-colon |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-helper-global-write-top-sink |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-helper-global-write-top-sink-colon |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-helper-ns-var |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-helper-ns-var-sink-inside |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-helper-upvar1-write |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-helper-upvar1-write-byname |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-top-writes-helper-sinks-colon |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-top-writes-helper-sinks-global |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-uplevel-body-sink |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-upvar-chain-through-callee |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| h-upvar2-two-levels |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| i-array-300 |  | 8.6,9.1 |  | same on base |
| k-alias-created-in-loop-pos |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| k-apply-wrapped-link |  | 8.5,8.6,9.0,9.1 |  | same on base |
| k-arr-alias-wholearray-pos |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| k-foreach-empty-write |  |  | 8.4,8.5,8.6,9.0,9.1 | DIFFERS from base |
| k-nseval-global-link-colon-read |  |  | 9.0,9.1 | DIFFERS from base |
| k-nseval-global-link-x |  | 9.0,9.1 |  | same on base |
| k-nseval-x-vs-colon-x |  | 8.4,8.5,8.6 |  | same on base |
| k-sink-braced-expr |  |  | 8.4,8.5,8.6,9.0,9.1 | DIFFERS from base |
| k-sink-via-proc-arg |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| k-sink-via-return |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| k-upvar-1-vs-0-same-name |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| k-upvar-2-reaches-outer |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-binscan |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-global-argv-colon |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-global-env-colon |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-incr |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-regexp |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-regsub |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-scan |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-top-argv-colon |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-top-binscan |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-top-env |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-top-env-colon |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-top-incr |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-top-regexp |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-top-regsub |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| l-direct-top-scan |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| m-alias-arg-flow |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| m-alias-return-flow |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| m-braced-expr |  |  | 8.4,8.5,8.6,9.0,9.1 | same on base |
| m-foreach-empty |  |  | 8.4,8.5,8.6,9.0,9.1 | same on base |
| m-global-helper-sink |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| m-global-helper-write |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| m-open-nested-close |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| m-sink-mid-statement |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| m-trace-write |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |
| m-upvar-hash1-nested |  | 8.4,8.5,8.6,9.0,9.1 |  | same on base |

## Stray T100/T105 (on a line other than the sink line), fixed vs base

cells with stray T: base 0, fixed 0
