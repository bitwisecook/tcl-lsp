# C170 serde yank recheck

PR #2821 merged at `c15ee09e0a`, which remains an ancestor of `rust` `e0ab8f2b75d33794bfe6cd3cf83f42f5bbc78e91`. All 12 tracked Cargo lockfiles on that revision pin `serde`, `serde_core` and `serde_derive` to 1.0.230.

The required `cargo-deny` check passed on that exact head. Its `cargo deny check (all locked workspaces)` step completed successfully. [GitHub job](https://github.com/bitwisecook/tcl-lsp/actions/runs/49804293527/job/153444212484)
