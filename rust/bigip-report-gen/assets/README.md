# Report assets

The build stages `f5query_wasm.js` and `f5query_wasm_bg.wasm` from
[versioned bigip-report Release assets](https://github.com/bitwisecook/bigip-report/releases/tag/tcl-lsp-query-wasm-v1).
`f5query-wasm.lock.json` pins the branch's matched pair by URL and SHA-256.
The Rust report build and front-end build run `prepare_query_wasm.py` with
Python 3 to verify or download the files into this directory. To build offline,
stage the two pinned files here under the filenames in the lockfile first.
The packaged query console embeds both files and works offline.

To regenerate the pair from reviewed source and stage it for a new release:

```bash
bash rust/bigip-query-wasm/build-wasm.sh
```

The generator writes to `rust/bigip-query-wasm/dist/`. Publish both files
as versioned release assets together and update both pins. The build uses the
locked Cargo graph, patches the glue for reports opened from blob URLs and
optimises the WASM with `wasm-opt -Os`.

The report uses the unmodified `lib/elk.bundled.js` from elkjs 0.12.2
for offline diagram layout under EPL-2.0. [npm package](https://www.npmjs.com/package/elkjs/v/0.12.2)

The other files in this directory are SVG assets.
