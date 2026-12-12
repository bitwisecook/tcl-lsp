# Pool

[Python manual](../python.md#api-reference)

A pool resolved in a configuration snapshot.

## Example

```python
pool = graph.pool("/Common/backend")
for member in pool.members:
    print(member.name, member.endpoint)
```

## path

```python
path: str
```

Qualified object path.

## members

```python
members: list[PoolMember]
```

Pool member views in the order returned by the configuration model.

Types [`PoolMember`](pool-member.md).

## monitor_policy

```python
monitor_policy: PoolMonitorPolicy | None
```

Managed monitor policy, or `None` when the snapshot omits the expression. Raises `ValueError` if the expression cannot be parsed.

Types [`PoolMonitorPolicy`](pool-monitor-policy.md).
