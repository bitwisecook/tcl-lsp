# Function disassemble

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub fn disassemble(bytecode: &str) -> Result<Disassembly, BytecodeError>
```

Expand description

Decode a captured BIG-IP 21.1.0.1 handler without a trace.

<a name="errors"></a>

## Errors

Rejects malformed records and unknown instruction encodings.
