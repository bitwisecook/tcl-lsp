# Struct Api

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub struct Api<T> { /* private fields */ }
```

<a name="implementations"></a>

## Implementations

<a name="implementations-list"></a>

<a name="impl-Api%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L76)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

<a name="method.new"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L78)

#### pub fn [new](#method.new)(transport: T) -\> Self

<a name="method.device_identity"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L94)

#### pub fn [device_identity](#method.device_identity)(&self) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[DeviceIdentity](struct.DeviceIdentity.md "struct tcl_bigip_rest::api::DeviceIdentity"), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Read the running version, build and the local HA member’s identity.

##### Errors

Returns an error when the response cannot identify exactly one member.

<a name="method.version"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L116)

#### pub fn [version](#method.version)(&self) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<([String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String"), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Read the running version and build from system statistics.

##### Errors

Returns transport or appliance errors if version or build is missing.

<a name="method.rule_timing"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L133)

#### pub fn [rule_timing](#method.rule_timing)(&self, rule: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[RuleTiming](../profile/struct.RuleTiming.md "struct tcl_bigip_rest::profile::RuleTiming"), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Read legacy per-event timing counters without resetting them.

##### Errors

Returns transport, role, or stats response errors.

<a name="method.connections"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L151)

#### pub fn [connections](#method.connections)(&self, port: [u16](https://doc.rust-lang.org/1.100.1/std/primitive.u16.html)) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[ConnectionSnapshot](../profile/struct.ConnectionSnapshot.md "struct tcl_bigip_rest::profile::ConnectionSnapshot"), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Read a connection snapshot filtered by the client-side server port.

##### Errors

Returns transport, role, or connection response errors.

<a name="method.object"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L175)

#### pub fn [object](#method.object)( &self, request: [ObjectRequest](struct.ObjectRequest.md "struct tcl_bigip_rest::api::ObjectRequest")\<'\_\>, ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<Response\<[Value](https://docs.rs/serde_json/1.0.157/serde_json/value/enum.Value.html "enum serde_json::value::Value")\>, [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Read or write one object and check its identity.

##### Errors

Returns transport or appliance errors, including unrecognised bodies.

<a name="method.collection"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L197)

#### pub fn [collection](#method.collection)(&self, path: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), kind: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Collection](struct.Collection.md "struct tcl_bigip_rest::api::Collection"), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Read all pages of a collection. A partial response returns an error.

##### Errors

Returns transport or appliance errors if any page or link is invalid.

<a name="method.ltm_log"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L250)

#### pub fn [ltm_log](#method.ltm_log)(&self, query: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Option](https://doc.rust-lang.org/1.100.1/core/option/enum.Option.html "enum core::option::Option")\<[String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>, [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Fetch decoded LTM log output. An empty range returns no text.

##### Errors

Returns transport or appliance errors.

<a name="method.save_ucs"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L321)

#### pub fn [save_ucs](#method.save_ucs)(&self, name: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Initiate a UCS save by name.

##### Errors

Returns transport or appliance errors.

<a name="method.download"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L349)

#### pub fn [download](#method.download)( &self, path: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), writer: &mut impl [Write](https://doc.rust-lang.org/1.100.1/core/io/write/trait.Write.html "trait core::io::write::Write"), size_limit: [u64](https://doc.rust-lang.org/1.100.1/std/primitive.u64.html), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[u64](https://doc.rust-lang.org/1.100.1/std/primitive.u64.html), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Stream a file-transfer resource in validated chunks.

##### Errors

Returns REST, range-validation, size-budget or writer errors. The writer may contain earlier verified chunks when a later chunk fails.

<a name="method.begin"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L412)

#### pub fn [begin](#method.begin)(&self) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[TransactionId](struct.TransactionId.md "struct tcl_bigip_rest::api::TransactionId"), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Open an iControl REST transaction. Its identifier is kept available for recovery.

##### Errors

Returns request or response errors.

<a name="method.enqueue"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L428)

#### pub fn [enqueue](#method.enqueue)( &self, transaction: [TransactionId](struct.TransactionId.md "struct tcl_bigip_rest::api::TransactionId"), method: Method, path: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), payload: &[Value](https://docs.rs/serde_json/1.0.157/serde_json/value/enum.Value.html "enum serde_json::value::Value"), headers: HeaderMap, ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Queue an operation with an explicit transaction identifier.

##### Errors

Returns request or response errors.

<a name="method.enqueue_with_receipt"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L444)

#### pub fn [enqueue_with_receipt](#method.enqueue_with_receipt)( &self, transaction: [TransactionId](struct.TransactionId.md "struct tcl_bigip_rest::api::TransactionId"), method: Method, path: &[str](https://doc.rust-lang.org/1.100.1/std/primitive.str.html), payload: &[Value](https://docs.rs/serde_json/1.0.157/serde_json/value/enum.Value.html "enum serde_json::value::Value"), headers: HeaderMap, ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[QueuedCommand](struct.QueuedCommand.md "struct tcl_bigip_rest::api::QueuedCommand"), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Queue a command and retain the appliance’s order acknowledgement.

##### Errors

Returns transport or appliance errors if the queued command cannot be verified.

<a name="method.commit"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L479)

#### pub fn [commit](#method.commit)(&self, id: [TransactionId](struct.TransactionId.md "struct tcl_bigip_rest::api::TransactionId")) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Transaction](struct.Transaction.md "struct tcl_bigip_rest::api::Transaction"), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Submit the transaction for validation and commit.

##### Errors

An exchange error leaves the submitted state unknown. Read the transaction to reconcile.

<a name="method.transaction_state"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L487)

#### pub fn [transaction_state](#method.transaction_state)(&self, id: [TransactionId](struct.TransactionId.md "struct tcl_bigip_rest::api::TransactionId")) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Transaction](struct.Transaction.md "struct tcl_bigip_rest::api::Transaction"), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Read the transaction without a coordination header.

##### Errors

Returns request or response errors.

<a name="method.discard"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L495)

#### pub fn [discard](#method.discard)(&self, id: [TransactionId](struct.TransactionId.md "struct tcl_bigip_rest::api::TransactionId")) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [Error](enum.Error.md "enum tcl_bigip_rest::api::Error")\>

Delete an unsubmitted transaction.

##### Errors

Returns request or appliance errors.

<a name="impl-Api%253CClient%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L596)

### impl [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<[Client](../transport/struct.Client.md "struct tcl_bigip_rest::transport::Client")\>

<a name="method.close"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs#L601)

#### pub fn [close](#method.close)(&mut self) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [Error](../transport/enum.Error.md "enum tcl_bigip_rest::transport::Error")\>

Revoke the current managed token.

##### Errors

Returns an error when the revocation could not be verified.

<a name="trait-implementations"></a>

## Trait Implementations

<a name="trait-implementations-list"></a>

<a name="impl-ConnectionDriver-for-Api%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed/connections.rs#L78)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [ConnectionDriver](../managed/trait.ConnectionDriver.md "trait tcl_bigip_rest::managed::ConnectionDriver") for [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

<a name="method.connection_table"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed/connections.rs#L79)

#### fn [connection_table](../managed/trait.ConnectionDriver.md#tymethod.connection_table)( &self, query: [ConnectionQuery](../managed/struct.ConnectionQuery.md "struct tcl_bigip_rest::managed::ConnectionQuery"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[ConnectionTable](../managed/struct.ConnectionTable.md "struct tcl_bigip_rest::managed::ConnectionTable"), [ReadError](../managed/enum.ReadError.md "enum tcl_bigip_rest::managed::ReadError")\>

Errors [Read more](../managed/trait.ConnectionDriver.md#tymethod.connection_table)

<a name="impl-TmshTransport-for-Api%253CT%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed/tmsh.rs#L74)

### impl\<T: [Transport](../transport/trait.Transport.md "trait tcl_bigip_rest::transport::Transport")\> [TmshTransport](../managed/trait.TmshTransport.md "trait tcl_bigip_rest::managed::TmshTransport") for [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

<a name="method.list"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/managed/tmsh.rs#L75)

#### fn [list](../managed/trait.TmshTransport.md#tymethod.list)(&self, request: &[TmshList](../managed/struct.TmshList.md "struct tcl_bigip_rest::managed::TmshList")\<'\_\>) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String"), [ReadError](../managed/enum.ReadError.md "enum tcl_bigip_rest::managed::ReadError")\>

Errors [Read more](../managed/trait.TmshTransport.md#tymethod.list)

<a name="synthetic-implementations"></a>

## Auto Trait Implementations

<a name="synthetic-implementations-list"></a>

<a name="impl-Freeze-for-Api%253CT%253E"></a>

### impl\<T\> [Freeze](https://doc.rust-lang.org/1.100.1/core/marker/trait.Freeze.html "trait core::marker::Freeze") for [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

where T: [Freeze](https://doc.rust-lang.org/1.100.1/core/marker/trait.Freeze.html "trait core::marker::Freeze"),

<a name="impl-RefUnwindSafe-for-Api%253CT%253E"></a>

### impl\<T\> [RefUnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.RefUnwindSafe.html "trait core::panic::unwind_safe::RefUnwindSafe") for [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

where T: [RefUnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.RefUnwindSafe.html "trait core::panic::unwind_safe::RefUnwindSafe"),

<a name="impl-Send-for-Api%253CT%253E"></a>

### impl\<T\> [Send](https://doc.rust-lang.org/1.100.1/core/marker/trait.Send.html "trait core::marker::Send") for [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

where T: [Send](https://doc.rust-lang.org/1.100.1/core/marker/trait.Send.html "trait core::marker::Send"),

<a name="impl-Sync-for-Api%253CT%253E"></a>

### impl\<T\> [Sync](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sync.html "trait core::marker::Sync") for [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

where T: [Sync](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sync.html "trait core::marker::Sync"),

<a name="impl-Unpin-for-Api%253CT%253E"></a>

### impl\<T\> [Unpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.Unpin.html "trait core::marker::Unpin") for [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

where T: [Unpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.Unpin.html "trait core::marker::Unpin"),

<a name="impl-UnsafeUnpin-for-Api%253CT%253E"></a>

### impl\<T\> [UnsafeUnpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.UnsafeUnpin.html "trait core::marker::UnsafeUnpin") for [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

where T: [UnsafeUnpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.UnsafeUnpin.html "trait core::marker::UnsafeUnpin"),

<a name="impl-UnwindSafe-for-Api%253CT%253E"></a>

### impl\<T\> [UnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.UnwindSafe.html "trait core::panic::unwind_safe::UnwindSafe") for [Api](struct.Api.md "struct tcl_bigip_rest::api::Api")\<T\>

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
