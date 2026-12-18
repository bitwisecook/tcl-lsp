# Wasmtime 51.0.2 prerequisite for C242

`cargo-deny` 0.22.3 reproduced RUSTSEC-2026-0691, -0692 and -0693 at `rust` `de0b719b4a4c55b45137ff3fc447fe197898ae98`. The maintainer assigned chunk 07 the separate dependency update because the new advisories gated all release PRs. [C242 failing job](https://github.com/bitwisecook/tcl-lsp/actions/runs/50280167630/job/155084151182) · [Whiteboard decision](https://github.com/bitwisecook/tcl-lsp/blob/6538a2971/WHITEBOARD.md)

Branch `codex/2.2.8-07-wasmtime-51.0.2`, head `601eb34f3391df6638be3c60a7f451a2bcfa2ec4`. `cargo update -p wasmtime --precise 51.0.2` upgraded 13 Cranelift packages to 0.138.2 and 12 Pulley and Wasmtime packages to 51.0.2. No unrelated package records changed. The library minimums, both CI CLI pins, the bootstrap pin and the development-environment contract agree.

`make rust-deny` passed on all 12 tracked lockfiles. Both Linux archives match the SHA-256 digests in the immutable v51.0.2 upstream release. The verified x86-64 CLI reported `wasmtime 51.0.2 (64d947f7a 2026-12-17)` and returned `42` from a WebAssembly function. An independent read-only review confirmed the dependency and asset changes. [Upstream metadata](https://api.github.com/repos/bytecodealliance/wasmtime/releases/tags/v51.0.2) · [Baseline and passing audit](deny.txt)

Both `make rust-check` and `make prep-pr` passed on the exact head, including all 30 Rust smoke tests. The working tree stayed clean. [PR #3187](https://github.com/bitwisecook/tcl-lsp/pull/3187) · [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50285455798) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3187#issuecomment-7838967686)
