# Module lifecycle

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

Expand description

Guardrails shared by estate apply, compensation and retirement.

<a name="structs"></a>

## Structs

[CheckedChange](struct.CheckedChange.md "struct tcl_bigip_rest::lifecycle::CheckedChange")
A checked write carries the exact observation on which the operation depends.

[CooperativeFence](struct.CooperativeFence.md "struct tcl_bigip_rest::lifecycle::CooperativeFence")
One fence creation must precede the protected mutation in the same appliance transaction. Retain the fence while the baseline is reusable.

[ObjectId](struct.ObjectId.md "struct tcl_bigip_rest::lifecycle::ObjectId")
A native object ID within one configuration authority, distinct from a device ID.

<a name="enums"></a>

## Enums

[Change](enum.Change.md "enum tcl_bigip_rest::lifecycle::Change")

[FenceError](enum.FenceError.md "enum tcl_bigip_rest::lifecycle::FenceError")

[Kind](enum.Kind.md "enum tcl_bigip_rest::lifecycle::Kind")

[Observation](enum.Observation.md "enum tcl_bigip_rest::lifecycle::Observation")

[WriteResult](enum.WriteResult.md "enum tcl_bigip_rest::lifecycle::WriteResult")
