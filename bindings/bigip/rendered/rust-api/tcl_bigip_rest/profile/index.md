# Module profile

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

Expand description

Read-only profiling observations and transformations.

<a name="structs"></a>

## Structs

[Attribution](struct.Attribution.md "struct tcl_bigip_rest::profile::Attribution")

[Connection](struct.Connection.md "struct tcl_bigip_rest::profile::Connection")

[ConnectionLeg](struct.ConnectionLeg.md "struct tcl_bigip_rest::profile::ConnectionLeg")

[ConnectionSnapshot](struct.ConnectionSnapshot.md "struct tcl_bigip_rest::profile::ConnectionSnapshot")

[Counter](struct.Counter.md "struct tcl_bigip_rest::profile::Counter")

Serialise counters as decimal strings for lossless JSON consumers.

[Disassembly](struct.Disassembly.md "struct tcl_bigip_rest::profile::Disassembly")

[EventTiming](struct.EventTiming.md "struct tcl_bigip_rest::profile::EventTiming")

[ExecutionDelta](struct.ExecutionDelta.md "struct tcl_bigip_rest::profile::ExecutionDelta")

[Occurrence](struct.Occurrence.md "struct tcl_bigip_rest::profile::Occurrence")

[OpcodeOccurrence](struct.OpcodeOccurrence.md "struct tcl_bigip_rest::profile::OpcodeOccurrence")

[Replay](struct.Replay.md "struct tcl_bigip_rest::profile::Replay")

[ReplayScope](struct.ReplayScope.md "struct tcl_bigip_rest::profile::ReplayScope")

[RuleTiming](struct.RuleTiming.md "struct tcl_bigip_rest::profile::RuleTiming")

[StackCount](struct.StackCount.md "struct tcl_bigip_rest::profile::StackCount")

[TimingSample](struct.TimingSample.md "struct tcl_bigip_rest::profile::TimingSample")

<a name="enums"></a>

## Enums

[BytecodeError](enum.BytecodeError.md "enum tcl_bigip_rest::profile::BytecodeError")

[Frame](enum.Frame.md "enum tcl_bigip_rest::profile::Frame")

[RecordOrder](enum.RecordOrder.md "enum tcl_bigip_rest::profile::RecordOrder")

<a name="functions"></a>

## Functions

[attribute](fn.attribute.md "fn tcl_bigip_rest::profile::attribute")
Compute handler-relative line counts and branch choices for an imported BIG-IP 21.1.0.1 handler. The caller pairs matching deployed evidence.

[disassemble](fn.disassemble.md "fn tcl_bigip_rest::profile::disassemble")
Decode a captured BIG-IP 21.1.0.1 handler without a trace.

[replay](fn.replay.md "fn tcl_bigip_rest::profile::replay")
Normalise one captured log snapshot. Times are opaque ordering evidence. Folded counts come only from complete, unambiguous groups in the requested scope.
