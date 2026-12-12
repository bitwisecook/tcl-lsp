# Graph

[Python manual](../python.md#api-reference)

An immutable view of one configuration snapshot. Create it from SCF text or a captured file.

## Example

```python
graph = Graph.from_scf("ltm pool /Common/backend { }", authority="east")
assert graph.pool("/Common/backend").path == "/Common/backend"
```

## from_scf

```python
@staticmethod
def from_scf(source: str, *, authority: str='offline') -> Graph
```

Parse SCF text. The authority identifies the configuration source and defaults to `offline`.

## from_archive

```python
@staticmethod
def from_archive(path: str | PathLike[str], *, format: Literal['scf', 'ucs', 'qkview'], authority: str='offline', passphrase: str | None=None) -> Graph
```

Open a file as `scf`, `ucs` or `qkview`. Supply a passphrase for an encrypted UCS. Only recognised configuration members contribute to the graph.

## archive_sha256

```python
archive_sha256: str | None
```

SHA-256 of the original archive bytes, or `None` for a graph parsed from SCF text.

## archive_members

```python
archive_members: list[str] | None
```

Configuration member paths used for a container snapshot, or `None` when there are no container members.

## virtual_server

```python
def virtual_server(self, path: str) -> VirtualServer
```

Look up a virtual by qualified path. Raises `KeyError` when the path is absent.

Types [`VirtualServer`](virtual-server.md).

## pool

```python
def pool(self, path: str) -> Pool
```

Look up a pool by qualified path. Raises `KeyError` when the path is absent.

Types [`Pool`](pool.md).

## pool_link

```python
def pool_link(self, virtual_server: VirtualServer) -> PoolLink | None
```

Return the configured default pool link, including an unresolved link. Returns `None` when there is no default pool.

Types [`PoolLink`](pool-link.md), [`VirtualServer`](virtual-server.md).

## pool_links

```python
def pool_links(self, virtual_server: VirtualServer) -> list[PoolLink]
```

Follow supported links on the virtual and its rules or policies. Pass a virtual from this graph.

Types [`PoolLink`](pool-link.md), [`VirtualServer`](virtual-server.md).

## pools

```python
def pools(self, virtual_server: VirtualServer) -> list[Pool]
```

Return distinct resolved pools in first-link order.

Types [`Pool`](pool.md), [`VirtualServer`](virtual-server.md).
