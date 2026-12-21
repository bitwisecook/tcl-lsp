# Independent #3205 merged verification

A clean detached worktree at `acd5cf0830eb0b54b9d4c3f36d87e58ff4de6364` built the CLI and language server in an empty isolated Cargo target. The merge has first parent `618ac3d0f`, second parent `d597f1964`, and the same source tree as the reviewed head. The checkout was clean before and after the locked build. Probes required fresh binaries.

All 15 pinned F3 native and document-symbol cases passed, including the nine previously missing class symbols. The C240 replay passed 50 CLI profile comparisons and 42 LSP checks. The native, CLI and settled LSP controls matched on all three active namespace teardown profiles and all three class replacement profiles. [F3](factory.json.gz) · [C240](C240.json.gz) · [Namespace teardown](teardown.json.gz) · [Class replacement](replacement.json.gz)

| Binary | SHA-256 |
| --- | --- |
| `tcl` | `2ee01e4234cb3eb2be78968046ecbc855be2411b7a797d7a7364caad5977fa26` |
| `tcl-lsp-server` | `ec0aedd62cfc20e935ff89e6bb6a987716050e5a42ac433c5a29fedf7ad7c2b9` |
