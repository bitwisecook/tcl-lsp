# Crate tcl_bigip_rest

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../rust.md)

Expand description

Native iControl REST transport, protocol adapter and checked appliance operations.

<a name="reexports"></a>

## Re-exports

<a name="reexport.http"></a>

`pub use ureq::http;`

<a name="modules"></a>

## Modules

[api](api/index.md "mod tcl_bigip_rest::api")
Typed iControl REST protocol operations over any transport.

[appliance](appliance/index.md "mod tcl_bigip_rest::appliance")
Checked desired-state operations for BIG-IP objects.

[application](application/index.md "mod tcl_bigip_rest::application")
Offline blue/green and canary release planning over estate allocations.

[archive](archive/index.md "mod tcl_bigip_rest::archive")
Read-only configuration views of BIG-IP snapshots.

[bindings](bindings/index.md "mod tcl_bigip_rest::bindings")
Versioned, offline requests for language bindings and Wasm hosts.

[estate](estate/index.md "mod tcl_bigip_rest::estate")
Plans and coordinates application changes across BIG-IP authorities.

[lifecycle](lifecycle/index.md "mod tcl_bigip_rest::lifecycle")
Guardrails shared by estate apply, compensation and retirement.

[managed](managed/index.md "mod tcl_bigip_rest::managed")
Backend-neutral reads used by estate planning.

[profile](profile/index.md "mod tcl_bigip_rest::profile")
Read-only profiling observations and transformations.

[transport](transport/index.md "mod tcl_bigip_rest::transport")
Origin-bound HTTP transport for iControl REST.
