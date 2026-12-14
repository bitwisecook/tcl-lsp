# Struct Rollout

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub struct Rollout { /* private fields */ }
```

Expand description

In-process rollout control with one checked estate transaction per stage.

<a name="implementations"></a>

## Implementations

<a name="implementations-list"></a>

<a name="impl-Rollout"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/application/rollout.rs#L48)

### impl [Rollout](struct.Rollout.md "struct tcl_bigip_rest::application::Rollout")

<a name="method.new"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/application/rollout.rs#L53)

#### pub fn [new](#method.new)(release: [Release](struct.Release.md "struct tcl_bigip_rest::application::Release")) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<Self, [Error](enum.Error.md "enum tcl_bigip_rest::application::Error")\>

Plan and initialise a release.

##### Errors

Returns an error if the release topology or stages are invalid.

<a name="method.resume"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/application/rollout.rs#L70)

#### pub fn [resume](#method.resume)(self, journal: [Journal](../estate/struct.Journal.md "struct tcl_bigip_rest::estate::Journal")) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<Self, [Error](../estate/enum.Error.md "enum tcl_bigip_rest::estate::Error")\>

Resume from a checkpoint held by the caller’s release store.

##### Errors

Rejects a checkpoint whose plan differs from every stage of this release.

<a name="method.journal"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/application/rollout.rs#L81)

#### pub fn [journal](#method.journal)(&self) -\> &[Journal](../estate/struct.Journal.md "struct tcl_bigip_rest::estate::Journal")

<a name="method.stages"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/application/rollout.rs#L86)

#### pub fn [stages](#method.stages)(&self) -\> &\[[Stage](struct.Stage.md "struct tcl_bigip_rest::application::Stage")\]

<a name="method.current_stage"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/application/rollout.rs#L91)

#### pub fn [current_stage](#method.current_stage)(&self) -\> &[Stage](struct.Stage.md "struct tcl_bigip_rest::application::Stage")

<a name="method.mode"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/application/rollout.rs#L96)

#### pub fn [mode](#method.mode)(&self) -\> [Mode](../estate/enum.Mode.md "enum tcl_bigip_rest::estate::Mode")

<a name="method.advance"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/application/rollout.rs#L106)

#### pub fn [advance](#method.advance)( &mut self, backend: &mut impl [Backend](../estate/trait.Backend.md "trait tcl_bigip_rest::estate::Backend"), store: &mut impl [JournalStore](../estate/trait.JournalStore.md "trait tcl_bigip_rest::estate::JournalStore"), decision: [GateDecision](enum.GateDecision.md "enum tcl_bigip_rest::application::GateDecision"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Progress](enum.Progress.md "enum tcl_bigip_rest::application::Progress"), [Error](../estate/enum.Error.md "enum tcl_bigip_rest::estate::Error")\>

Start or resume a stage after approval. Approving a verified stage advances to the next stage. Rejecting requests compensation of the current stage to its prior verified allocation.

##### Errors

Returns the estate error, including pending objects after a failed write.

<a name="method.rollback"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/application/rollout.rs#L140)

#### pub fn [rollback](#method.rollback)( &mut self, backend: &mut impl [Backend](../estate/trait.Backend.md "trait tcl_bigip_rest::estate::Backend"), store: &mut impl [JournalStore](../estate/trait.JournalStore.md "trait tcl_bigip_rest::estate::JournalStore"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Vec](https://doc.rust-lang.org/1.100.1/alloc/vec/struct.Vec.html "struct alloc::vec::Vec")\<[ObjectId](../lifecycle/struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId")\>, [Error](../estate/enum.Error.md "enum tcl_bigip_rest::estate::Error")\>

Compensate the current stage. Call again to recover pending objects.

##### Errors

Returns a checkpoint or invalid journal error.

<a name="synthetic-implementations"></a>

## Auto Trait Implementations

<a name="synthetic-implementations-list"></a>

<a name="impl-Freeze-for-Rollout"></a>

### impl [Freeze](https://doc.rust-lang.org/1.100.1/core/marker/trait.Freeze.html "trait core::marker::Freeze") for [Rollout](struct.Rollout.md "struct tcl_bigip_rest::application::Rollout")

<a name="impl-RefUnwindSafe-for-Rollout"></a>

### impl [RefUnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.RefUnwindSafe.html "trait core::panic::unwind_safe::RefUnwindSafe") for [Rollout](struct.Rollout.md "struct tcl_bigip_rest::application::Rollout")

<a name="impl-Send-for-Rollout"></a>

### impl [Send](https://doc.rust-lang.org/1.100.1/core/marker/trait.Send.html "trait core::marker::Send") for [Rollout](struct.Rollout.md "struct tcl_bigip_rest::application::Rollout")

<a name="impl-Sync-for-Rollout"></a>

### impl [Sync](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sync.html "trait core::marker::Sync") for [Rollout](struct.Rollout.md "struct tcl_bigip_rest::application::Rollout")

<a name="impl-Unpin-for-Rollout"></a>

### impl [Unpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.Unpin.html "trait core::marker::Unpin") for [Rollout](struct.Rollout.md "struct tcl_bigip_rest::application::Rollout")

<a name="impl-UnsafeUnpin-for-Rollout"></a>

### impl [UnsafeUnpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.UnsafeUnpin.html "trait core::marker::UnsafeUnpin") for [Rollout](struct.Rollout.md "struct tcl_bigip_rest::application::Rollout")

<a name="impl-UnwindSafe-for-Rollout"></a>

### impl [UnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.UnwindSafe.html "trait core::panic::unwind_safe::UnwindSafe") for [Rollout](struct.Rollout.md "struct tcl_bigip_rest::application::Rollout")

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
