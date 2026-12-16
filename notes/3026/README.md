# #3026 / C233 and C236

Chunk 11 reproduced both controls on clean product commit `e48bf4fc39332b8492d8fa71a6932816fe841886`. The builds used `scripts/dev/agent-build-env.sh`, `cargo build --locked -p tcl-vm-cli -p tcl-cli -p tcl-lsp-server`, and `cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script`. `make ensure-tcl-deps` supplied Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

Run [array-search-members.tcl](../2936/controls/array-search-members.tcl) and [array-statistics.tcl](../2936/controls/array-statistics.tcl) under each matching `tclsh`, `tclvm --tcl-version <release>` and `run_script --quiet --tcl-version <release>`. [Raw baseline](baseline.json) records process output and status for all 30 executions.

All five native shells scan both keys, finish, refuse the retired handle and report two entries in four buckets. Both products refuse `startsearch` and `statistics` on every profile. TclVM 8.6 and later reach the missing qualified command. TclVM 8.4–8.5 and the standalone runner refuse the public member. Successful existence, size and sorted name controls agree. Fail-first fixture and native transcripts are pushed on `codex/2.2.8-11-3026` at `b26ca70`.
