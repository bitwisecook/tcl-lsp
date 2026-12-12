# BIG-IP language bindings

These clients share version 1 of the offline BIG-IP API. The native process
clients run `f5-query binding`, which reads one UTF-8 JSON request from stdin
and writes one JSON response. Build it with `cargo build -p f5-cli --bin
f5-query`. Rust and Python invoke the same operations in-process, and the
browser runs them in WebAssembly.

Each manual links to its public reference, including individual objects and
member anchors where the binding exposes them. See the
[native documentation builds](rendered/native-tools.md) for the language tools.

| Language | Rendered manual | Documentation source |
| --- | --- | --- |
| Rust | [Rust binding](rendered/rust.md) | [Rustdoc](../../rust/tcl-bigip-rest/src/bindings.rs) |
| Python | [Python binding](rendered/python.md) | [Sphinx](../../rust/tcl-bigip-python/docs/index.rst) |
| Go | [Go binding](rendered/go.md) | [Package documentation](go/doc.go) |
| C | [C binding](rendered/c.md) | [Doxygen](c/manual.dox) |
| C++ | [C++ binding](rendered/cpp.md) | [Doxygen](cpp/manual.dox) |
| Tcl | [Tcl binding](rendered/tcl.md) | [doctools](tcl/bigip.man) |
| Ruby | [Ruby binding](rendered/ruby.md) | [RDoc](ruby/README.rdoc) |
| Java | [Java binding](rendered/java.md) | [Javadoc](java/src/org/tcllsp/bigip/package-info.java) |
| JavaScript | [Node.js guide](js/README.md) | |
| TypeScript | [TypeScript guide](js/typescript.md) | [TSDoc declarations](js/index.d.mts) |
| WebAssembly | [Browser manual](../../rust/tcl-bigip-bindings-wasm/README.md) | |

## Management stack

Read the [layer manuals](layers/README.md) for transport, REST, managed
appliance operations, the typed model and archives, object lifecycle,
estate orchestration, traffic allocation, profiling and host integration.
Each layer links to its reference, examples, and qualification limits.
The [iControl REST endpoint reference](icontrolrest/README.md) indexes the
F5-documented surface and the complete captured 21.1.0.1 route inventory.
The [tmsh reference](tmsh/README.md) indexes F5's native shell manual and
locally rendered BIG-IP 21.x evidence.

## Requests and responses

The [protocol reference](rendered/protocol/README.md) gives the input,
result and error contract for each operation.

| Operation | Use |
| --- | --- |
| [monitor_policy](rendered/protocol/monitor-policy.md) | Interpret a native monitor expression. |
| [estate_preview](rendered/protocol/estate-preview.md) | Compare an estate manifest to observed configuration. |
| [application_plan](rendered/protocol/application-plan.md) | Plan blue/green or canary stages and their traffic allocations. |
| [profile_replay](rendered/protocol/profile-replay.md) | Replay captured profiler records and count stacks. |
| [profile_disassemble](rendered/protocol/profile-disassemble.md) | Decode instructions, branch targets and source ranges. |

See the [estate fixture](../../docs/design/f5/examples/checkout-estate.json)
and [release fixture](../../docs/design/f5/examples/checkout-two-site-release.json).
Disassembly accepts the same document as `f5-query profile disassemble`.
Counters use decimal strings to preserve large counts in JSON.

These operations plan, decode and inspect supplied data. For live reads use
the native managed API. Python also provides a typed graph and fixture rollout.
The process clients do not hold appliance credentials or rollout sessions.
