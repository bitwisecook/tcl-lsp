# PoolMonitorMode

[Python manual](../python.md#api-reference)

The four monitor selection modes.

## Example

```python
from f5orchestrator import PoolMonitorMode
policy = pool.monitor_policy
if policy is not None and policy.mode == PoolMonitorMode.AtLeast:
    print(policy.minimum)
```

## Inherit

```python
Inherit: ClassVar[PoolMonitorMode]
```

Use an inherited monitor setting.

## Disabled

```python
Disabled: ClassVar[PoolMonitorMode]
```

Explicitly disable monitors.

## AllOf

```python
AllOf: ClassVar[PoolMonitorMode]
```

Require all listed monitors.

## AtLeast

```python
AtLeast: ClassVar[PoolMonitorMode]
```

Require the configured minimum of the listed monitors.
