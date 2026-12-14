# Trait Transport

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub trait Transport {
    // Required method
    fn send(
        &self,
        request: Request<Vec<u8>>,
    ) -> Result<Response<Vec<u8>>, Error>;

    // Provided methods
    fn refresh_rejected_token(&self) -> Result<bool, Error> { ... }
    fn page_path(&self, link: &str) -> Result<String, Error> { ... }
    fn fixture_identity(&self) -> Option<&str> { ... }
    fn fixture_if_match(&self) -> bool { ... }
}
```

Expand description

Raw origin-relative HTTP requests, with status, headers and body preserved.

<a name="required-methods"></a>

## Required Methods

<a name="tymethod.send"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/transport.rs#L42)

#### fn [send](#tymethod.send)(&self, request: Request\<[Vec](https://doc.rust-lang.org/1.100.1/alloc/vec/struct.Vec.html "struct alloc::vec::Vec")\<[u8](https://doc.rust-lang.org/1.100.1/std/primitive.u8.html)\>\>) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<Response\<[Vec](https://doc.rust-lang.org/1.100.1/alloc/vec/struct.Vec.html "struct alloc::vec::Vec")\<[u8](https://doc.rust-lang.org/1.100.1/std/primitive.u8.html)\>\>, [Error](enum.Error.md "enum tcl_bigip_rest::transport::Error")\>

Send one request without retrying it.

##### Errors

Returns request-construction or transport failures.

<a name="provided-methods"></a>

## Provided Methods

<a name="method.refresh_rejected_token"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/transport.rs#L49)

#### fn [refresh_rejected_token](#method.refresh_rejected_token)(&self) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html), [Error](enum.Error.md "enum tcl_bigip_rest::transport::Error")\>

Re-authenticate after an explicitly rejected session token.

##### Errors

Returns authentication or transport failures. Basic and caller-owned tokens return false.

<a name="method.page_path"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/transport.rs#L57)

#### fn [page_path](#method.page_path)(&self, link: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String"), [Error](enum.Error.md "enum tcl_bigip_rest::transport::Error")\>

Re-pin an endpoint’s paging link to the current management origin.

##### Errors

Returns an error if the link names another origin.

<a name="method.fixture_identity"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/transport.rs#L63)

#### fn [fixture_identity](#method.fixture_identity)(&self) -\> [Option](https://doc.rust-lang.org/1.100.1/core/option/enum.Option.html "enum core::option::Option")\<&[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)\>

An isolated response script may identify itself for lifecycle fixtures. Network transports leave this unset.

<a name="method.fixture_if_match"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/transport.rs#L68)

#### fn [fixture_if_match](#method.fixture_if_match)(&self) -\> [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html)

An isolated response script may exercise guarded transaction paths.

<a name="dyn-compatibility"></a>

## Dyn Compatibility

This trait **is** [dyn compatible](https://doc.rust-lang.org/1.100.1/reference/items/traits.html#dyn-compatibility).

*In older versions of Rust, dyn compatibility was called "object safety".*

<a name="implementors"></a>

## Implementors

<a name="implementors-list"></a>

<a name="impl-Transport-for-Client"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/transport.rs#L386)

### impl [Transport](trait.Transport.md "trait tcl_bigip_rest::transport::Transport") for [Client](struct.Client.md "struct tcl_bigip_rest::transport::Client")
