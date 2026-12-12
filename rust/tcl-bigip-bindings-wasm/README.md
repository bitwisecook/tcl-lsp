# BIG-IP browser WebAssembly

Build the offline API with the Rust Wasm target and matching wasm-bindgen CLI.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --manifest-path rust/tcl-bigip-bindings-wasm/Cargo.toml --target wasm32-unknown-unknown --locked --release --target-dir /tmp/bigip-wasm-build
wasm-bindgen --target web --out-dir dist /tmp/bigip-wasm-build/wasm32-unknown-unknown/release/tcl_bigip_bindings_wasm.wasm
```

Set `CC_wasm32_unknown_unknown` to the pinned wasi-sdk clang if required.
Serve the generated directory alongside the app and instantiate the ES module.

```js
import init, { invoke } from "./dist/tcl_bigip_bindings_wasm.js";

await init();
const envelope = JSON.parse(invoke(JSON.stringify({
  version: 1, operation: "monitor_policy", input: "/Common/tcp",
})));
console.log(envelope.result);
```

The module uses the [shared operation table](../../bindings/bigip/README.md#requests-and-responses).
It runs on in-memory data. Build API documentation with
`cargo doc --manifest-path rust/tcl-bigip-bindings-wasm/Cargo.toml --target wasm32-unknown-unknown --no-deps`.

## API reference

- [Module initialisation](#big-ip-browser-webassembly)
- [invoke](../../bindings/bigip/rendered/wasm/invoke.md)
- [Operations and error codes](../../bindings/bigip/rendered/protocol/README.md)
