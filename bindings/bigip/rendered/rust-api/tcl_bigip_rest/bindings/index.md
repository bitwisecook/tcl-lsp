# Module bindings

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

Expand description

Versioned, offline requests for language bindings and Wasm hosts.

``` rust
use tcl_bigip_rest::bindings::invoke;

let json = invoke(r#"{"version":1,"operation":"monitor_policy","input":"/Common/tcp"}"#)?;
let response: serde_json::Value = serde_json::from_str(&json)?;
assert_eq!(response["result"]["mode"], "all_of");
```

<a name="constants"></a>

## Constants

[MAX_REQUEST_BYTES](constant.MAX_REQUEST_BYTES.md "constant tcl_bigip_rest::bindings::MAX_REQUEST_BYTES")

[VERSION](constant.VERSION.md "constant tcl_bigip_rest::bindings::VERSION")

<a name="functions"></a>

## Functions

[application_preview](fn.application_preview.md "fn tcl_bigip_rest::bindings::application_preview")
Render the same offline application preview used by the command line.

[invoke](fn.invoke.md "fn tcl_bigip_rest::bindings::invoke")
Dispatch one request. The returned JSON always carries the protocol version.

[invoke_bytes](fn.invoke_bytes.md "fn tcl_bigip_rest::bindings::invoke_bytes")
Dispatch a UTF-8 JSON request received as raw bytes.
