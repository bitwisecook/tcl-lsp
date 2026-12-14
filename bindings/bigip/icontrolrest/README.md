# BIG-IP iControl REST reference

[BIG-IP v21 endpoints](modules/v21.md) · [Management stack](../layers/README.md) · [tmsh reference](../tmsh/README.md) · [Endpoint index by module](modules/README.md) · [Typed Rust API](../layers/rest-protocol.md)

The index brings together F5's public endpoint reference, the lab appliances'
advertised routes and the current adapter operations. Every indexed path
has a linkable row. Start with a module or follow one of these common routes.

- [LTM pool collections and resources](modules/tm-ltm.md#route-mgmt--tm--ltm--pool)
- [Virtual servers](modules/tm-ltm.md#route-mgmt--tm--ltm--virtual)
- [iRule execution timing](modules/tm-ltm.md#route-mgmt--tm--ltm--rule--resource-id--stats)
- [DNS wide IPs](modules/tm-gtm.md#route-mgmt--tm--gtm--wideip)
- [Transaction state](modules/tm-transaction.md#route-mgmt--tm--transaction--transaction-id)
- [UCS download worker](modules/shared.md#route-mgmt--shared--file-transfer--ucs-downloads)
- [Shared authentication](modules/shared.md#route-mgmt--shared--authn--login)

## How to read the index

| Column | Meaning |
| --- | --- |
| Path or template | A path from a resolver, an F5 URI, or an explicitly listed dynamic route. `{resource-id}` represents F5's `~resource id` placeholder. Concrete identifiers depend on the resource's natural key, partition and folder rules. |
| Lab OPTIONS status and Allow | The answer captured from BIG-IP VE **21.1.0.1 build 0.0.26**, using **admin [All]**. The profile manifests link the other captures. A blank result means LAB-02 did not send OPTIONS to that template. An observed status or Allow header describes that exchange. Verify the specific operation, role, provisioned modules and target build before using it. |
| F5 documented methods | The method list published for that exact collection or resource template. Follow the link for the resource's natural key, properties, defaults and access mode when F5 publishes them. |
| Lab evidence | References to additional lab work. Follow the identified LAB row to see the exact methods, resource, role, payload and readback. A collection link can summarise tests performed on particular children. |
| Adapter | A named implementation or fixture-facing entry point. A blank cell leaves the resource at the raw wire or generic decoder boundary, where the caller supplies the operation contract. |

The documented and observed methods can differ. For example, F5 lists
`OPTIONS, GET` on the pool collection in its public reference, while this
appliance advertised more verbs for the same path. Use the separate columns
to find the right evidence. The device inventory covers the three native
resolver indexes, `/mgmt/tm`, `/mgmt/shared` and `/mgmt/cm`. The
[v21 evidence bundle](../../../evidence/bigip/questions/pr-2787/v21-rest/README.md)
includes dynamic children found in historical transcripts, the methods
actually exercised, and open build, provisioning and role combinations.
The separate 8 December 21.1 lab reported 1,942 routes. Its path set
remains unavailable. BIG-IP Next and SOAP iControl have separate API contracts.
[Earlier discovery notes](../../../docs/design/f5/bigip-rest-workspace-sync.md#big-ip-211-rest-discovery-evidence)

## Operations and payloads

| Need | Entry point |
| --- | --- |
| Wire-level inspection of a documented or captured read | `Transport::send` sends an origin-relative HTTP request and preserves status, headers and bytes. Native application requests use GET, HEAD or OPTIONS. |
| Uniform JSON object or collection | `Api::object` and `Api::collection` take the path and expected response identity. A successful decode depends on the actual response contract. |
| Appliance operations with typed outcomes | Named adapter entries link to a decoder or managed operation. `Decoded read` and `Managed read` identify implemented read paths. `Authentication` identifies session lifecycle calls. `Fixture only` marks an exercised client path whose live application method is blocked. |
| Properties or request bodies outside those adapters | Use the linked F5 reference for the resource's schema and the lab transcript for qualified examples of that method and worker. Record an evidence gap when neither source supplies the contract. |
| Cross-device plans or rollback | Use [estate orchestration](../layers/estate.md) and the [object lifecycle](../layers/object-lifecycle.md). A route advertisement alone cannot authorise a mutation or its inverse. |

The stack has live write protection at the native transport. The route
reference makes undocumented or unqualified portions visible without
giving them mutation capability.

## Read a route from Rust

The generator also produces the [Rust route catalog](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/data/v21-routes.json).
Use the [catalogued read adapter](../layers/rest-protocol.md#catalogued-v21-reads)
for template binding, per-profile evidence and managed JSON decoding.
To update the driver catalog from revised evidence, pass
`--driver-catalog ../bigip-control-rs/rust/tcl-bigip-rest/data/v21-routes.json` to
`bindings/bigip/render-icontrolrest-reference.py`. The driver revision
is pinned in the workspace Cargo manifest.

Use the same transport for an unfamiliar read operation. This example
preserves the native response for inspection. Compare status and response
shape to the operation's evidence before acting on the result.

```rust
use tcl_bigip_rest::{
    http::{Request, Response},
    transport::{Error, Transport},
};

fn read_raw(
    connection: &impl Transport,
    path: &str,
) -> Result<Response<Vec<u8>>, Error> {
    let request = Request::get(path)
        .header("Accept", "application/json")
        .body(Vec::new())
        .map_err(|error| Error::Request(error.to_string()))?;
    connection.send(request)
}
```

For a qualified object use [the projected read example](../layers/rest-protocol.md#operations).
Use [the response contract](../../../docs/design/f5/bigip-rest-response-contract.md)
for authentication, definite rejections, absence, pagination and reconciliation.

## Sources and regeneration

- [F5 CloudDocs API reference](https://clouddocs.f5.com/api/icontrol-rest/APIRef.html). The [vendored endpoint facts](data/f5-clouddocs-endpoints.tsv) are a 12 December 2026 snapshot of the Collection URI, Resource URI and Methods fields of reachable APIRef documents. Each record links its source. The crawl visited 1,037 reachable pages, including directory pages, and extracted 1,766 URI declarations from endpoint pages.
- [LAB-02 route TSV](../../../evidence/bigip/questions/pr-2787/LAB-02-21.1.0.1-0.0.26-routes.tsv), [raw OPTIONS metadata](../../../evidence/bigip/questions/pr-2787/LAB-02-options.jsonl.gz), and [lab evidence index](../../../evidence/bigip/questions/pr-2787/README.md). The renderer checks that the two recorded inventories match.
- The [adapter ledger](data/adapter-operations.tsv) records named native entry points. The [additional templates](data/observed-templates.tsv) point to lab evidence outside the static resolver list.
- [Remaining capture questions](../../../docs/design/f5/bigip-lab-evidence-register.md). Add future build inventories with their own appliance identity, provisioning and role metadata.

```sh
make gen-bigip-rest-reference
make check-bigip-rest-reference
```
