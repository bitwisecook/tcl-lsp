# Independent chunk 15 cache checks

On 20 December 2026 the steward ran the SpecTcl library tests on clean merged `rust` `fdeecbe76` with the existing isolated Cargo target.

- The first `cargo test --locked -p tcl-spectcl --lib` run used the inherited profile directories. It reported 258 passes and returned an error at the pack replay test while it tried to create its sealed cache record.
- The same command with writable, isolated `XDG_CACHE_HOME`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME` passed **259/259**. The bundled no-cache/scratch regression and the trusted templated-pack replay passed on that run. [Selected test output](spectcl-result.txt)

This verifies the SpecTcl controls for C17, C139 and C191. The separate CLI child-cache test and independent native VS Code export and multi-folder replay remain outstanding as of this receipt. The chunk’s earlier native merge replay is archived in [the owner’s report](../../../../2995/chunk15/README.md).
