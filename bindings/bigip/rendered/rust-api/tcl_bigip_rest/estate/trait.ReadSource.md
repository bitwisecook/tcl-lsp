# Trait ReadSource

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub trait ReadSource {
    // Required method
    fn observe_for_preview(
        &self,
        writer: &str,
        id: &ObjectId,
        desired: &Value,
    ) -> Observation;
}
```

Expand description

An observation source for estate previews, independent of mutation.

<a name="required-methods"></a>

## Required Methods

<a name="tymethod.observe_for_preview"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/plan.rs#L270)

#### fn [observe_for_preview](#tymethod.observe_for_preview)( &self, writer: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), id: &[ObjectId](../lifecycle/struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId"), desired: &[Value](https://docs.rs/serde_json/1.0.157/serde_json/value/enum.Value.html "enum serde_json::value::Value"), ) -\> [Observation](../lifecycle/enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation")

<a name="dyn-compatibility"></a>

## Dyn Compatibility

This trait **is** [dyn compatible](https://doc.rust-lang.org/1.100.1/reference/items/traits.html#dyn-compatibility).

*In older versions of Rust, dyn compatibility was called "object safety".*

<a name="implementors"></a>

## Implementors

<a name="implementors-list"></a>

<a name="impl-ReadSource-for-ArchiveDriver"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/archive.rs#L236)

### impl [ReadSource](trait.ReadSource.md "trait tcl_bigip_rest::estate::ReadSource") for [ArchiveDriver](../archive/struct.ArchiveDriver.md "struct tcl_bigip_rest::archive::ArchiveDriver")

<a name="impl-ReadSource-for-Appliance%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/plan.rs#L274)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [ReadSource](trait.ReadSource.md "trait tcl_bigip_rest::estate::ReadSource") for [Appliance](../appliance/struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

Available on **non-`target_family=wasm`** only.
