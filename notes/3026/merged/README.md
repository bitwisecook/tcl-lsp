# Clean merge replay for #3026

[PR #3068](https://github.com/bitwisecook/tcl-lsp/pull/3068) merged into `rust` at `d457b2d05faf7a492258bb4f9943eb098898164f` from `ea519f550c6506496d9deeacf0ff0f0305620790`. All eight required checks passed and the exact-head review had no findings, with both review threads resolved. The first Python attempt timed out downloading a BIG-IP report WASM asset before type checking. The targeted retry passed. [Required CI](required-ci.tsv) · [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3026#issuecomment-7786621017)

The replay used a new detached worktree at the merge SHA and an empty, isolated Cargo target directory. I sourced `scripts/dev/agent-build-env.sh`, prepared the pinned BIG-IP dependency sources with `make ensure-bigip-control-rs`, and set `CARGO_PROFILE_DEV_DEBUG=0` to keep the fresh build within the disk budget. The build reused the pinned Tcl 9.0.5 LibTomMath sources and rebuilt the runtime itself. [Build settings](build-settings.txt) · [Binary checksums](products.sha256)

```sh
cargo build --locked -p tcl-vm-cli -p tcl-cli -p tcl-lsp-server
cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script
```

Both products match all 96 comparisons of stdout, stderr and exit status across Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. The matrix tests the two original audit controls and the lifecycle fixture through file and stdin entry points. Both products scan both entries, complete the search, reject its retired handle and report two entries in four buckets. The expanded vector checks cursor independence, hash bucket retention, array traces, undefined trace and alias entries, and release-specific alias unset behavior. [Replay runner](../replay.py) · [Engine matrix](engine.json)

Ten fresh CLI checks with `--require-fresh --show-suppressed` reported zero active diagnostics. The settled LSP checks for both controls reported zero diagnostics using the freshly built server. [CLI](cli.json) · [LSP search](lsp-array-search-members.json) · [LSP statistics](lsp-array-statistics.json)
