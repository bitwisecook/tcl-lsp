# PoolMember

[Python manual](../python.md#api-reference)

A pool member as captured in a snapshot.

## Example

```python
for member in pool.members:
    if member.endpoint is not None:
        print(member.name, member.endpoint.address)
```

## name

```python
name: str
```

Member name as captured by the model.

## endpoint

```python
endpoint: Endpoint | None
```

Parsed endpoint if the captured member contains a usable address and endpoint spelling.

Types [`Endpoint`](endpoint.md).
