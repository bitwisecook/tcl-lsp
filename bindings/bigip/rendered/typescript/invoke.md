# invoke

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

Parse the native monitor expression and return its managed policy.

## monitor_policy

```ts
export function invoke(operation: "monitor_policy", input: string, options?: Options): MonitorPolicy;
```

[Input, result and runnable example](../protocol/monitor-policy.md)

## estate_preview

```ts
export function invoke(operation: "estate_preview", input: object, options?: Options): PreviewStep[];
```

[Input, result and runnable example](../protocol/estate-preview.md)

## application_plan

```ts
export function invoke(operation: "application_plan", input: object, options?: Options): ApplicationPlan;
```

[Input, result and runnable example](../protocol/application-plan.md)

## profile_replay

```ts
export function invoke(operation: "profile_replay", input: ReplayInput, options?: Options): Replay;
```

[Input, result and runnable example](../protocol/profile-replay.md)

## profile_disassemble

```ts
export function invoke(operation: "profile_disassemble", input: string, options?: Options): unknown;
```

[Input, result and runnable example](../protocol/profile-disassemble.md)

## Example

```ts
import { BindingError, invoke } from "./index.mjs";

try {
  const policy = invoke("monitor_policy", "/Common/tcp", { timeout: 5000 });
  if (policy.mode === "all_of") console.log(policy.monitors);
} catch (error) {
  if (error instanceof BindingError) console.error(error.code, error.message);
  else throw error;
}
```

## Related reference

[`MonitorPolicy`](monitor-policy.md) · [`PreviewStep`](preview-step.md) · [`ApplicationPlan`](application-plan.md) · [`ReplayInput`](replay-input.md) · [`Replay`](replay.md) · [`Options`](options.md)
