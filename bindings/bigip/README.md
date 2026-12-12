# BIG-IP language bindings

These clients share version 1 of the offline BIG-IP API. The native process
clients run `f5-query binding`, which reads one UTF-8 JSON request from stdin
and writes one JSON response. Build it with `cargo build -p f5-cli --bin
f5-query`. Rust and Python invoke the same operations in-process, and the
browser runs them in WebAssembly.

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

## Requests and responses

```json
{"version":1,"operation":"monitor_policy","input":"min 1 of { /Common/tcp /Common/https }"}
```

Exactly one of `result` or `error` appears alongside `version`. A rejected
operation carries `error.code` and `error.message`. A nonzero process status
means the host could not return a response. Requests are limited to 16 MiB.

| Operation | Input | Result |
| --- | --- | --- |
| `monitor_policy` | Native monitor expression string | Managed mode, optional threshold, qualified paths |
| `estate_preview` | Object with `manifest` and optional `observed` array | Ordered preview steps and blocked reasons |
| `application_plan` | Application release manifest | Ordered stages with allocation changes and estate steps |
| `profile_replay` | `virtual_path`, `rule`, `event`, `records`, optional `newest_first` | Frames, instruction observations, stack counts and capture notices |
| `profile_disassemble` | Captured bytecode document as a JSON string | Decoded instructions, operands and available source ranges |

See the [estate fixture](../../docs/design/f5/examples/checkout-estate.json)
and [release fixture](../../docs/design/f5/examples/checkout-two-site-release.json).
Disassembly accepts the same document as `f5-query profile disassemble`.
Counters use decimal strings to preserve large counts in JSON.

These operations plan, decode and inspect supplied data. For live reads use
the native managed API. Python also provides a typed graph and fixture rollout.
The process clients do not hold appliance credentials or rollout sessions.
