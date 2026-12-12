# invoke

[JavaScript manual](../../js/README.md#api-reference)

```javascript
invoke(operation, input, { executable = "f5-query", timeout = 30000 } = {})
```

This synchronous function returns the parsed `result`. The input must be
serialisable as JSON. The optional executable is a program on PATH or a
caller-supplied path. The timeout is in milliseconds. A rejected operation
throws [BindingError](binding-error.md). A process failure, invalid JSON,
or invalid response envelope throws a host error.

```javascript
import { invoke } from "./index.mjs";

const policy = invoke("monitor_policy", "/Common/tcp", { timeout: 5000 });
console.log(policy.monitors);
```

[Operation inputs and examples](../protocol/README.md)
