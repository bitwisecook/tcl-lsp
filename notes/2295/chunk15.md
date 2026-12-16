# Workspace symbol startup check

GitHub #2295 is closed. The closure reports event-driven startup signalling on the `work` branch. On `rust`, #2487 established separate budgets for waiting for scan start and waiting for the scan itself, with a deterministic slow-start test that holds each configuration reply for 5.5 seconds.

The native LSP e2e harness and server built at `fa850d9e4` from the C86 branch passed both exact first-query tests while the two chunk 15 local gates were active. The harness ran `workspace_symbol_waits_out --test-threads=2` and reported 2 passed, 0 failed in 19.24 seconds. Neither C86 nor the later BIG-IP base merge changes startup scanning or the e2e witness.

The run covers an immediate query and the existing delayed-configuration witness. It leaves reproduction under prolonged startup load that exhausts the pre-scan budget open. Keep the first-query assertion for that investigation.
