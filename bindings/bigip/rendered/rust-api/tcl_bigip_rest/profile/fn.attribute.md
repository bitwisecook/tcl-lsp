# Function attribute

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub fn attribute(
    replay: &Replay,
    bytecode: &str,
) -> Result<Attribution, BytecodeError>
```

Expand description

Compute handler-relative line counts and branch choices for an imported BIG-IP 21.1.0.1 handler. The caller pairs matching deployed evidence.

<a name="errors"></a>

## Errors

Rejects malformed records and unknown instruction encodings.
