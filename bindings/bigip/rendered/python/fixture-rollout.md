# FixtureRollout

[Python manual](../python.md#api-reference)

Runs an offline application release against an in-memory estate. Each call exercises the same checked Rust transition used by the planner fixtures.

## Example

```python
from pathlib import Path
from f5orchestrator import FixtureRollout

rollout = FixtureRollout.from_json(
    Path("docs/design/f5/examples/checkout-two-site-release.json").read_text()
)
rollout.apply()
assert rollout.weights("east").green == 500
rollout.rollback()
```

## from_json

```python
@staticmethod
def from_json(manifest: str) -> FixtureRollout
```

Validate a release manifest and start the fixture estate at all-blue. Raises `ValueError` for an invalid release.

## stage_count

```python
stage_count: int
```

Number of stages in the release plan.

## current_stage

```python
current_stage: int
```

Number of the stage the fixture is processing.

## apply

```python
def apply(self, *, reject_site: str | None=None, fail_verification_site: str | None=None) -> RolloutOutcome
```

Advance one stage. Use `reject_site` to simulate a refused change or `fail_verification_site` to simulate failed readback. An unknown site raises `KeyError`.

Types [`RolloutOutcome`](rollout-outcome.md).

## rollback

```python
def rollback(self) -> RolloutOutcome
```

Compensate the current stage. Inspect the outcome for any pending objects.

Types [`RolloutOutcome`](rollout-outcome.md).

## weights

```python
def weights(self, site: str) -> TrafficWeights
```

Read the site’s current blue and green allocation. An unknown site raises `KeyError`.

Types [`TrafficWeights`](traffic-weights.md).

## writes

```python
writes: list[WriteReceipt]
```

Recorded forward and compensating write attempts, in execution order.

Types [`WriteReceipt`](write-receipt.md).
