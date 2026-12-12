# PoolLink

[Python manual](../python.md#api-reference)

A configured or inferred pool reference and its source in the graph.

## Example

```python
for link in graph.pool_links(vs):
    print(link.parent.path, link.parent_prop, link.reference)
```

## target

```python
target: Pool | None
```

Resolved pool, or `None` when the referenced pool cannot be resolved.

Types [`Pool`](pool.md).

## parent

```python
parent: GraphObject
```

Object carrying the source property.

Types [`GraphObject`](graph-object.md).

## parent_prop

```python
parent_prop: str
```

Name of the property that contributed the link.

## reference

```python
reference: str
```

Reference spelling recorded by the graph.
