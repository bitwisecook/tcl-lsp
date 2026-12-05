# Item 287 — verify compiler integration dependencies

[Plan](../../plan.md) · [Step 13 design](../../../../design/compiler/crate-split/13-unit-and-db.md)

`cargo tree --locked -p tcl-compiler-it -e dev` lists 32 direct dependencies.
Every name occurs in Rust test code outside comment lines. The package
takes its IR, binding, lowering, analysis and diagnostic types from their
owner crates. Tests that build or read a complete unit name `tcl-unit`.

The Jim and binding scenarios still use installed command surfaces and
composed analysis. For example, the wrapper cases use Jim's loaded
SpecTcl surface and the diagnostic analyser before asking binding for its
retained result. Moving these cases downward would add upward dev
dependencies. The tests keep their current home and assertions.

`module-layers --check` reports zero back-edges and zero known dev-edges.
