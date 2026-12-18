# C347 clean merged replay

[PR #3194](https://github.com/bitwisecook/tcl-lsp/pull/3194) entered `rust` as `2f0d5f2250af10386ddd6a3cbb48509a9d5069ce`. Its parents are the checked base `c994f2ebc92083433032589f2f9d582ff2f310c3` and the verified PR head `f20c6a8e89f42f4a326d12eb406108a863b1f3c7`. The merge and the PR head have identical source trees. All eight required checks passed and review completed without findings or open threads. [Checks](checks.txt) · [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50347409110) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3194#issuecomment-7847860154)

The replay began in a clean detached checkout with an empty Cargo target. Both binaries were built with `cargo build --locked -p tcl-cli -p tcl-lsp-server --bin tcl --bin tcl-lsp-server`. The CLI version and LSP `serverInfo` identify the merge revision. [Build and hashes](build.txt)

All 27 CLI and settled LSP pairs passed `tcl_probe.py --require-fresh`. Across the Tcl 8.5, 8.6, 9.0, and 9.1 profiles, deferred map additions produce W001 at 3:12. Both restriction-clear case types draw W001 at 6:12 in the profiles where the option exists. The positive-count `time` control produces no W001. [Probe matrix](product.tsv) · [Raw probes](product/) · [Fixtures](fixtures/)

All 144 native cases passed across eight pinned Tcl builds. The native controls establish that the deferred and skipped paths leave the original dispatch in place and the synchronous paths execute the setter. The matrix includes the ensemble availability boundary in Tcl 8.4.20 and the availability of `-parameters` from Tcl 8.6. Both native and product tables match the candidate exactly. [Native matrix](native.tsv) · [Replay commands](../README.md)

From the merged checkout, source `scripts/dev/agent-build-env.sh` and build both binaries with the command above. Run `python3 /path/to/notes/3188/chunk-07/replay-product.py /path/to/notes/3188/chunk-07/merged/fixtures /tmp/c347-probes` with that environment. The script runs both product surfaces with `--require-fresh` and checks each expected position.
