# BIG-IP SDK examples by layer and language

These programs call this repository's SDK. They share a checkout application
fixture with east and west sites, plus a saved iRule trace and bytecode listing.
All examples run offline with live writes disabled.

| Layer | Native example | Shared binding example |
| --- | --- | --- |
| Transport | Send a recorded GET and inspect the HTTP exchange in [Rust](#rust). | |
| iControl REST protocol | Decode that exchange into a snapshot with an attachment list and generation in [Rust](#rust). | |
| Managed appliance | Read a virtual over recorded REST and tmsh, fetch connection stats, and parse a pool monitor quorum in [Rust](#rust). | `01-monitor` parses `min 1 of { /Common/tcp /Common/https }`. |
| Archive and object model | Compare a live-shaped read to an SCF observation in [Rust](#rust). Resolve a virtual's typed IP and pool links in [Python](#python). | |
| Object lifecycle | Plan a checked attachment change and derive its cooperative fence in [Rust](#rust). | |
| Estate | Build and preview the dependency-ordered plan in [Rust](#rust). | `02-estate` previews the checkout estate against supplied observations. |
| Traffic and application | Apply an east canary, reject west promotion and verify east returns to its canary allocation in [Rust](#rust) and [Python](#python). | `03-release` returns the two-site canary and promotion plans with traffic weights. |
| Profiling and diagnostics | Read captured iRule timing counters and inspect replayed stacks and disassembly in [Rust](#rust). | `04-replay` counts replayed records. `05-disassemble` returns instructions, jump targets and recorded source ranges. |
| Error handling | Inspect a rejected promotion and check that compensation has no pending work in [Rust](#rust) and [Python](#python). | `06-rejected` exposes the structured error for an invalid monitor quorum. |

Every language below runs the shared cases through its own binding. The
native Rust example and the Python typed example also exercise the interfaces
listed above. Direct SSH, HTTPS, job collection and live stats APIs are
documented in the [managed appliance manual](../layers/managed-appliance.md).
Profiler records give counts and order. Use separate timing measurements
for durations. See the [protocol results and error reference](../rendered/protocol/README.md)
for response shapes.

## Set up the examples

Run the following from the repository root. The process bindings find
`f5-query` on `PATH`. Python and the browser use their in-process runtimes.

```sh
requests_dir=$(mktemp -d)
build_examples=$(mktemp -d)
python3 bindings/bigip/examples/prepare.py "$requests_dir"

cargo build --locked -p f5-cli --bin f5-query
export PATH="${CARGO_TARGET_DIR:-$PWD/target}/debug:$PATH"
```

Use one request path for a single operation, or the glob below for the full
sequence. Each client emits a JSON envelope for each request. On rejection,
the envelope has `error.code` and `error.message`.

## Rust

For the native example, check out [bigip-control-rs](https://github.com/bitwisecook/bigip-control-rs) alongside this repository.

The [native example](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/examples/layers.rs) starts
with a recorded `Transport`, constructs `Api` and `Appliance`, reads the
same virtual through a fixture `TmshTransport` and an `ArchiveDriver`, and
plans a `CheckedChange`. It reads connection and rule timing statistics
from the captured REST responses. It then runs `Plan::preview`, rehearses
`Rollout::advance` with an in-memory backend and journal, and imports iRule
replay and disassembly data. With request paths it uses
`bindings::invoke_bytes` instead.

```sh
cargo run --locked --manifest-path ../bigip-control-rs/Cargo.toml -p tcl-bigip-rest --example layers
cargo run --locked --manifest-path ../bigip-control-rs/Cargo.toml -p tcl-bigip-rest --example layers -- "$requests_dir"/*.json
```

## Python

In an active virtual environment with maturin installed, run the
[Python example](python_layers.py). It calls `f5orchestrator.invoke` for
the shared requests. In typed mode it uses `Graph.from_archive`,
`graph.pool_links` and `FixtureRollout.apply`. The fixture confirms
500 basis points go to green in east after the canary, and west remains
all-blue after the failed promotion. A separate successful rehearsal
verifies that both sites reach 100% green.

```sh
maturin develop --manifest-path rust/tcl-bigip-python/Cargo.toml
python bindings/bigip/examples/python_layers.py "$requests_dir"/*.json
python bindings/bigip/examples/python_layers.py --typed
```

## Go

The [Go example](go/main.go) calls `Client.Invoke` under a context deadline
and uses `errors.As` to inspect `*bigip.APIError`.

```sh
(cd bindings/bigip/examples/go && go run . "$requests_dir"/*.json)
```

## C (C11)

The [C example](c_layers.c) calls `bigip_invoke`, checks its return status
and releases the output buffer.

```sh
cc -std=c11 -c bindings/bigip/c/bigip.c -o "$build_examples/bigip.o"
cc -std=c11 bindings/bigip/examples/c_layers.c "$build_examples/bigip.o" -o "$build_examples/c-layers"
"$build_examples/c-layers" "$requests_dir"/*.json
```

## C++ (C++17)

The [C++ example](cpp_layers.cpp) calls `bigip::invoke` and handles a
process error via the C++ API. Reuse the C object from the preceding step.

```sh
c++ -std=c++17 bindings/bigip/examples/cpp_layers.cpp "$build_examples/bigip.o" -o "$build_examples/cpp-layers"
"$build_examples/cpp-layers" "$requests_dir"/*.json
```

## Tcl

The [Tcl example](tcl_layers.tcl) loads `bigip::binding` and invokes
`::bigip::invoke` for each request.

```sh
tclsh bindings/bigip/examples/tcl_layers.tcl "$requests_dir"/*.json
```

## Ruby

The [Ruby example](ruby_layers.rb) calls `BigIP::Client#invoke` and catches
`BigIP::BindingError`.

```sh
ruby bindings/bigip/examples/ruby_layers.rb "$requests_dir"/*.json
```

## Java

The [Java example](BigipLayers.java) uses `Client.invoke` to send the
versioned requests and print each envelope.

```sh
javac -d "$build_examples" bindings/bigip/java/src/org/tcllsp/bigip/*.java bindings/bigip/examples/BigipLayers.java
java -cp "$build_examples" BigipLayers "$requests_dir"/*.json
```

## JavaScript

The [Node.js example](node_layers.mjs) invokes the operations and catches
`BindingError`.

```sh
node bindings/bigip/examples/node_layers.mjs "$requests_dir"/*.json
```

## TypeScript

The [TypeScript example](typescript_layers.mts) dispatches through the typed
operation overloads and uses the typed error code. Run it with Node.js 26 or
a TypeScript runner that supports ES modules.

```sh
node bindings/bigip/examples/typescript_layers.mts "$requests_dir"/*.json
```

## WebAssembly

Build the web bindings by following the [browser manual](../../../rust/tcl-bigip-bindings-wasm/README.md).
Serve the generated `dist` directory, [browser.mjs](wasm/browser.mjs) and
the request files under the same HTTP origin, with the request files in
`requests/`. The helper accepts JSON text, a browser `File` or a fetched
`Response`.

```js
const { run } = await import("./browser.mjs");
const response = await run(await fetch("./requests/03-release.json"));
console.log(response.result);
```
