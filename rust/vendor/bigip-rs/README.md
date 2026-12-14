# BIG-IP Rust management libraries

- `tcl-bigip-rest` provides the native iControl REST transport and v21 route
  catalog, managed reads, tmsh adapters, connection statistics, profiling,
  object lifecycle, estate transactions and application rollout planning.
  The `ssh` feature adds the native SSH and SFTP carrier.
- `tcl-bigip-io` reads BIG-IP configurations and UCS archives.

The technical Tcl crates and configuration model come from a pinned
[tcl-lsp](https://github.com/bitwisecook/tcl-lsp) revision. Consumers developing
the two repositories together can patch that Git source to their local Tcl
crates to share one type identity.

Run `cargo test --workspace --all-features --locked` for offline tests.
The native REST transport blocks live configuration writes.

The libraries in this repository use the [MIT licence](LICENSE). The
pinned Tcl dependencies are distributed under their own licences.
See the [tcl-lsp licence](https://github.com/bitwisecook/tcl-lsp/blob/6bf8b9079231beea1c0cc0eca2de1bcfe1e994dd/LICENSE)
for its AGPL-3.0-or-later terms.

The endpoint catalog is generated from the versioned lab and vendor
references in the Tcl repository. From that checkout, run the following
against the two sibling repositories and commit the catalog here.

```sh
python3 bindings/bigip/render-icontrolrest-reference.py \
  --driver-catalog ../bigip-rs/rust/tcl-bigip-rest/data/v21-routes.json
```

Update the pinned BIG-IP revision in the Tcl consumer after publishing a
catalog or API change.
