# UnresolvedReferenceError

[Python manual](../python.md#api-reference)

A `LookupError` raised when a configured reference cannot be resolved.

## Example

```python
from f5orchestrator import UnresolvedReferenceError
try:
    print(vs.pool)
except UnresolvedReferenceError:
    print(graph.pool_link(vs).reference)
```
