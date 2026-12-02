# Parameter-trait baseline failures

The P03 `param_traits_command_traits` survey recorded these exact tests failing both with the fallback enabled and with `TCL_REGISTRY_TEST_INSTALL=`. Their isolated runs also reported assertion/panic failures without `NOT_INSTALLED` or a poison marker. These are possible bugs, not diagnosed causes; the original and moved bodies and the future extraction have not been proved equivalent.

- `eval_param_forwarded_into_apply_lambda_records_eval_trait`
- `real_world_by_reference_patterns_are_inferred`
- `stub_command_prefix_role_is_command`
- `trait_inference_is_dialect_aware_via_expand_syntax`
- `uplevel_records_eval_on_its_script_arg`

The [per-test inventory](../split-tests-tcl-diagnostics-257-tests.tsv) records the exact test IDs, fallback results, fixture boundaries and cross-owner questions. Their current shared fixture constructs and checks a binding-realm body receipt before parameter-trait inference; a move must preserve or split those observations without adding a forbidden dependency.
