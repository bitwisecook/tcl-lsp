# Generated report assets

`f5query_wasm.js` and `f5query_wasm_bg.wasm` are generated from the reviewed
Rust sources in `rust/bigip-query-wasm` by:

```bash
bash rust/bigip-query-wasm/build-wasm.sh
```

They are committed because the native and Python report renderers embed them
to produce a self-contained report whose query console works offline. Keeping
the generated module in the source distribution also lets those renderers
build without a WebAssembly toolchain. The build script pins the Rust crate
graph through `Cargo.lock`, patches the generated glue deterministically, and
runs `wasm-opt -Os` before replacing these two files.

Use Rust 1.100.1 with the `wasm32-unknown-unknown` target, wasm-bindgen-cli
0.2.130, Binaryen 134.a and WASI SDK 34.0. The bundled engine uses an artefact
version that is independent of the working directory and Git revision.
The host report supplies its own release version to the console.

The build remaps compiler paths in panic locations to fixed names. The CI
Rust drift leg runs `bash rust/bigip-query-wasm/build-wasm.sh --check` to
rebuild both artefacts and compare their bytes without changing the
checked-in copies.

`elk.bundled.js` is the unmodified `lib/elk.bundled.js` from the
[elkjs 0.12.2 npm package](https://www.npmjs.com/package/elkjs/v/0.12.2),
licensed under EPL-2.0. The report bundles it for offline diagram layout.

The other files in this directory are SVG assets.
