# #2181 — group 13

The reported symptom (pack Body scripts losing semantic tokens, W123 on pack commands in
environment-routed documents) reproduces on the v2.2.5 release binary and is gone on v2.2.6
and on rust 79857da2 (scope driver drive.py, 3/3 runs, coarse and enriched tokens).

Remaining gap on current rust: a document already open when the server starts (editor reload with
tabs open) is routed before the workspace pack's environment registers. It stays on `tcl8.6`
(W002/W123 on `lseq`) until edited or reopened. `settle_pack_reload` refreshes tokens, lenses and
folding but does not re-resolve open documents' dialects. drive2.py reproduces it 3/3 on 79857da2 and v2.2.6.
