# Checked object lifecycle

[Stack manual](README.md) · [Lifecycle API](../rendered/rust-api/tcl_bigip_rest/lifecycle/index.md) · [Managed appliance](managed-appliance.md)

Lifecycle translates desired state and evidence into one proposed object
transition. Each transition carries the exact observation it depends on
and a way to reverse it. It exposes the plan even when writes are disabled.

## Observe and plan

| Observation | What it permits the planner to infer |
| --- | --- |
| `Unknown` | A decision needs further evidence. Examples include denied reads, missing projections and unmatched error shapes. |
| `Absent` | Supported evidence of absence. A fenced create still needs an authoritative absence epoch. |
| `VersionedAbsent` | Absence with an epoch that changes across create/delete cycles. |
| `Present` | A revision, owner when known, and projected value. An inverse update or recreate needs a complete restorable before-image and the required ownership. |

A `CheckedChange` wraps the object identity, current observation, owner and
requested change. `operations()` supplies `Create` paired with `Delete`,
`Delete` paired with `Create(before)`, or `Update(after)` paired with
`Update(before)`. Backend qualification determines which property or
collection commands implement both directions. Borrowed objects may satisfy
dependencies when observed in the required state, while the plan keeps
mutation rights with the owner.

For virtual iRule attachments, plan add, delete or replace-all as an exact
ordered replacement with the original ordered list as its inverse. The
appliance detects an already satisfied edit before submission. Other
collections can require per-entry operations or a full list replacement.
Qualify the operation shape per kind, version and driver.
[Attachment planner](../rendered/rust-api/tcl_bigip_rest/appliance/struct.Appliance.md#method.plan_attachment_edit)

## Preview the forward and inverse operations

This example computes a plan only. The versioned absence below is fixture
data. A managed driver needs genuine authority evidence to produce it.

```rust
use serde_json::json;
use tcl_bigip_rest::lifecycle::{Change, CheckedChange, Kind, ObjectId, Observation};

fn main() {
    let object = ObjectId {
        authority: "east".into(),
        partition: "Common".into(),
        kind: Kind::Rule,
        name: "/Common/App/example".into(),
    };
    let expected = Observation::VersionedAbsent {
        revision: "fixture-absence-1".into(),
    };
    let desired = json!({"source": "when HTTP_REQUEST { }"});
    let edit = CheckedChange {
        object: &object,
        expected: &expected,
        owner: "checkout",
        change: Change::Ensure(&desired),
    };
    assert!(edit.operations().is_some());
    assert!(edit.cooperative_fence().is_ok());
}
```

## Fences and before-images

`cooperative_fence()` derives an identity from the object and authoritative
baseline, so competing cooperating writers derive the same fence. A
qualified backend queues fence creation ahead of the mutation and checks
both acknowledgements are in one transaction and in order. It also owns
baseline lifetime, absence epochs, fence retention and post-commit readback.
A fence controls participating writers. Native mechanisms that can change
the configuration independently still affect observed state.

Use a kind-specific restorable projection. Subcollections need their own
captured membership and values. Secret or write-only fields may make
recreation incomplete, and response-only fields need stripping. Record
these limits before preflight. An appliance generation, a tmsh content hash
or an archive timestamp alone cannot substitute for commit-time protection.
[Cooperative fencing evidence](../../../docs/design/f5/bigip-21-transaction-fencing.md) · [Write safety](../../../docs/design/f5/bigip-rest-workspace-sync.md#write-safety)

## Reconciliation

Use the same writer, identity and baseline evidence after a failed or
interrupted exchange. A compile rejection is definitive for the qualified
transaction response. An uncertain commit needs observation before another
attempt. A completed transaction with a different readback returns
`Superseded` from the appliance layer. `Reconciled` reports a matching
readback after submission whose terminal status could not be established.
`Unchanged` and `Applied` distinguish an already-satisfied request from a
verified change. Preserve the original diagnostic even if compensation
also encounters an error.
[Appliance outcomes](../rendered/rust-api/tcl_bigip_rest/appliance/enum.Outcome.md)

The production qualification table currently keeps native writes disabled.
The [scripted appliance tests](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/tests/appliance.rs)
exercise conflict, role denial, compile failure, cancellation and commit
recovery with isolated fixture capabilities. For a full rollback rehearsal,
use the [application fixture](application.md#rehearse-a-canary).
