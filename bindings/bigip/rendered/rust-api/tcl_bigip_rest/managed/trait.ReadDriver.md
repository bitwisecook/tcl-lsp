# Trait ReadDriver

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub trait ReadDriver {
    // Required method
    fn observe(
        &self,
        writer: &str,
        id: &ObjectId,
        projection: &Value,
    ) -> Result<Observation, ReadError>;
}
```

Expand description

Read the projection used to compare a desired object with an observed one.

<a name="required-methods"></a>

## Required Methods

<a name="tymethod.observe"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed.rs#L80)

#### fn [observe](#tymethod.observe)( &self, writer: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), id: &[ObjectId](../lifecycle/struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId"), projection: &[Value](https://docs.rs/serde_json/1.0.157/serde_json/value/enum.Value.html "enum serde_json::value::Value"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Observation](../lifecycle/enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation"), [ReadError](enum.ReadError.md "enum tcl_bigip_rest::managed::ReadError")\>

##### Errors

Returns the original failure when the driver cannot complete the read.

<a name="dyn-compatibility"></a>

## Dyn Compatibility

This trait **is** [dyn compatible](https://doc.rust-lang.org/1.100.1/reference/items/traits.html#dyn-compatibility).

*In older versions of Rust, dyn compatibility was called "object safety".*

<a name="implementors"></a>

## Implementors

<a name="implementors-list"></a>

<a name="impl-ReadDriver-for-ArchiveDriver"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed.rs#L102)

### impl [ReadDriver](trait.ReadDriver.md "trait tcl_bigip_rest::managed::ReadDriver") for [ArchiveDriver](../archive/struct.ArchiveDriver.md "struct tcl_bigip_rest::archive::ArchiveDriver")

<a name="impl-ReadDriver-for-TmshDriver%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed/tmsh.rs#L115)

### impl\<T: [TmshTransport](trait.TmshTransport.md "trait tcl_bigip_rest::managed::TmshTransport")\> [ReadDriver](trait.ReadDriver.md "trait tcl_bigip_rest::managed::ReadDriver") for [TmshDriver](struct.TmshDriver.md "struct tcl_bigip_rest::managed::TmshDriver")\<T\>

<a name="impl-ReadDriver-for-Appliance%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed.rs#L89)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [ReadDriver](trait.ReadDriver.md "trait tcl_bigip_rest::managed::ReadDriver") for [Appliance](../appliance/struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

Available on **non-`target_family=wasm`** only.
