# Function invoke

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub fn invoke(request: &str) -> Result<String>
```

Expand description

Dispatch one request. The returned JSON always carries the protocol version.

<a name="errors"></a>

## Errors

Returns a serialization error if the envelope could not be encoded.
