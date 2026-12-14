# Trait ConnectionDriver

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub trait ConnectionDriver {
    // Required method
    fn connection_table(
        &self,
        query: ConnectionQuery,
    ) -> Result<ConnectionTable, ReadError>;
}
```

Expand description

Shared connection-table interface. Drivers own filter encoding and leg naming.

<a name="required-methods"></a>

## Required Methods

<a name="tymethod.connection_table"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed/connections.rs#L75)

#### fn [connection_table](#tymethod.connection_table)( &self, query: [ConnectionQuery](struct.ConnectionQuery.md "struct tcl_bigip_rest::managed::ConnectionQuery"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[ConnectionTable](struct.ConnectionTable.md "struct tcl_bigip_rest::managed::ConnectionTable"), [ReadError](enum.ReadError.md "enum tcl_bigip_rest::managed::ReadError")\>

##### Errors

Returns a transport, access or invalid response error.

<a name="dyn-compatibility"></a>

## Dyn Compatibility

This trait **is** [dyn compatible](https://doc.rust-lang.org/1.100.1/reference/items/traits.html#dyn-compatibility).

*In older versions of Rust, dyn compatibility was called "object safety".*

<a name="implementors"></a>

## Implementors

<a name="implementors-list"></a>

<a name="impl-ConnectionDriver-for-Api%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed/connections.rs#L78)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [ConnectionDriver](trait.ConnectionDriver.md "trait tcl_bigip_rest::managed::ConnectionDriver") for [Api](../api/struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>
