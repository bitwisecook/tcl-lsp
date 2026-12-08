# Fresh product baseline

Product commit `c4a93f80bf91ed98f36fa235b3e21014858e99d1`. The CLI and server were built with `cargo build -p tcl-cli -p tcl-lsp-server` in the isolated product checkout. SHA-256 for `target/debug/tcl` is `ef89c13332e35c075aeca62e59f4764eb2557d6fb5f102ba86a5466fcb5acbfb`. SHA-256 for `target/debug/tcl-lsp-server` is `2be79a8c6ee520f4ebbdef240d5faf900145be3bb399695ddad6adfa6b7e5a81`.

`make ensure-tcl-deps` built or located 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 using the `rust` manifest. For each release line:

```sh
target/debug/tcl opt --profile full --dialect "tcl$release" exact.tcl > opt.tcl
"$tclsh" exact.tcl
"$tclsh" opt.tcl
"$tclsh" result.tcl exact.tcl
"$tclsh" result.tcl opt.tcl
```

All five original runs printed `foo\nSHADOW\n`. All five optimised runs printed `SHADOW\nSHADOW\n`. Both sets exited zero with empty stderr. The sourced-script completion and result were `0 {}` for every run. `exact-9.0.opt.tcl` records the O103 replacement in `p`.

The fresh CLI probe used `--show-suppressed --oracle --require-fresh`. It found W113 at CLI `line1:col1` 3:6, with the optimiser reported as off on that diagnostic surface. Settled LSP on `tcl8.6` and `tcl9.0` reported W113 at `line0:col0` 2:5 through 2:11, highlighting `string`. The raw JSON captures the probe arguments, positions and freshness.

```sh
TCL_LSP_REQUIRE_TCLSH=1 cargo test -p tcl-cli --test value_transfers_cli opt_preserves_procedure_binding_at_each_call -- --exact
```

With the test applied and product sources unchanged, the test failed at the exact reported difference on the first reference line, Tcl 8.4.20. See `regression-red.txt`.
