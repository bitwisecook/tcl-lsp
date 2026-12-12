# BindingError

[JavaScript manual](../../js/README.md#api-reference)

Extends the standard JavaScript `Error`. An operation rejection throws
this type with its [protocol code](../protocol/README.md#errors) and message.

## constructor

`new BindingError(code, message)`

## code

Machine-readable rejection code.

```javascript
import { BindingError, invoke } from "./index.mjs";

try {
  invoke("monitor_policy", "/Common/tcp");
} catch (error) {
  if (!(error instanceof BindingError)) throw error;
  console.error(error.code, error.message);
}
```
