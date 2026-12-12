# Module managed

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

Expand description

Backend-neutral reads used by estate planning.

<a name="structs"></a>

## Structs

[Connection](struct.Connection.md "struct tcl_bigip_rest::managed::Connection")

[ConnectionQuery](struct.ConnectionQuery.md "struct tcl_bigip_rest::managed::ConnectionQuery")

[ConnectionTable](struct.ConnectionTable.md "struct tcl_bigip_rest::managed::ConnectionTable")

[Endpoint](struct.Endpoint.md "struct tcl_bigip_rest::managed::Endpoint")

[LegCounters](struct.LegCounters.md "struct tcl_bigip_rest::managed::LegCounters")

[MonitorPolicyError](struct.MonitorPolicyError.md "struct tcl_bigip_rest::managed::MonitorPolicyError")

[TmshDriver](struct.TmshDriver.md "struct tcl_bigip_rest::managed::TmshDriver")

[TmshList](struct.TmshList.md "struct tcl_bigip_rest::managed::TmshList")

<a name="enums"></a>

## Enums

[MonitorPolicy](enum.MonitorPolicy.md "enum tcl_bigip_rest::managed::MonitorPolicy")

[ReadError](enum.ReadError.md "enum tcl_bigip_rest::managed::ReadError")

<a name="traits"></a>

## Traits

[ConnectionDriver](trait.ConnectionDriver.md "trait tcl_bigip_rest::managed::ConnectionDriver")
Shared connection-table interface. Drivers own filter encoding and leg naming.

[ReadDriver](trait.ReadDriver.md "trait tcl_bigip_rest::managed::ReadDriver")
Read the projection used to compare a desired object with an observed one.

[TmshTransport](trait.TmshTransport.md "trait tcl_bigip_rest::managed::TmshTransport")
Invoke a typed read command through the authorised management carrier.
