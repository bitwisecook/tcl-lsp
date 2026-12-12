# RolloutMode

[Python manual](../python.md#api-reference)

The current direction or terminal state of the rollout.

## Example

```python
from f5orchestrator import RolloutMode
result = rollout.rollback()
assert result.mode == RolloutMode.RolledBack
```

## Apply

```python
Apply: ClassVar[RolloutMode]
```

Continue applying a planned stage.

## Rollback

```python
Rollback: ClassVar[RolloutMode]
```

Compensation is in progress or needs reconciliation.

## Complete

```python
Complete: ClassVar[RolloutMode]
```

The planned release stages have completed.

## RolledBack

```python
RolledBack: ClassVar[RolloutMode]
```

The requested compensation completed.
