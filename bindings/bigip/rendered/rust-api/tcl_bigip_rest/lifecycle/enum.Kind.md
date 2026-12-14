# Enum Kind

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

``` rust
pub enum Kind {
    Monitor,
    Pool,
    Rule,
    Virtual,
    Profile,
    FirewallPolicy,
    WafPolicy,
    DnsServerVirtual,
    DnsPool,
    WideIp,
}
```

<a name="variants"></a>

## Variants

<a name="variant.Monitor"></a>

### Monitor

<a name="variant.Pool"></a>

### Pool

<a name="variant.Rule"></a>

### Rule

<a name="variant.Virtual"></a>

### Virtual

<a name="variant.Profile"></a>

### Profile

<a name="variant.FirewallPolicy"></a>

### FirewallPolicy

<a name="variant.WafPolicy"></a>

### WafPolicy

<a name="variant.DnsServerVirtual"></a>

### DnsServerVirtual

<a name="variant.DnsPool"></a>

### DnsPool

<a name="variant.WideIp"></a>

### WideIp

<a name="trait-implementations"></a>

## Trait Implementations

<a name="trait-implementations-list"></a>

<a name="impl-Clone-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl [Clone](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html "trait core::clone::Clone") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="method.clone"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

#### fn [clone](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html#tymethod.clone)(&self) -\> Self

Returns a duplicate of the value. [Read more](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html#tymethod.clone)

<a name="method.clone_from"></a>

1.0.0 (const: [unstable](https://github.com/rust-lang/rust/issues/142757 "Tracking issue for const_clone")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/clone.rs.html#245-247)

#### fn [clone_from](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html#method.clone_from)(&mut self, source: &Self)

Performs copy-assignment from `source`. [Read more](https://doc.rust-lang.org/1.100.1/core/clone/trait.Clone.html#method.clone_from)

<a name="impl-Copy-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl [Copy](https://doc.rust-lang.org/1.100.1/core/marker/trait.Copy.html "trait core::marker::Copy") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="impl-Debug-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl [Debug](https://doc.rust-lang.org/1.100.1/core/fmt/trait.Debug.html "trait core::fmt::Debug") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="method.fmt"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

#### fn [fmt](https://doc.rust-lang.org/1.100.1/core/fmt/trait.Debug.html#tymethod.fmt)(&self, f: &mut [Formatter](https://doc.rust-lang.org/1.100.1/core/fmt/struct.Formatter.html "struct core::fmt::Formatter")\<'\_\>) -\> [Result](https://doc.rust-lang.org/1.100.1/core/fmt/type.Result.html "type core::fmt::Result")

Formats the value using the given formatter. [Read more](https://doc.rust-lang.org/1.100.1/core/fmt/trait.Debug.html#tymethod.fmt)

<a name="impl-Deserialize%253C%27de%253E-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl\<'de\> [Deserialize](https://docs.rs/serde_core/1.0.230/serde_core/de/trait.Deserialize.html "trait serde_core::de::Deserialize")\<'de\> for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="method.deserialize"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

#### fn [deserialize](https://docs.rs/serde_core/1.0.230/serde_core/de/trait.Deserialize.html#tymethod.deserialize)\<\_\_D\>(\_\_deserializer: \_\_D) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<Self, \_\_D::[Error](https://docs.rs/serde_core/1.0.230/serde_core/de/trait.Deserializer.html#associatedtype.Error "type serde_core::de::Deserializer::Error")\>

where \_\_D: [Deserializer](https://docs.rs/serde_core/1.0.230/serde_core/de/trait.Deserializer.html "trait serde_core::de::Deserializer")\<'de\>,

Deserialize this value from the given Serde deserializer. [Read more](https://docs.rs/serde_core/1.0.230/serde_core/de/trait.Deserialize.html#tymethod.deserialize)

<a name="impl-Eq-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl [Eq](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Eq.html "trait core::cmp::Eq") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="impl-Ord-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl [Ord](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html "trait core::cmp::Ord") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="method.cmp"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

#### fn [cmp](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#tymethod.cmp)(&self, other: &Self) -\> [Ordering](https://doc.rust-lang.org/1.100.1/core/cmp/enum.Ordering.html "enum core::cmp::Ordering")

This method returns an [`Ordering`](https://doc.rust-lang.org/1.100.1/core/cmp/enum.Ordering.html "enum core::cmp::Ordering") between `self` and `other`. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#tymethod.cmp)

<a name="method.max"></a>

1.21.0 (const: [unstable](https://github.com/rust-lang/rust/issues/143800 "Tracking issue for const_cmp")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/cmp.rs.html#1097-1099)

#### fn [max](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#method.max)(self, other: Self) -\> Self

where Self: [Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"),

Compares and returns the maximum of two values. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#method.max)

<a name="method.min"></a>

1.21.0 (const: [unstable](https://github.com/rust-lang/rust/issues/143800 "Tracking issue for const_cmp")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/cmp.rs.html#1136-1138)

#### fn [min](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#method.min)(self, other: Self) -\> Self

where Self: [Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"),

Compares and returns the minimum of two values. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#method.min)

<a name="method.clamp"></a>

1.50.0 (const: [unstable](https://github.com/rust-lang/rust/issues/143800 "Tracking issue for const_cmp")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/cmp.rs.html#1162-1164)

#### fn [clamp](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#method.clamp)(self, min: Self, max: Self) -\> Self

where Self: [Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"),

Restrict a value to a certain interval. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#method.clamp)

<a name="method.clamp_to"></a>

[Source](https://doc.rust-lang.org/1.100.1/src/core/cmp.rs.html#1197-1200)

#### fn [clamp_to](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#method.clamp_to)\<R\>(self, range: R) -\> Self

where Self: [Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"), R: [ClampBounds](https://doc.rust-lang.org/1.100.1/core/cmp/clamp/trait.ClampBounds.html "trait core::cmp::clamp::ClampBounds")\<Self\>,

🔬This is a nightly-only experimental API. (`clamp_to`)

Restrict a value to a certain range. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html#method.clamp_to)

<a name="impl-PartialEq-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl [PartialEq](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialEq.html "trait core::cmp::PartialEq") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="method.eq"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

#### fn [eq](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialEq.html#tymethod.eq)(&self, other: &Self) -\> [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html)

Equality operator `==`. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialEq.html#tymethod.eq)

<a name="method.ne"></a>

1.0.0 (const: [unstable](https://github.com/rust-lang/rust/issues/143800 "Tracking issue for const_cmp")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/cmp.rs.html#278)

#### fn [ne](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialEq.html#method.ne)(&self, other: [&Rhs](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)) -\> [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html)

Inequality operator `!=`. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialEq.html#method.ne)

<a name="impl-PartialOrd-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl [PartialOrd](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html "trait core::cmp::PartialOrd") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="method.partial_cmp"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

#### fn [partial_cmp](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#tymethod.partial_cmp)(&self, other: &Self) -\> [Option](https://doc.rust-lang.org/1.100.1/core/option/enum.Option.html "enum core::option::Option")\<[Ordering](https://doc.rust-lang.org/1.100.1/core/cmp/enum.Ordering.html "enum core::cmp::Ordering")\>

This method returns an ordering between `self` and `other` values if one exists. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#tymethod.partial_cmp)

<a name="method.lt"></a>

1.0.0 (const: [unstable](https://github.com/rust-lang/rust/issues/143800 "Tracking issue for const_cmp")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/cmp.rs.html#1502)

#### fn [lt](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#method.lt)(&self, other: [&Rhs](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)) -\> [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html)

Tests less than (for `self` and `other`) and is used by the `<` operator. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#method.lt)

<a name="method.le"></a>

1.0.0 (const: [unstable](https://github.com/rust-lang/rust/issues/143800 "Tracking issue for const_cmp")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/cmp.rs.html#1520)

#### fn [le](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#method.le)(&self, other: [&Rhs](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)) -\> [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html)

Tests less than or equal to (for `self` and `other`) and is used by the `<=` operator. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#method.le)

<a name="method.gt"></a>

1.0.0 (const: [unstable](https://github.com/rust-lang/rust/issues/143800 "Tracking issue for const_cmp")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/cmp.rs.html#1538)

#### fn [gt](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#method.gt)(&self, other: [&Rhs](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)) -\> [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html)

Tests greater than (for `self` and `other`) and is used by the `>` operator. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#method.gt)

<a name="method.ge"></a>

1.0.0 (const: [unstable](https://github.com/rust-lang/rust/issues/143800 "Tracking issue for const_cmp")) · [Source](https://doc.rust-lang.org/1.100.1/src/core/cmp.rs.html#1556)

#### fn [ge](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#method.ge)(&self, other: [&Rhs](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)) -\> [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html)

Tests greater than or equal to (for `self` and `other`) and is used by the `>=` operator. [Read more](https://doc.rust-lang.org/1.100.1/core/cmp/trait.PartialOrd.html#method.ge)

<a name="impl-Serialize-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl [Serialize](https://docs.rs/serde_core/1.0.230/serde_core/ser/trait.Serialize.html "trait serde_core::ser::Serialize") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="method.serialize"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

#### fn [serialize](https://docs.rs/serde_core/1.0.230/serde_core/ser/trait.Serialize.html#tymethod.serialize)\<\_\_S\>(&self, \_\_serializer: \_\_S) -\> [Result](https://doc.rust-lang.org/1.100.1/core/result/enum.Result.html "enum core::result::Result")\<\_\_S::[Ok](https://docs.rs/serde_core/1.0.230/serde_core/ser/trait.Serializer.html#associatedtype.Ok "type serde_core::ser::Serializer::Ok"), \_\_S::[Error](https://docs.rs/serde_core/1.0.230/serde_core/ser/trait.Serializer.html#associatedtype.Error "type serde_core::ser::Serializer::Error")\>

where \_\_S: [Serializer](https://docs.rs/serde_core/1.0.230/serde_core/ser/trait.Serializer.html "trait serde_core::ser::Serializer"),

Serialize this value into the given Serde serializer. [Read more](https://docs.rs/serde_core/1.0.230/serde_core/ser/trait.Serialize.html#tymethod.serialize)

<a name="impl-StructuralPartialEq-for-Kind"></a>

[Source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lifecycle.rs#L29)

### impl [StructuralPartialEq](https://doc.rust-lang.org/1.100.1/core/marker/trait.StructuralPartialEq.html "trait core::marker::StructuralPartialEq") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="synthetic-implementations"></a>

## Auto Trait Implementations

<a name="synthetic-implementations-list"></a>

<a name="impl-Freeze-for-Kind"></a>

### impl [Freeze](https://doc.rust-lang.org/1.100.1/core/marker/trait.Freeze.html "trait core::marker::Freeze") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="impl-RefUnwindSafe-for-Kind"></a>

### impl [RefUnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.RefUnwindSafe.html "trait core::panic::unwind_safe::RefUnwindSafe") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="impl-Send-for-Kind"></a>

### impl [Send](https://doc.rust-lang.org/1.100.1/core/marker/trait.Send.html "trait core::marker::Send") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="impl-Sync-for-Kind"></a>

### impl [Sync](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sync.html "trait core::marker::Sync") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="impl-Unpin-for-Kind"></a>

### impl [Unpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.Unpin.html "trait core::marker::Unpin") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="impl-UnsafeUnpin-for-Kind"></a>

### impl [UnsafeUnpin](https://doc.rust-lang.org/1.100.1/core/marker/trait.UnsafeUnpin.html "trait core::marker::UnsafeUnpin") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

<a name="impl-UnwindSafe-for-Kind"></a>

### impl [UnwindSafe](https://doc.rust-lang.org/1.100.1/core/panic/unwind_safe/trait.UnwindSafe.html "trait core::panic::unwind_safe::UnwindSafe") for [Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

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

<a name="impl-Comparable%253CK%253E-for-Q"></a>

### impl\<Q, K\> Comparable\<K\> for Q

where Q: [Ord](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Ord.html "trait core::cmp::Ord") + ?[Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"), K: [Borrow](https://doc.rust-lang.org/1.100.1/core/borrow/trait.Borrow.html "trait core::borrow::Borrow")\<Q\> + ?[Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"),

<a name="method.compare"></a>

#### fn compare(&self, key: [&K](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)) -\> [Ordering](https://doc.rust-lang.org/1.100.1/core/cmp/enum.Ordering.html "enum core::cmp::Ordering")

Compare self to `key` and return their ordering.

<a name="impl-DeserializeOwned-for-T"></a>

[Source](https://docs.rs/serde_core/1.0.230/src/serde_core/de/mod.rs.html#633)

### impl\<T\> [DeserializeOwned](https://docs.rs/serde_core/1.0.230/serde_core/de/trait.DeserializeOwned.html "trait serde_core::de::DeserializeOwned") for T

where T: for\<'de\> [Deserialize](https://docs.rs/serde_core/1.0.230/serde_core/de/trait.Deserialize.html "trait serde_core::de::Deserialize")\<'de\>,

<a name="impl-Equivalent%253CK%253E-for-Q"></a>

### impl\<Q, K\> Equivalent\<K\> for Q

where Q: [Eq](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Eq.html "trait core::cmp::Eq") + ?[Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"), K: [Borrow](https://doc.rust-lang.org/1.100.1/core/borrow/trait.Borrow.html "trait core::borrow::Borrow")\<Q\> + ?[Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"),

<a name="method.equivalent"></a>

#### fn equivalent(&self, key: [&K](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)) -\> [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html)

Checks if this value is equivalent to the given key. Read more

<a name="impl-Equivalent%253CK%253E-for-Q-1"></a>

### impl\<Q, K\> Equivalent\<K\> for Q

where Q: [Eq](https://doc.rust-lang.org/1.100.1/core/cmp/trait.Eq.html "trait core::cmp::Eq") + ?[Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"), K: [Borrow](https://doc.rust-lang.org/1.100.1/core/borrow/trait.Borrow.html "trait core::borrow::Borrow")\<Q\> + ?[Sized](https://doc.rust-lang.org/1.100.1/core/marker/trait.Sized.html "trait core::marker::Sized"),

<a name="method.equivalent-1"></a>

#### fn equivalent(&self, key: [&K](https://doc.rust-lang.org/1.100.1/std/primitive.reference.html)) -\> [bool](https://doc.rust-lang.org/1.100.1/std/primitive.bool.html)

Compare self to `key` and return `true` if they are equal.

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
