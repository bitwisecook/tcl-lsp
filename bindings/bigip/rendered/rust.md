# BIG-IP Rust bindings

[Manual index](../README.md) · [Source](../../../rust/tcl-bigip-rest/src/bindings.rs)

Versioned, offline requests for language bindings and Wasm hosts.

```rust
use tcl_bigip_rest::bindings::invoke;

let json = invoke(r#"{"version":1,"operation":"monitor_policy","input":"/Common/tcp"}"#)?;
let response: serde_json::Value = serde_json::from_str(&json)?;
assert_eq!(response["result"]["mode"], "all_of");
```

## invoke

```rust
pub fn invoke(request: &str) -> Result<String>
```

Dispatch one request. The returned JSON always carries the protocol version.

### Errors

Returns a serialisation error if the envelope could not be encoded.

## invoke_bytes

```rust
pub fn invoke_bytes(request: &[u8]) -> Result<String>
```

Dispatch a UTF-8 JSON request received as raw bytes.

### Errors

Returns a serialisation error if the envelope could not be encoded.

## application_preview

```rust
pub fn application_preview(release: Release) -> Result<Value, Error>
```

Render the same offline application preview used by the command line.

### Errors

Rejects an invalid release or topology.
