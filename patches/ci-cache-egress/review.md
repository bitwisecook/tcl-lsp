# CI compiler-cache egress failure

The Rust shard job fails while Cargo probes rustc metadata after the optional sccache setup was marked successful. The old enablement runs `sccache --version`, which can succeed with a broken cache server. The fix-only patch gates enablement on the exact `sccache rustc -vV` metadata probe, bounded by GNU `timeout 30s`. A failed or timed-out probe leaves the wrapper unset and allows the existing metadata, build and test commands to execute and report their own failures. The same replacement covers the optional extension-server and SpecTcl cache enablement steps. These jobs run on Ubuntu, with Linux Tank additionally eligible for Rust shard 1. No macOS job changes. The test substitutes a bounded-call fixture for timeout so developer machines can run this contract without GNU timeout.

The new runner contract executes the extracted workflow step with a mock whose client version succeeds and whose compiler request fails with the cache service's egress error. It also checks a working compiler request and a failed setup. It fails on the original workflow and passes with the fix. See red.log and green.log. The lsp-e2e archive job separately sets the wrapper at job scope and has a mandatory setup step. Bringing that job under the optional rule is an adjacent change and is outside the staged fix.

A successful startup probe is not a continuous availability guarantee. In sccache v0.18.0, SCCACHE_IGNORE_SERVER_IO_ERROR=1 handles a read error after CompileStarted. The client propagates server connect/startup and initial request errors before reaching this hook. The server's startup calls storage.check and returns startup error if it fails. Ordinary cache object read errors are treated as misses and compile normally. Cache write errors are counted in stats without replacing compiler status. The upstream disconnect test verifies that the local retry returns the compiler's real failure code. The flag does not address this incident and is not included in the patch. A later failure during daemon restart would remain visible.

Upstream source:
- https://github.com/mozilla/sccache/blob/v0.18.0/src/commands.rs#L531-L563
- https://github.com/mozilla/sccache/blob/v0.18.0/src/commands.rs#L907-L918
- https://github.com/mozilla/sccache/blob/v0.18.0/src/commands.rs#L1002-L1043
- https://github.com/mozilla/sccache/blob/v0.18.0/src/server.rs#L450-L488
- https://github.com/mozilla/sccache/blob/v0.18.0/src/compiler/compiler.rs#L689-L709
- https://github.com/mozilla/sccache/blob/v0.18.0/src/server.rs#L1646-L1665
