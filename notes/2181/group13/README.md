# #2181 — group 13

The reported symptom (pack Body scripts losing semantic tokens, W123 on pack commands in
environment-routed documents) reproduces on the v2.2.5 release binary and is gone on v2.2.6
and on rust 79857da2 (scope driver drive.py, 3/3 runs, coarse and enriched tokens).

Remaining gap on current rust: a document already open when the server starts (editor reload with
tabs open) is routed before the workspace pack's environment registers. It stays on `tcl8.6`
(W002/W123 on `lseq`) until edited or reopened. `settle_pack_reload` refreshes tokens, lenses and
folding but does not re-resolve open documents' dialects. drive2.py reproduces it 3/3 on 79857da2 and v2.2.6.

## Load-time routing (found while writing the test)

The pack merge (`tcl-spectcl/src/pack.rs` ~586) publishes the set's extension routes while the load runs, before `set_active` registers environments. The routes include `file_extension … -dialect` rows and environment blocks' own rows. `probe.py` shows this with a 3 s startup hold. A `didOpen` sent during the hold already routes to `bugrepro`, while `spec_packs_loaded` is still empty. A `didOpen` sent before the load stays on `tcl8.6`.

So the re-route keys on the reload's `changed`, a change to the pack-set content, rather than on `PackSetRegistration::changed`. A pack that only adds `-dialect` extension rows registers no environment, and its open documents would otherwise stay stale.

The e2e test opens its documents with no pack on disk, then creates the pack through the watcher. That is the same reload path as startup, without racing the load.

Red (`red.txt`, server change reverted, tests kept):
- `a_document_open_before_its_pack_environment_loads_follows_it` fails with `stayed on "tcl8.6"`.
- `a_pack_declared_environment_routes_its_documents_through_the_ingress` fails with `still routing after its pack was deleted`.
