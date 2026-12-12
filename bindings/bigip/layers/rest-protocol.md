# iControl REST protocol

[Stack manual](README.md) · [iControl REST endpoint reference](../icontrolrest/README.md) · [REST API](../rendered/rust-api/tcl_bigip_rest/api/index.md)

`Api<T>` takes a transport and uses operation-specific decoders for native
iControl REST. It preserves native paths and transaction IDs. Managed names
and desired state belong to the layer above.

## Operations

| Family | Inputs and results |
| --- | --- |
| Identity and version | Read the device identity and software version/build. A managed session uses this evidence to check snapshot ownership. |
| Objects and collections | Encode qualified paths with `object_path`. An object operation declares the expected kind and path. The collection result includes completeness. A failed or inconsistent page prevents a complete inventory. |
| Stats and logs | Decode rule timing, connection rows and scoped log output. A verified empty log query returns `None`. |
| Transactions | `begin` opens a transaction, `enqueue_with_receipt` preserves queue order, `commit` submits and `transaction_state` inspects. `discard` accepts only qualified absence as an already-gone result. |
| Commands | Decode commands by expected state and output envelope. A successful shell carrier response still needs a successful command result. |
| File transfer | Validate sequential content ranges, totals and byte limits, then stream to the caller's writer. The appliance job layer is responsible for collection, provenance and cleanup. |

This read keeps the requested identity and selects only the fields needed by
the caller. The appliance's typed `attachments` method should normally own
this read.

```rust
use tcl_bigip_rest::{
    api::{Api, Error, ObjectRequest, object_path},
    http::Method,
    transport::Transport,
};

fn read_virtual(api: &Api<impl Transport>, name: &str) -> Result<(), Error> {
    let path = format!(
        "{}?$select=fullPath,generation,rules",
        object_path("/mgmt/tm/ltm/virtual", name)
    );
    let response = api.object(ObjectRequest {
        method: Method::GET,
        path: &path,
        payload: None,
        kind: "tm:ltm:virtual:virtualstate",
        full_path: Some(name),
        projected: true,
    })?;
    println!("{}", response.body()["fullPath"]);
    Ok(())
}
```

## Classifying answers

Read `api::Error` for delivery and class. Preserve the appliance message,
status, API error and parsed mcpd code for diagnosis. An empty log range,
an invalid iRule, a denied role and an unrecognised gateway response need
different handling even if they share an HTTP status.

| Class | Handling |
| --- | --- |
| `Accepted` | Expected response shape. For a submitted change, wait for terminal status and verify readback. |
| `Empty` | Valid empty result for that operation. |
| `NotFound` | Verified absence for the requested resource. The current decoder requires the expected error envelope and mcpd code. |
| `Denied` | Privilege or scope failure. Retain the role diagnostic. |
| `Unauthenticated` | Authentication failure. Use the recognised issue to select recovery. |
| `Rejected` | Appliance refusal, for example a transaction compile diagnostic. |
| `Busy` | Recognised transient response. Apply retry policy only when the operation permits it. |
| `Unrecognised` | Evidence is insufficient to accept, retry, or treat the response as absence. |

## Read retries

The adapter can retry GET after a connection failure or a recognised
`Busy` response, for a maximum of three attempts. It uses `Retry-After`
when available and returns the response when the required delay exceeds
five seconds.
A transaction submission whose effect is uncertain belongs to
[readback and reconciliation](object-lifecycle.md#reconciliation), with its
original writer and transaction context. The strict decoder deliberately
reports an observed kindless 404 as `Unrecognised` until the device contract
qualifies that response shape.
[Response contract and evidence](../../../docs/design/f5/bigip-rest-response-contract.md)
