# Trait JournalStore

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub trait JournalStore {
    // Required method
    fn checkpoint(&mut self, journal: &Journal) -> Result<(), String>;
}
```

Expand description

A session in durable, access-controlled storage holding exclusive coordination rights for the plan and all its affected authorities.

<a name="required-methods"></a>

## Required Methods

<a name="tymethod.checkpoint"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/coordinator.rs#L71)

#### fn [checkpoint](#tymethod.checkpoint)(&mut self, journal: &[Journal](struct.Journal.md "struct tcl_bigip_rest::estate::Journal")) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

Atomically persist this checkpoint before allowing another write.

##### Errors

Returns an error on storage failure or loss of coordination rights.

<a name="dyn-compatibility"></a>

## Dyn Compatibility

This trait **is** [dyn compatible](https://doc.rust-lang.org/1.100.1/reference/items/traits.html#dyn-compatibility).

*In older versions of Rust, dyn compatibility was called "object safety".*

<a name="implementors"></a>

## Implementors

<a name="implementors-list"></a>
