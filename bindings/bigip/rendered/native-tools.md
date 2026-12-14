# Build the native manuals

[Manual index](../README.md)

Run these commands from the repository root unless the command changes
directory. The documentation build uses the same public declarations as the
bindings. Use the examples in the [offline protocol reference](protocol/README.md)
as input to any binding.

| Language | Native documentation tool | Entry point and member links |
| --- | --- | --- |
| Rust | `cargo doc --locked --manifest-path ../bigip-control-rs/Cargo.toml -p tcl-bigip-rest --no-deps` | `../bigip-control-rs/target/doc/tcl_bigip_rest/index.html`, with separate items and Rustdoc anchors such as `estate/struct.Plan.html#method.build`. |
| Python | Sphinx autosummary and autodoc | `index.html`, with a page per public symbol such as `api/f5orchestrator.Graph.html#f5orchestrator.Graph.pool_links`. |
| Go | `cd bindings/bigip/go && go doc -all .` | Use `go doc Client.Invoke` for a method. `go test ./...` checks the native examples. |
| C and C++ | `cd bindings/bigip && doxygen c/Doxyfile` | `doxygen-output/html/index.html` and `cpp_binding.html`. The header and namespace pages link functions and enumerators. |
| Tcl | Tcllib doctools | Use `html` for browser links or `nroff` for the package manpage. |
| Ruby | `cd bindings/bigip/ruby && rdoc --main README.rdoc README.rdoc lib/bigip.rb` | `doc/index.html`, with `BigIP/Client.html#method-i-invoke` and `BigIP/BindingError.html`. |
| Java | `cd bindings/bigip/java && javadoc -d api src/org/tcllsp/bigip/*.java` | `api/org/tcllsp/bigip/package-summary.html`, with `Client.html#invoke(java.lang.String)`. |
| JavaScript | `cd bindings/bigip/js && npx jsdoc -c jsdoc.json -R README.md -d api-js index.mjs` | `api-js/index.html`, with `BindingError.html` and the `global.html#invoke` entry. |
| TypeScript | `cd bindings/bigip/js && npx typedoc --options typedoc.json --out api-ts` | `api-ts/index.html`, with separate interfaces, classes, functions, and alias pages such as `interfaces/Options.html#timeout`. |
| WebAssembly | `cargo doc --manifest-path rust/tcl-bigip-bindings-wasm/Cargo.toml --target wasm32-unknown-unknown --no-deps` | Rustdoc for the exported function. The [browser guide](../../../rust/tcl-bigip-bindings-wasm/README.md) shows the generated ES module initialiser and invocation. |

## Python

Install the binding with `maturin develop --manifest-path
rust/tcl-bigip-python/Cargo.toml` in a virtual environment with Sphinx. Sphinx
writes autosummary pages into its source directory, so use a temporary copy.

```sh
sources=$(mktemp -d)
cp -R rust/tcl-bigip-python/docs/. "$sources"
sphinx-build -W -b html "$sources" /tmp/bigip-python-manual
```

## Tcl

With Tcllib on `auto_path`, convert the package manpage. Change the
`-format` value to `nroff` for a portable terminal manpage.

```tcl
package require doctools
doctools::new manual -format html -file bindings/bigip/tcl/bigip.man
set source [open bindings/bigip/tcl/bigip.man]
puts [manual format [read $source]]
close $source
manual destroy
```

## Refresh the GitHub Rust reference

Install Python's `lxml` package and Pandoc, then build Rustdoc and convert
its item pages. The converter carries Rustdoc member anchors into the
GitHub pages and rewrites internal and source links.

```sh
cargo doc --locked --manifest-path ../bigip-control-rs/Cargo.toml -p tcl-bigip-rest --no-deps
python3 bindings/bigip/render-rust-reference.py target/doc
python3 bindings/bigip/render-rust-reference.py target/doc --check
```
