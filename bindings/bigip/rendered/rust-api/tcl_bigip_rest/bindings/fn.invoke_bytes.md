# Function invoke_bytes

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub fn invoke_bytes(request: &[u8]) -> Result<String>
```

Expand description

Dispatch a UTF-8 JSON request received as raw bytes.

<a name="errors"></a>

## Errors

Returns a serialization error if the envelope could not be encoded.
