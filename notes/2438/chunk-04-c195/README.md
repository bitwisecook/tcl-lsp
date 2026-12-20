# C195 clean merged replay

[PR #2883](https://github.com/bitwisecook/tcl-lsp/pull/2883) merged at `b275e7f7c644fb9aaa011591c2a8a96317e761d5`. It changes the shared command trust through `ModuleCommandMutations::with_document_declarations`. Its merge is an ancestor of `6c75172b9991a920e5dc052e250f8e19ba2136e5`, the clean `rust` build used for this replay.

Fresh CLI and settled LSP agree on all 15 fixture and profile pairs. Both `w2438_stub.tcl` and `w2438_lattice_stub.tcl` emit only W116 under Tcl 8.4, 8.5, 8.6, 9.0 and 9.1. The unstubbed `w2438_lattice_plain.tcl` control emits W230 on every profile. For every diagnostic pair the CLI probe used `--require-fresh --show-suppressed`, and the LSP probe used `--require-fresh --settle`. Each analysis input had a first-line `# tcl-dialect:` directive for its selected profile. `probes.jsonl` contains the exact rows.

For each of those profiles, `tcl opt --profile full --dialect tclX.Y` retains both `[split a,b,c ,]` calls in the stubbed lattice program and folds both calls in the unstubbed program. The ten rewritten files are under `opt/`.

The [merge build and probe recipe](../../2933/chunk-04/c231/README.md#clean-merged-verification) is shared with the C231 replay. The three fixtures are in the parent directory. C195 is verified complete.
