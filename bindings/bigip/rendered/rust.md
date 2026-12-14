# BIG-IP Rust bindings

[Manual index](../README.md) · [Stack manual](../layers/README.md) · [Crate source](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lib.rs)

## API reference

Open the [complete crate reference](rust-api/tcl_bigip_rest/index.md).
Each module indexes its structs, enums, traits, functions, and constants.
Each object page links its fields, variants, associated items, and source.

| Layer | Reference | Direct example link |
| --- | --- | --- |
| HTTP transport | [transport](rust-api/tcl_bigip_rest/transport/index.md) | [Client::new](rust-api/tcl_bigip_rest/transport/struct.Client.md#method.new) |
| REST protocol | [api](rust-api/tcl_bigip_rest/api/index.md) | [Api::object](rust-api/tcl_bigip_rest/api/struct.Api.md#method.object) |
| Managed appliance | [appliance](rust-api/tcl_bigip_rest/appliance/index.md) · [managed](rust-api/tcl_bigip_rest/managed/index.md) | [MonitorPolicy](rust-api/tcl_bigip_rest/managed/enum.MonitorPolicy.md) |
| Archive readers | [archive](rust-api/tcl_bigip_rest/archive/index.md) | [ArchiveDriver](rust-api/tcl_bigip_rest/archive/struct.ArchiveDriver.md) |
| Object lifecycle and estate | [lifecycle](rust-api/tcl_bigip_rest/lifecycle/index.md) · [estate](rust-api/tcl_bigip_rest/estate/index.md) | [Plan::build](rust-api/tcl_bigip_rest/estate/struct.Plan.md#method.build) |
| Application rollout | [application](rust-api/tcl_bigip_rest/application/index.md) | [Rollout::advance](rust-api/tcl_bigip_rest/application/struct.Rollout.md#method.advance) |
| Timing, profiling and bytecode | [profile](rust-api/tcl_bigip_rest/profile/index.md) | [disassemble](rust-api/tcl_bigip_rest/profile/fn.disassemble.md) |
| Offline language protocol | [bindings](rust-api/tcl_bigip_rest/bindings/index.md) | [invoke](rust-api/tcl_bigip_rest/bindings/fn.invoke.md) |

## Example

```rust
use tcl_bigip_rest::bindings::invoke;

fn main() -> serde_json::Result<()> {
    let request = r#"{"version":1,"operation":"monitor_policy","input":"/Common/tcp"}"#;
    let response: serde_json::Value = serde_json::from_str(&invoke(request)?)?;
    assert_eq!(response["result"]["mode"], "all_of");
    Ok(())
}
```

For native driver reads, archive access, estate planning and rollout fixture
examples, use the [Rust and Python walkthrough](../../../docs/design/f5/bigip-rust-python-examples.md).
The [offline protocol](protocol/README.md) describes the cross-language wire format.
