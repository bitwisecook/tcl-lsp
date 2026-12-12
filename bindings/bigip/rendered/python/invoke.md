# invoke

[Python manual](../python.md#api-reference)

Execute one version 1 offline operation. The dictionary has `version` and exactly one of `result` or `error`. Use the [operation reference](../protocol/README.md) for request and response shapes.

## Example

```python
from f5orchestrator import invoke

response = invoke("monitor_policy", "/Common/tcp")
assert response["result"]["mode"] == "all_of"
```

```python
def invoke(operation: str, input_data: object) -> dict[str, object]
```
