# Independent chunk 15 cache checks

On 20 December 2026 the steward ran the SpecTcl library tests on clean merged `rust` `fdeecbe76` with the existing isolated Cargo target.

- The first `cargo test --locked -p tcl-spectcl --lib` run used the inherited profile directories. It reported 258 passes and returned an error at the pack replay test while it tried to create its sealed cache record.
- The same command with writable, isolated `XDG_CACHE_HOME`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME` passed **259/259**. The bundled no-cache/scratch regression and the trusted templated-pack replay passed on that run. [Selected test output](spectcl-result.txt)

The separate CLI regression also passed with the isolated profile directories. `cargo test --locked -p tcl-cli --test cli a_spawned_tcl_keeps_its_pack_cache_out_of_the_user_cache` verified that a child CLI writes no compiled pack directory under its emulated caller cache. [CLI child result](cli-child-result.txt)

This verifies the SpecTcl controls for C17, C139 and C191 and the separate CLI child-cache control. Independent native VS Code export and multi-folder replay remain outstanding. The chunk’s earlier native merge replay is archived in [the owner’s report](../../../../2995/chunk15/README.md).
