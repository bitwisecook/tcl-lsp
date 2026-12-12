# ManagedObjectId

[Python manual](../python.md#api-reference)

Identity exposed for a rollout object or receipt.

## Example

```python
for receipt in rollout.writes:
    print(receipt.object.authority, receipt.object.path)
```

## authority

```python
authority: str
```

Configuration authority that owns the object.

## path

```python
path: str
```

Qualified object path.
