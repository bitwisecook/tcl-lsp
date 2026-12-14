# Struct Appliance

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub struct Appliance<T> { /* private fields */ }
```

<a name="implementations"></a>

## Implementations

<a name="implementations-list"></a>

<a name="impl-Appliance%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance/artefacts.rs#L80)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

<a name="method.collect_ucs"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance/artefacts.rs#L86)

#### pub fn [collect_ucs](#method.collect_ucs)( &self, name: &[UcsName](struct.UcsName.md "struct tcl_bigip_rest::appliance::UcsName"), writer: &mut impl [Write](https://doc.rust-lang.org/1.100.1/core/io/write/trait.Write.html "trait core::io::write::Write"), size_limit: [u64](https://doc.rust-lang.org/1.100.1/std/primitive.u64.html), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[UcsReceipt](struct.UcsReceipt.md "struct tcl_bigip_rest::appliance::UcsReceipt"), [UcsCollectionError](enum.UcsCollectionError.md "enum tcl_bigip_rest::appliance::UcsCollectionError")\>

Submit one synchronous UCS save and stream the associated file.

##### Errors

Carries the remote name and phase so a caller can reconcile an uncertain save or resume downloading an acknowledged one.

<a name="method.download_ucs"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance/artefacts.rs#L115)

#### pub fn [download_ucs](#method.download_ucs)( &self, name: &[UcsName](struct.UcsName.md "struct tcl_bigip_rest::appliance::UcsName"), writer: &mut impl [Write](https://doc.rust-lang.org/1.100.1/core/io/write/trait.Write.html "trait core::io::write::Write"), size_limit: [u64](https://doc.rust-lang.org/1.100.1/std/primitive.u64.html), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[u64](https://doc.rust-lang.org/1.100.1/std/primitive.u64.html), [Error](../api/enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Retrieve a named UCS without submitting another save.

##### Errors

Returns REST, range-validation, size-budget or writer errors.

<a name="impl-Appliance%253CT%253E-1"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L222)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

<a name="method.new"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L224)

#### pub fn [new](#method.new)(api: [Api](../api/struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>) -\> Self

<a name="method.connect"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L237)

#### pub fn [connect](#method.connect)(api: [Api](../api/struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<Self, [Error](enum.Error.md "enum tcl_bigip_rest::appliance::Error")\>

Connect and stamp subsequent snapshots with the appliance’s identity.

##### Errors

Returns an error when device identity cannot be verified.

<a name="method.api"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L244)

#### pub fn [api](#method.api)(&self) -\> &[Api](../api/struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

Access protocol operations on the same connection.

<a name="method.rule_source"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L252)

#### pub fn [rule_source](#method.rule_source)(&self, path: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[RuleSource](type.RuleSource.md "type tcl_bigip_rest::appliance::RuleSource"), [Error](enum.Error.md "enum tcl_bigip_rest::appliance::Error")\>

Read the exact deployed source for a fully qualified iRule path.

##### Errors

Returns REST or object identity errors.

<a name="method.attachments"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L260)

#### pub fn [attachments](#method.attachments)(&self, path: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Attachments](type.Attachments.md "type tcl_bigip_rest::appliance::Attachments"), [Error](enum.Error.md "enum tcl_bigip_rest::appliance::Error")\>

Read the ordered rules attached to a fully qualified virtual server.

##### Errors

Returns REST or object identity errors.

<a name="method.profile_timing"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L268)

#### pub fn [profile_timing](#method.profile_timing)(&self, rule: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[TimingSample](../profile/struct.TimingSample.md "struct tcl_bigip_rest::profile::TimingSample"), [Error](enum.Error.md "enum tcl_bigip_rest::appliance::Error")\>

Sample timing on the appliance that opened this session.

##### Errors

Returns an error if identity or the timing response cannot be checked.

<a name="method.estate_observation"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L292)

#### pub fn [estate_observation](#method.estate_observation)( &self, expected_writer: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), object: &[ObjectId](../lifecycle/struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Observation](../lifecycle/enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation"), [Error](enum.Error.md "enum tcl_bigip_rest::appliance::Error")\>

Observe verified LTM projections for an estate preview. Ownership and full-object restoration require independent inventory evidence.

##### Errors

Returns REST or device-identity errors. Unqualified kinds are unknown.

<a name="method.ensure_rule_source"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L342)

#### pub fn [ensure_rule_source](#method.ensure_rule_source)( &self, expected: &[RuleSource](type.RuleSource.md "type tcl_bigip_rest::appliance::RuleSource"), desired: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), wait: &[TransactionWait](struct.TransactionWait.md "struct tcl_bigip_rest::appliance::TransactionWait"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Outcome](enum.Outcome.md "enum tcl_bigip_rest::appliance::Outcome"), [Error](enum.Error.md "enum tcl_bigip_rest::appliance::Error")\>

Ensure an existing rule has the desired source without rewriting an already matching rule. The snapshot is the caller’s edit baseline.

##### Errors

Reports conflicts, unverified preconditions, and transaction failures.

<a name="method.ensure_attachments"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L355)

#### pub fn [ensure_attachments](#method.ensure_attachments)( &self, expected: &[Attachments](type.Attachments.md "type tcl_bigip_rest::appliance::Attachments"), desired: &\[[String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\], wait: &[TransactionWait](struct.TransactionWait.md "struct tcl_bigip_rest::appliance::TransactionWait"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Outcome](enum.Outcome.md "enum tcl_bigip_rest::appliance::Outcome"), [Error](enum.Error.md "enum tcl_bigip_rest::appliance::Error")\>

Ensure a virtual has this exact ordered attachment list.

##### Errors

Reports conflicts, unverified preconditions, and transaction failures.

<a name="method.plan_attachment_edit"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L373)

#### pub fn [plan_attachment_edit](#method.plan_attachment_edit)( &self, expected: &[Attachments](type.Attachments.md "type tcl_bigip_rest::appliance::Attachments"), edit: &ListEdit\<ObjectPath\>, ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<ListTransition\<ObjectPath\>, [Error](enum.Error.md "enum tcl_bigip_rest::appliance::Error")\>

Plan a typed attachment edit against the selected virtual’s snapshot. REST lowers both the edit and its inverse to exact ordered replacements.

##### Errors

Returns an error for a snapshot from another device or an invalid attachment path in the before-image or the edit.

<a name="method.operation_evidence"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L400)

#### pub fn [operation_evidence](#method.operation_evidence)(&self, key: CapabilityKey\<'\_\>) -\> CapabilityEvidence

Look up observed REST behaviour for the connected build. This is independent of write qualification for the device and credentials.

<a name="method.attachment_edit_evidence"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L417)

#### pub fn [attachment_edit_evidence](#method.attachment_edit_evidence)( &self, plan: &ListTransition\<ObjectPath\>, ) -\> CapabilityEvidence

Evidence for the native replacement used by a planned attachment edit.

<a name="method.edit_attachments"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs#L437)

#### pub fn [edit_attachments](#method.edit_attachments)( &self, expected: &[Attachments](type.Attachments.md "type tcl_bigip_rest::appliance::Attachments"), edit: &ListEdit\<ObjectPath\>, wait: &[TransactionWait](struct.TransactionWait.md "struct tcl_bigip_rest::appliance::TransactionWait"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Outcome](enum.Outcome.md "enum tcl_bigip_rest::appliance::Outcome"), [Error](enum.Error.md "enum tcl_bigip_rest::appliance::Error")\>

Apply a typed attachment edit using the existing checked replacement.

##### Errors

Reports an invalid plan, conflict, unverified write capability or transaction failure.

<a name="trait-implementations"></a>

## Trait Implementations

<a name="trait-implementations-list"></a>

<a name="impl-ReadDriver-for-Appliance%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed.rs#L89)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [ReadDriver](../managed/trait.ReadDriver.md "trait tcl_bigip_rest::managed::ReadDriver") for [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

Available on **non-`target_family=wasm`** only.

<a name="method.observe"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed.rs#L90)

#### fn [observe](../managed/trait.ReadDriver.md#tymethod.observe)( &self, writer: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), id: &[ObjectId](../lifecycle/struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId"), projection: &[Value](https://docs.rs/serde_json/1.0.157/serde_json/value/enum.Value.html "enum serde_json::value::Value"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Observation](../lifecycle/enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation"), [ReadError](../managed/enum.ReadError.md "enum tcl_bigip_rest::managed::ReadError")\>

Errors [Read more](../managed/trait.ReadDriver.md#tymethod.observe)

<a name="impl-ReadSource-for-Appliance%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/plan.rs#L274)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [ReadSource](../estate/trait.ReadSource.md "trait tcl_bigip_rest::estate::ReadSource") for [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

Available on **non-`target_family=wasm`** only.

<a name="method.observe_for_preview"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/plan.rs#L275)

#### fn [observe_for_preview](../estate/trait.ReadSource.md#tymethod.observe_for_preview)( &self, writer: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), id: &[ObjectId](../lifecycle/struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId"), \_: &[Value](https://docs.rs/serde_json/1.0.157/serde_json/value/enum.Value.html "enum serde_json::value::Value"), ) -\> [Observation](../lifecycle/enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation")

<a name="synthetic-implementations"></a>

## Auto Trait Implementations

<a name="synthetic-implementations-list"></a>

<a name="impl-Freeze-for-Appliance%253CT%253E"></a>

### impl\<T\> [Freeze](https://doc.rust-lang.org/1.100.1/core/marker/trait.Freeze.html "trait core::marker::Freeze") for [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

where T: [Freeze](https://doc.rust-lang.org/1.100.1/core/marker/trait.Freeze.html "trait core::marker::Freeze"),

<a name="impl-RefUnwindSafe-for-Appliance%253CT%253E"></a>

### impl\<T\> [RefUnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.RefUnwindSafe.html "trait core::panic::unwind_safe::RefUnwindSafe") for [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

where T: [RefUnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.RefUnwindSafe.html "trait core::panic::unwind_safe::RefUnwindSafe"),

<a name="impl-Send-for-Appliance%253CT%253E"></a>

### impl\<T\> [Send](https://doc.rust-lang.org/1.100.1/core/marker/trait.Send.html "trait core::marker::Send") for [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

where T: [Send](https://doc.rust-lang.org/1.100.1/core/marker/trait.Send.html "trait core::marker::Send"),

<a name="impl-Sync-for-Appliance%253CT%253E"></a>

### impl\<T\> [Sync](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sync.html "trait core::marker::Sync") for [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

where T: [Sync](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sync.html "trait core::marker::Sync"),

<a name="impl-Unpin-for-Appliance%253CT%253E"></a>

### impl\<T\> [Unpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.Unpin.html "trait core::marker::Unpin") for [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

where T: [Unpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.Unpin.html "trait core::marker::Unpin"),

<a name="impl-UnsafeUnpin-for-Appliance%253CT%253E"></a>

### impl\<T\> [UnsafeUnpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.UnsafeUnpin.html "trait core::marker::UnsafeUnpin") for [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

where T: [UnsafeUnpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.UnsafeUnpin.html "trait core::marker::UnsafeUnpin"),

<a name="impl-UnwindSafe-for-Appliance%253CT%253E"></a>

### impl\<T\> [UnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.UnwindSafe.html "trait core::panic::unwind_safe::UnwindSafe") for [Appliance](struct.Appliance.md "struct tcl_bigip_rest::appliance::Appliance")\<T\>

where T: [UnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.UnwindSafe.html "trait core::panic::unwind_safe::UnwindSafe"),

<a name="blanket-implementations"></a>

## Blanket Implementations

<a name="blanket-implementations-list"></a>

<a name="impl-Any-for-T"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/any.rs.html#141)

### impl\<T\> [Any](https://doc.rust-lang.org/1.100.1/core/any/trait.Any.html "trait core::any::Any") for T

where T: 'static + ?[Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"),

<a name="method.type_id"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/any.rs.html#142)

#### fn [type_id](https://doc.rust-lang.org/1.100.1/core/any/trait.Any.html#tymethod.type_id)(&self) -\> [TypeId](https://doc.rust-lang.org/1.100.1/core/any/struct.TypeId.html "struct core::any::TypeId")

Gets the `TypeId` of `self`. [Read more](https://doc.rust-lang.org/1.100.1/core/any/trait.Any.html#tymethod.type_id)

<a name="impl-AsTaggedExplicit%253C%27a%2C%2BE%253E-for-T"></a>

### impl\<'a, T, E\> AsTaggedExplicit\<'a, E\> for T

where T: 'a,

<a name="method.explicit"></a>

#### fn explicit(self, class: Class, tag: [u32](https://doc.rust-lang.org/1.100.1/std/primitive.u32.html)) -\> TaggedParser\<'a, Explicit, Self, E\>

<a name="impl-AsTaggedImplicit%253C%27a%2C%2BE%253E-for-T"></a>

### impl\<'a, T, E\> AsTaggedImplicit\<'a, E\> for T

where T: 'a,

<a name="method.implicit"></a>

#### fn implicit( self, class: Class, constructed: [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html), tag: [u32](https://doc.rust-lang.org/1.100.1/std/primitive.u32.html), ) -\> TaggedParser\<'a, Implicit, Self, E\>

<a name="impl-Borrow%253CT%253E-for-T"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/borrow.rs.html#212)

### impl\<T\> [Borrow](https://doc.rust-lang.org/1.100.1/core/borrow/trait.Borrow.html "trait core::borrow::Borrow")\<T\> for T

where T: ?[Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"),

<a name="method.borrow"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/borrow.rs.html#214)

#### fn [borrow](https://doc.rust-lang.org/1.100.1/core/borrow/trait.Borrow.html#tymethod.borrow)(&self) -\> [&T](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)

Immutably borrows from an owned value. [Read more](https://doc.rust-lang.org/1.100.1/core/borrow/trait.Borrow.html#tymethod.borrow)

<a name="impl-BorrowMut%253CT%253E-for-T"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/borrow.rs.html#221)

### impl\<T\> [BorrowMut](https://doc.rust-lang.org/1.100.1/core/borrow/trait.BorrowMut.html "trait core::borrow::BorrowMut")\<T\> for T

where T: ?[Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"),

<a name="method.borrow_mut"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/borrow.rs.html#222)

#### fn [borrow_mut](https://doc.rust-lang.org/1.100.1/core/borrow/trait.BorrowMut.html#tymethod.borrow_mut)(&mut self) -\> [&mut T](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)

Mutably borrows from an owned value. [Read more](https://doc.rust-lang.org/1.100.1/core/borrow/trait.BorrowMut.html#tymethod.borrow_mut)

<a name="impl-From%253CT%253E-for-T"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#787)

### impl\<T\> [From](https://doc.rust-lang.org/1.100.1/core/convert/trait.From.html "trait core::convert::From")\<T\> for T

<a name="method.from"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#790)

#### fn [from](https://doc.rust-lang.org/1.100.1/core/convert/trait.From.html#tymethod.from)(t: T) -\> T

Returns the argument unchanged.

<a name="impl-Into%253CU%253E-for-T"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#769-771)

### impl\<T, U\> [Into](https://doc.rust-lang.org/1.100.1/core/convert/trait.Into.html "trait core::convert::Into")\<U\> for T

where U: [From](https://doc.rust-lang.org/1.100.1/core/convert/trait.From.html "trait core::convert::From")\<T\>,

<a name="method.into"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#779)

#### fn [into](https://doc.rust-lang.org/1.100.1/core/convert/trait.Into.html#tymethod.into)(self) -\> U

Calls `U::from(self)`.

That is, this conversion is whatever the implementation of [`From`](https://doc.rust-lang.org/1.100.1/core/convert/trait.From.html "trait core::convert::From")`<T> for U` chooses to do.

<a name="impl-Same-for-T"></a>

[Source](https://docs.rs/typenum/1.20.1/src/typenum/type_operators.rs.html#34)

### impl\<T\> [Same](https://docs.rs/typenum/1.20.1/typenum/type_operators/trait.Same.html "trait typenum::type_operators::Same") for T

<a name="associatedtype.Output"></a>

[Source](https://docs.rs/typenum/1.20.1/src/typenum/type_operators.rs.html#35)

#### type [Output](https://docs.rs/typenum/1.20.1/typenum/type_operators/trait.Same.html#associatedtype.Output) = T

Should always be `Self`

<a name="impl-TryFrom%253CU%253E-for-T"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#814-816)

### impl\<T, U\> [TryFrom](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryFrom.html "trait core::convert::TryFrom")\<U\> for T

where U: [Into](https://doc.rust-lang.org/1.100.1/core/convert/trait.Into.html "trait core::convert::Into")\<T\>,

<a name="associatedtype.Error"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#818)

#### type [Error](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryFrom.html#associatedtype.Error) = [!](https://doc.rust-lang.org/1.100.1/std/primitive.never.html)

The type returned in the event of a conversion error.

<a name="method.try_from"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#821)

#### fn [try_from](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryFrom.html#tymethod.try_from)(value: U) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<T, [!](https://doc.rust-lang.org/1.100.1/std/primitive.never.html)\>

Performs the conversion.

<a name="impl-TryInto%253CU%253E-for-T"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#798-800)

### impl\<T, U\> [TryInto](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryInto.html "trait core::convert::TryInto")\<U\> for T

where U: [TryFrom](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryFrom.html "trait core::convert::TryFrom")\<T\>,

<a name="associatedtype.Error-1"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#802)

#### type [Error](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryInto.html#associatedtype.Error) = \<U as [TryFrom](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryFrom.html "trait core::convert::TryFrom")\<T\>\>::[Error](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryFrom.html#associatedtype.Error "type core::convert::TryFrom::Error")

The type returned in the event of a conversion error.

<a name="method.try_into"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/convert/mod.rs.html#805)

#### fn [try_into](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryInto.html#tymethod.try_into)(self) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<U, \<U as [TryFrom](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryFrom.html "trait core::convert::TryFrom")\<T\>\>::[Error](https://doc.rust-lang.org/1.100.1/core/convert/trait.TryFrom.html#associatedtype.Error "type core::convert::TryFrom::Error")\>

Performs the conversion.
