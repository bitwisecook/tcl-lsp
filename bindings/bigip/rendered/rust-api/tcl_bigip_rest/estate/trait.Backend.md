# Trait Backend

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub trait Backend {
    // Required methods
    fn observe(
        &mut self,
        authority: &Authority,
        object: &ObjectId,
    ) -> Result<Observation, String>;
    fn qualify(
        &mut self,
        authority: &Authority,
        change: CheckedChange<'_>,
    ) -> Result<(), String>;
    fn write(
        &mut self,
        authority: &Authority,
        change: CheckedChange<'_>,
    ) -> WriteResult;
    fn verify(
        &mut self,
        authority: &Authority,
        step: &PlanStep,
    ) -> Result<(), String>;
    fn verify_restored(
        &mut self,
        authority: &Authority,
        step: &PlanStep,
        expected: &Observation,
    ) -> Result<(), String>;
    fn drained(
        &mut self,
        authority: &Authority,
        step: &PlanStep,
    ) -> Result<(), String>;
}
```

Expand description

Implementations must verify the designated writer, authority health and commit-time protection. Readback and readiness include peer convergence.

<a name="required-methods"></a>

## Required Methods

<a name="tymethod.observe"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/coordinator.rs#L33)

#### fn [observe](#tymethod.observe)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), object: &[ObjectId](../lifecycle/struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Observation](../lifecycle/enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation"), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

##### Errors

Returns an error if the authority or its observation is unavailable.

<a name="tymethod.qualify"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/coordinator.rs#L40)

#### fn [qualify](#tymethod.qualify)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), change: [CheckedChange](../lifecycle/struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'\_\>, ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

##### Errors

Returns an error unless both this change and its required inverse are supported on the designated writer. `change.operations()` exposes the object operations to qualify. Verify that ordered fence creation and the protected mutation commit atomically on this build.

<a name="tymethod.write"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/coordinator.rs#L44)

#### fn [write](#tymethod.write)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), change: [CheckedChange](../lifecycle/struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'\_\>, ) -\> [WriteResult](../lifecycle/enum.WriteResult.md "enum tcl_bigip_rest::lifecycle::WriteResult")

Queue the fence creation before this mutation in the same transaction. Submit once, enforcing the baseline and retaining the committed fence.

<a name="tymethod.verify"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/coordinator.rs#L48)

#### fn [verify](#tymethod.verify)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), step: &[PlanStep](struct.PlanStep.md "struct tcl_bigip_rest::estate::PlanStep"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

##### Errors

Returns an error until the expected object, peer state and serving path are ready.

<a name="tymethod.verify_restored"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/coordinator.rs#L52)

#### fn [verify_restored](#tymethod.verify_restored)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), step: &[PlanStep](struct.PlanStep.md "struct tcl_bigip_rest::estate::PlanStep"), expected: &[Observation](../lifecycle/enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

##### Errors

Returns an error until the restored object and its peers have converged.

<a name="tymethod.drained"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/coordinator.rs#L61)

#### fn [drained](#tymethod.drained)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), step: &[PlanStep](struct.PlanStep.md "struct tcl_bigip_rest::estate::PlanStep"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

##### Errors

Returns an error until restored publication has converged and traffic has drained.

<a name="dyn-compatibility"></a>

## Dyn Compatibility

This trait **is** [dyn compatible](https://doc.rust-lang.org/1.100.1/reference/items/traits.html#dyn-compatibility).

*In older versions of Rust, dyn compatibility was called "object safety".*

<a name="implementors"></a>

## Implementors

<a name="implementors-list"></a>

<a name="impl-Backend-for-Router%253C%27_%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L67)

### impl [Backend](trait.Backend.md "trait tcl_bigip_rest::estate::Backend") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'\_\>
