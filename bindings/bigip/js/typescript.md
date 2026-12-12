# BIG-IP TypeScript binding

Use Node.js 18 or later and build `f5-query` as described in the
[binding index](../README.md). Import `index.mjs` from an ESM TypeScript file.
With `module` and `moduleResolution` set to `NodeNext`, TypeScript picks up
the adjacent [API declarations](index.d.mts).

```typescript
import { invoke } from "./index.mjs";

const policy = invoke("monitor_policy", "min 1 of { /Common/tcp /Common/https }");
if (policy.mode === "at_least") {
  console.log(policy.minimum, policy.monitors);
}
```

The operation name selects the return type. Profiling counters are decimal
strings, and callers can convert them to `bigint` when doing arithmetic.
`BindingError.code` identifies an operation rejection. The optional
`{ executable, timeout }` argument selects the local binary and sets the
process timeout in milliseconds. See the [Node.js guide](README.md) for the
runtime interface.

## API reference

- [`ObjectId`](../rendered/typescript/object-id.md)
- [`MonitorPolicy`](../rendered/typescript/monitor-policy.md)
- [`PlanStep`](../rendered/typescript/plan-step.md)
- [`PreviewStep`](../rendered/typescript/preview-step.md)
- [`WeightedTarget`](../rendered/typescript/weighted-target.md)
- [`ApplicationPlan`](../rendered/typescript/application-plan.md)
- [`ReplayInput`](../rendered/typescript/replay-input.md)
- [`Replay`](../rendered/typescript/replay.md)
- [`Options`](../rendered/typescript/options.md)
- [`BindingError`](../rendered/typescript/binding-error.md)
- [`invoke`](../rendered/typescript/invoke.md)
