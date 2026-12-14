# Trait TmshTransport

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub trait TmshTransport {
    // Required method
    fn list(&self, request: &TmshList<'_>) -> Result<String, ReadError>;
}
```

Expand description

Invoke a typed read command through the authorised management carrier.

<a name="required-methods"></a>

## Required Methods

<a name="tymethod.list"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed/tmsh.rs#L71)

#### fn [list](#tymethod.list)(&self, request: &[TmshList](struct.TmshList.md "struct tcl_bigip_rest::managed::TmshList")\<'\_\>) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String"), [ReadError](enum.ReadError.md "enum tcl_bigip_rest::managed::ReadError")\>

##### Errors

Returns an error for a failed command or incomplete exchange.

<a name="dyn-compatibility"></a>

## Dyn Compatibility

This trait **is** [dyn compatible](https://doc.rust-lang.org/1.100.1/reference/items/traits.html#dyn-compatibility).

*In older versions of Rust, dyn compatibility was called "object safety".*

<a name="implementors"></a>

## Implementors

<a name="implementors-list"></a>

<a name="impl-TmshTransport-for-Api%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed/tmsh.rs#L74)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [TmshTransport](trait.TmshTransport.md "trait tcl_bigip_rest::managed::TmshTransport") for [Api](../api/struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>
