# Module transport

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

Expand description

Origin-bound HTTP transport for iControl REST.

<a name="structs"></a>

## Structs

[Client](struct.Client.md "struct tcl_bigip_rest::transport::Client")

Reusable HTTPS client bound to a single management origin.

[Options](struct.Options.md "struct tcl_bigip_rest::transport::Options")

<a name="enums"></a>

## Enums

[Authentication](enum.Authentication.md "enum tcl_bigip_rest::transport::Authentication")

Authentication supplied by the caller’s credential store.

[Delivery](enum.Delivery.md "enum tcl_bigip_rest::transport::Delivery")

[Error](enum.Error.md "enum tcl_bigip_rest::transport::Error")

<a name="traits"></a>

## Traits

[Transport](trait.Transport.md "trait tcl_bigip_rest::transport::Transport")
Raw origin-relative HTTP requests, with status, headers and body preserved.
