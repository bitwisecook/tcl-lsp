# Traffic allocation and application releases

[Stack manual](README.md) · [Application API](../rendered/rust-api/tcl_bigip_rest/application/index.md) · [Python fixture API](../rendered/python/fixture-rollout.md)

Application rollout selects which serving revision should receive traffic
and when to advance. Estate executes and verifies the changes that realise
one stage. Take the allocation decision at an existing client-facing
listener, with blue and green behind it through distinct downstream
targets. A planned rename or migration can use the same approach by
building a peer serving path first, shifting and verifying traffic, then
draining the former path before retirement.

## Allocation

`Plan::allocate` takes an ingress and `before` and `after` target weights
in basis points. Each allocation totals 10,000, where 500 equals 5 percent.
The plan checks that targets belong to the serving graph, retains needed
dependencies, and compares canonical typed endpoint and object values.
The first implementation models allocation at LTM listeners. Policy,
persistent sessions, DNS caches and request characteristics affect realised
traffic, so intended weights and measured distribution are different inputs.
[Traffic allocation reference](../rendered/rust-api/tcl_bigip_rest/estate/struct.Allocation.md)

## Release strategies and gates

| Strategy or decision | Result |
| --- | --- |
| Blue/green | One promotion from all-blue to all-green across the selected sites. |
| Canary | A sequence of scoped green weights, then full promotion. Omitted sites retain their previous allocation. |
| Hold | The Rust rollout leaves the stage in place while the caller waits for readiness or observations. |
| Approve | Apply or reconcile the current stage. Approving a verified stage advances the release when there is another stage. |
| Reject | Compensate the current stage to its prior verified allocation and report any pending objects. |

Provide telemetry and approvals at the application boundary. Clients can
supply sample windows, readiness, error rate, latency, realised weights and
approval as policy inputs. Rust exposes explicit gate decisions. Live traffic
mutation, automatic telemetry-driven promotion, and a supplied durable
whole-release service require further work. The Python fixture drives the
same checked branches with in-memory observations.

## Rehearse a canary

Preview the two-site fixture from the repository root.

```sh
f5-query application-plan docs/design/f5/examples/checkout-two-site-release.json
```

Apply the east canary and rehearse a west refusal during promotion.

```python
from pathlib import Path
from f5orchestrator import FixtureRollout

manifest = Path("docs/design/f5/examples/checkout-two-site-release.json").read_text()
release = FixtureRollout.from_json(manifest)
release.apply()
assert release.weights("east").green == 500
assert release.weights("west").green == 0

failed = release.apply(reject_site="west")
assert failed.failure is not None
assert release.weights("east").green == 500
assert release.weights("west").green == 0
for item in failed.pending:
    print(item.authority, item.path)
```

The failed promotion restores the preceding canary allocation. A policy
that returns the entire application to blue must also reverse that canary
as a separate checked transition. Keep blue until traffic drain and the
rollback window permit retirement.
[Gate and recovery design](../../../docs/design/f5/bigip-application-rollouts.md#gate-and-recovery-policy)
