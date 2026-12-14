# Struct Router

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub struct Router<'a> { /* private fields */ }
```

Expand description

Route each configuration authority to its explicitly bound worker.

<a name="implementations"></a>

## Implementations

<a name="implementations-list"></a>

<a name="impl-Router%253C%27a%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L31)

### impl\<'a\> [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'a\>

<a name="method.bind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L36)

#### pub fn [bind](#method.bind)( &mut self, id: [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String"), authority: [Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), worker: &'a mut dyn [Backend](trait.Backend.md "trait tcl_bigip_rest::estate::Backend"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

Adds an authority and its permitted writer configuration.

##### Errors

Rejects duplicate authority bindings.

<a name="trait-implementations"></a>

## Trait Implementations

<a name="trait-implementations-list"></a>

<a name="impl-Backend-for-Router%253C%27_%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L67)

### impl [Backend](trait.Backend.md "trait tcl_bigip_rest::estate::Backend") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'\_\>

<a name="method.observe"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L68)

#### fn [observe](trait.Backend.md#tymethod.observe)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), object: &[ObjectId](../lifecycle/struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[Observation](../lifecycle/enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation"), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

Errors [Read more](trait.Backend.md#tymethod.observe)

<a name="method.qualify"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L72)

#### fn [qualify](trait.Backend.md#tymethod.qualify)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), change: [CheckedChange](../lifecycle/struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'\_\>, ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

Errors [Read more](trait.Backend.md#tymethod.qualify)

<a name="method.write"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L77)

#### fn [write](trait.Backend.md#tymethod.write)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), change: [CheckedChange](../lifecycle/struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")\<'\_\>, ) -\> [WriteResult](../lifecycle/enum.WriteResult.md "enum tcl_bigip_rest::lifecycle::WriteResult")

Queue the fence creation before this mutation in the same transaction. Submit once, enforcing the baseline and retaining the committed fence.

<a name="method.verify"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L84)

#### fn [verify](trait.Backend.md#tymethod.verify)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), step: &[PlanStep](struct.PlanStep.md "struct tcl_bigip_rest::estate::PlanStep"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

Errors [Read more](trait.Backend.md#tymethod.verify)

<a name="method.verify_restored"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L89)

#### fn [verify_restored](trait.Backend.md#tymethod.verify_restored)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), step: &[PlanStep](struct.PlanStep.md "struct tcl_bigip_rest::estate::PlanStep"), expected: &[Observation](../lifecycle/enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

Errors [Read more](trait.Backend.md#tymethod.verify_restored)

<a name="method.drained"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L99)

#### fn [drained](trait.Backend.md#tymethod.drained)( &mut self, authority: &[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority"), step: &[PlanStep](struct.PlanStep.md "struct tcl_bigip_rest::estate::PlanStep"), ) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<[()](https://doc.rust-lang.org/1.100.1/std/primitive.unit.html), [String](https://doc.rust-lang.org/1.100.1/alloc/string/struct.String.html "struct alloc::string::String")\>

Errors [Read more](trait.Backend.md#tymethod.drained)

<a name="impl-Default-for-Router%253C%27a%253E"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L26)

### impl\<'a\> [Default](https://doc.rust-lang.org/1.100.1/core/default/trait.Default.html "trait core::default::Default") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'a\>

<a name="method.default"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/router.rs#L26)

#### fn [default](https://doc.rust-lang.org/1.100.1/core/default/trait.Default.html#tymethod.default)() -\> Self

Returns the “default value” for a type. [Read more](https://doc.rust-lang.org/1.100.1/core/default/trait.Default.html#tymethod.default)

<a name="synthetic-implementations"></a>

## Auto Trait Implementations

<a name="synthetic-implementations-list"></a>

<a name="impl-RefUnwindSafe-for-Router%253C%27a%253E"></a>

### impl\<'a\> \![RefUnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.RefUnwindSafe.html "trait core::panic::unwind_safe::RefUnwindSafe") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'a\>

<a name="impl-Send-for-Router%253C%27a%253E"></a>

### impl\<'a\> \![Send](https://doc.rust-lang.org/1.100.1/core/marker/trait.Send.html "trait core::marker::Send") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'a\>

<a name="impl-Sync-for-Router%253C%27a%253E"></a>

### impl\<'a\> \![Sync](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sync.html "trait core::marker::Sync") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'a\>

<a name="impl-UnwindSafe-for-Router%253C%27a%253E"></a>

### impl\<'a\> \![UnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.UnwindSafe.html "trait core::panic::unwind_safe::UnwindSafe") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'a\>

<a name="impl-Freeze-for-Router%253C%27a%253E"></a>

### impl\<'a\> [Freeze](https://doc.rust-lang.org/1.100.1/core/marker/trait.Freeze.html "trait core::marker::Freeze") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'a\>

<a name="impl-Unpin-for-Router%253C%27a%253E"></a>

### impl\<'a\> [Unpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.Unpin.html "trait core::marker::Unpin") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'a\>

<a name="impl-UnsafeUnpin-for-Router%253C%27a%253E"></a>

### impl\<'a\> [UnsafeUnpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.UnsafeUnpin.html "trait core::marker::UnsafeUnpin") for [Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")\<'a\>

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
