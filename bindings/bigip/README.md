# BIG-IP SDK and references

The management wrappers, language manuals and examples live in
[bigip-control-rs](https://github.com/bitwisecook/bigip-control-rs/tree/main/wrapper).

[F5 iControl REST reference](https://clouddocs.f5.com/api/icontrol-rest/) ·
[F5 tmsh reference](https://clouddocs.f5.com/cli/tmsh-reference/latest/) ·
[Versioned REST route data](https://github.com/bitwisecook/bigip-control-rs/blob/main/rust/tcl-bigip-rest/data/v21-routes.json)

The private [BIG-IP catalog](https://github.com/bitwisecook/bigip-catalog)
holds the captured route discovery, tmsh help and manpages, and their source
and rendering tools. Those captures support lab qualification and catalogue
refreshes.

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
