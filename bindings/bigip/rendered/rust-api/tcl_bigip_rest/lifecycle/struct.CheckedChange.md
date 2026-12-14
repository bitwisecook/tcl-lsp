# Struct CheckedChange

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub struct CheckedChange<'a> {
    pub object: &'a ObjectId,
    pub expected: &'a Observation,
    pub owner: &'a str,
    pub change: Change<'a>,
}
```

Expand description

A checked write carries the exact observation on which the operation depends.

<a name="fields"></a>

## Fields

`object: &'a `[`ObjectId`](struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId")`expected: &'a `[`Observation`](enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation")`owner: &'a `[`str`](https://doc.rust-lang.org/1.100.1/std/primitive.str.html)`change: `[`Change`](enum.Change.md "enum tcl_bigip_rest::lifecycle::Change")`<'a>`

<a name="implementations"></a>

## Implementations

<a name="implementations-list"></a>

<a name="impl-CheckedChange%253C%27_%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle/fence.rs#L71)

### impl [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'\_\>

<a name="method.cooperative_fence"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle/fence.rs#L77)

#### pub fn [cooperative_fence](#method.cooperative_fence)(&self) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[CooperativeFence](struct.CooperativeFence.md "struct tcl_bigip_rest::lifecycle::CooperativeFence"), [FenceError](enum.FenceError.md "enum tcl_bigip_rest::lifecycle::FenceError")\>

Derive the same fence for competing writes against the same object and authoritative revision, regardless of the owner or intended value.

##### Errors

Returns an error if the baseline lacks a verified revision or epoch.

<a name="impl-CheckedChange%253C%27_%253E-1"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L144)

### impl [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'\_\>

<a name="method.operations"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L149)

#### pub fn [operations](#method.operations)(&self) -\> [Option](https://doc.rust-lang.org/1.100.1/core/option/enum.Option.html "enum core::option::Option")\<ObjectTransition\<&[Value](https://docs.rs/serde_json/1.0.157/serde_json/value/enum.Value.html "enum serde_json::value::Value")\>\>

Resolve the forward operation and its inverse from the observed state. The adapter must still qualify both operations and the before-image. Unknown state and deletion of an absent object yield no transition.

<a name="trait-implementations"></a>

## Trait Implementations

<a name="trait-implementations-list"></a>

<a name="impl-Clone-for-CheckedChange%253C%27a%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L136)

### impl\<'a\> [Clone](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html "trait core::clone::Clone") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

<a name="method.clone"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L136)

#### fn [clone](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html#tymethod.clone)(&self) -\> Self

Returns a duplicate of the value. [Read more](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html#tymethod.clone)

<a name="method.clone_from"></a>

1.0.0 (const: [unstable](https://github.com/rust-lang/rust/issues/142757 "Tracking issue for const_clone")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/clone.rs.html#245-247)

#### fn [clone_from](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html#method.clone_from)(&mut self, source: &Self)

Performs copy-assignment from `source`. [Read more](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html#method.clone_from)

<a name="impl-Copy-for-CheckedChange%253C%27a%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L136)

### impl\<'a\> [Copy](https://doc.rust-lang.org/1.100.1/core/marker/trait.Copy.html "trait core::marker::Copy") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

<a name="impl-Debug-for-CheckedChange%253C%27a%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L136)

### impl\<'a\> [Debug](https://doc.rust-lang.org/1.100.1/core/fmt/trait.Debug.html "trait core::fmt::Debug") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

<a name="method.fmt"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L136)

#### fn [fmt](https://doc.rust-lang.org/1.100.1/core/fmt/trait.Debug.html#tymethod.fmt)(&self, f: &mut [Formatter](https://doc.rust-lang.org/1.100.1/core/fmt/struct.Formatter.html "struct core::fmt::Formatter")\<'\_\>) -\> [Result](https://doc.rust-lang.org/1.100.1/core/fmt/type.Result.html "type core::fmt::Result")

Formats the value using the given formatter. [Read more](https://doc.rust-lang.org/1.100.1/core/fmt/trait.Debug.html#tymethod.fmt)

<a name="synthetic-implementations"></a>

## Auto Trait Implementations

<a name="synthetic-implementations-list"></a>

<a name="impl-Freeze-for-CheckedChange%253C%27a%253E"></a>

### impl\<'a\> [Freeze](https://doc.rust-lang.org/1.100.1/core/marker/trait.Freeze.html "trait core::marker::Freeze") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

<a name="impl-RefUnwindSafe-for-CheckedChange%253C%27a%253E"></a>

### impl\<'a\> [RefUnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.RefUnwindSafe.html "trait core::panic::unwind_safe::RefUnwindSafe") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

<a name="impl-Send-for-CheckedChange%253C%27a%253E"></a>

### impl\<'a\> [Send](https://doc.rust-lang.org/1.100.1/core/marker/trait.Send.html "trait core::marker::Send") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

<a name="impl-Sync-for-CheckedChange%253C%27a%253E"></a>

### impl\<'a\> [Sync](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sync.html "trait core::marker::Sync") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

<a name="impl-Unpin-for-CheckedChange%253C%27a%253E"></a>

### impl\<'a\> [Unpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.Unpin.html "trait core::marker::Unpin") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

<a name="impl-UnsafeUnpin-for-CheckedChange%253C%27a%253E"></a>

### impl\<'a\> [UnsafeUnpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.UnsafeUnpin.html "trait core::marker::UnsafeUnpin") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

<a name="impl-UnwindSafe-for-CheckedChange%253C%27a%253E"></a>

### impl\<'a\> [UnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.UnwindSafe.html "trait core::panic::unwind_safe::UnwindSafe") for [CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'a\>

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

<a name="impl-CloneToUninit-for-T"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/clone.rs.html#648)

### impl\<T\> [CloneToUninit](https://doc.rust-lang.org/1.100.1/core/clone/trait.CloneToUninit.html "trait core::clone::CloneToUninit") for T

where T: [Clone](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html "trait core::clone::Clone"),

<a name="method.clone_to_uninit"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/clone.rs.html#650)

#### unsafe fn [clone_to_uninit](https://doc.rust-lang.org/1.100.1/core/clone/trait.CloneToUninit.html#tymethod.clone_to_uninit)(&self, dest: [\*mut](https://doc.rust-lang.org/1.100.1/std/primitive.pointer.html) [u8](https://doc.rust-lang.org/1.100.1/std/primitive.u8.html))

🔬This is a nightly-only experimental API. (`clone_to_uninit`)

Performs copy-assignment from `self` to `dest`. [Read more](https://doc.rust-lang.org/1.100.1/core/clone/trait.CloneToUninit.html#tymethod.clone_to_uninit)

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

<a name="impl-ToOwned-for-T"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/alloc/borrow.rs.html#72-74)

### impl\<T\> [ToOwned](https://doc.rust-lang.org/1.100.1/alloc/borrow/trait.ToOwned.html "trait alloc::borrow::ToOwned") for T

where T: [Clone](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html "trait core::clone::Clone"),

<a name="associatedtype.Owned"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/alloc/borrow.rs.html#76)

#### type [Owned](https://doc.rust-lang.org/1.100.1/alloc/borrow/trait.ToOwned.html#associatedtype.Owned) = T

The resulting type after obtaining ownership.

<a name="method.to_owned"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/alloc/borrow.rs.html#77)

#### fn [to_owned](https://doc.rust-lang.org/1.100.1/alloc/borrow/trait.ToOwned.html#tymethod.to_owned)(&self) -\> T

Creates owned data from borrowed data, usually by cloning. [Read more](https://doc.rust-lang.org/1.100.1/alloc/borrow/trait.ToOwned.html#tymethod.to_owned)

<a name="method.clone_into"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/alloc/borrow.rs.html#81)

#### fn [clone_into](https://doc.rust-lang.org/1.100.1/alloc/borrow/trait.ToOwned.html#method.clone_into)(&self, target: [&mut T](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html))

Uses borrowed data to replace owned data, usually by cloning. [Read more](https://doc.rust-lang.org/1.100.1/alloc/borrow/trait.ToOwned.html#method.clone_into)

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
