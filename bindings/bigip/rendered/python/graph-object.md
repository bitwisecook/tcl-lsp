# GraphObject

[Python manual](../python.md#api-reference)

Read-only identity of a configuration graph object.

## Example

```python
source = graph.pool_link(vs)
if source is not None:
    print(source.parent.authority, source.parent.kind, source.parent.path)
```

## authority

```python
authority: str
```

Configuration authority supplied when opening the snapshot.

## kind

```python
kind: str
```

Configuration model kind, for example `ltm_virtual`.

## path

```python
path: str
```

Qualified object path.
