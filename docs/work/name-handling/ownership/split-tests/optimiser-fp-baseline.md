# Optimiser false-positive catalogue baseline flags

The historical P02 fallback-on ledger flags these optimiser FP tests as failing. Their matched current integration outcomes, including fallback-off results, are not established by this join; these are possible issues, not diagnosed bugs.

- `fp_opt_01_genuine_simplification_still_fires`
- `fp_opt_06_o100_does_not_propagate_past_cmd_sub_write`
- `fp_opt_09_provably_numeric_var_still_fires`
- `fp_opt_10_provably_int_var_still_fires`
- `fp_opt_12_pure_user_proc_via_my_dispatch_handled_at_word_level`

The [per-test inventory](../split-tests-tcl-optimiser-284-tests.tsv) records the historical flag separately from unknown current integration results and preserves the proposed O284-P13 harness and fixture limits.
