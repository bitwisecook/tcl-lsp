# VirtualServer

[Python manual](../python.md#api-reference)

A virtual server in a configuration snapshot.

## Example

```python
vs = graph.virtual_server("/Common/checkout")
if vs.destination is not None:
    print(vs.destination.address)
```

## path

```python
path: str
```

Qualified object path.

## destination

```python
destination: Endpoint | None
```

Parsed destination, or `None` when the snapshot has no destination.

Types [`Endpoint`](endpoint.md).

## pool

```python
pool: Pool | None
```

Resolved default pool. Returns `None` when no pool is configured and raises `UnresolvedReferenceError` when the configured pool cannot be resolved.

Types [`Pool`](pool.md).
