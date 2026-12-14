# BIG-IP SDK and reference catalogues

The management wrappers, language manuals and examples live in
[bigip-control-rs](https://github.com/bitwisecook/bigip-control-rs/tree/main/wrapper).

This repository indexes the [iControl REST endpoints](icontrolrest/README.md)
from F5 documentation and the captured BIG-IP 21.1.0.1 route inventory. The
[tmsh reference](tmsh/README.md) indexes F5's shell manuals and locally
rendered BIG-IP 21.x evidence.

## Rust dependency source

[bigip-control-rs](https://github.com/bitwisecook/bigip-control-rs) owns the managed appliance
API. [bigip-conf-rs](https://github.com/bitwisecook/bigip-conf-rs) owns the
archive readers and SecureVault code. It re-exports the typed object and
profile graphs from [bigip-conf-tree-rs](https://github.com/bitwisecook/bigip-conf-tree-rs).

Run `make ensure-bigip-control-rs` after cloning tcl-lsp or changing a pin
([management](../../rust/bigip-control-rs.rev), [configuration](../../rust/bigip-conf-rs.rev), [query engine](../../rust/f5q-rs.rev)).
The configuration pin also selects the tree revision. Native Git checks out
each SHA-256 repository under `rust/.deps`. Cargo uses
those checkouts as path dependencies. Cargo source patches select this
workspace's Tcl crates and preserve shared type identities.
