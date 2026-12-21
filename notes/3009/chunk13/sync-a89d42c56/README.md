# #3064 eligible-base sync

[PR #3064](https://github.com/bitwisecook/tcl-lsp/pull/3064) publishes
`a89d42c564e48851a8d3778c397c363feac23860`. It is an ordinary merge of
`rust` `35d94bd546d12023b53b0e4f54fdda9d1dfef6e6` into the previous
published head `49c04866b6926ba43d234c56c54d5c98dcaf8e77`. The merge
tree matched the clean preview.

Both exact local gates passed in the isolated #3009 target. The first
Rust gate attempt needed `make ensure-bigip-control-rs` to synchronise
the checkout’s pinned dependencies. The first prep attempt needed a
writable uv tool and executable directory. Neither recovery changed the
candidate. The full prep gate and all 30 smoke tests passed after moving
the uv directories into the worktree.

- [Rust gate](rust-check.log) and [prep gate](prep-pr.log)
- [Pinned BIG-IP revisions](bigip-pins.txt)
- [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50859415130)
- [Exact review request](https://github.com/bitwisecook/tcl-lsp/pull/3064#issuecomment-7920905053)

Fresh candidate and clean merged replay evidence will be recorded after
the corresponding runs.
