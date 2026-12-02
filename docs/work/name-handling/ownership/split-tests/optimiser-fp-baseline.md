# Optimiser false-positive test baseline

At `fecfa50d5c3b8b2778901b7e90cefe3ccb20f5f4`, 29 of 34 O284-G2 candidates passed and five failed with both fallback settings. Both O106 compiler-check controls passed in both modes and retain their cross-owner placement. The P02 harness explicitly installs the catalogue in both runs. The [exact current test IDs and outcomes](diagnostics-it3-fp-baseline.tsv) and [per-test ledger](../split-tests-tcl-optimiser-284-tests.tsv) preserve the current results and historical fallback-on flags.

- `fp_opt_01_genuine_simplification_still_fires`. O110 integer loop-counter identity simplification was absent.
- `fp_opt_06_o100_does_not_propagate_past_cmd_sub_write`. O100 forwarded y to ab and left x dynamic. All six native interpreters produced two ab lines for the original, emitted and expected forms.
- `fp_opt_09_provably_numeric_var_still_fires`. O110 provably numeric identity simplification was absent.
- `fp_opt_10_provably_int_var_still_fires`. O114 integer increment rewrite was absent.
- `fp_opt_12_pure_user_proc_via_my_dispatch_handled_at_word_level`. The collector returned O103 with 42 and missed the expected O126 unused-store removal.

For FP-OPT-06, Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0 and Jim all print two `ab` lines when calling the original procedure, the recorded rewrite, and the expected doubly forwarded version. The recorded rewrite therefore preserves stdout for this fixture. The test still asserts both O100 forwards, which may expose a missed optimisation.

Retain the five assertions in the O284-G2 plan. The baseline ran in the existing P02 harness. Post-split public exports and fixture equivalence still need verification at extraction.
