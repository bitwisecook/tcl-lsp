# PreviewStep

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

A plan step compared against the observed estate. The reason explains a blocked action.

```ts
export type PreviewStep = PlanStep & {
  action: "create" | "update" | "already_satisfied" | "blocked";
  reason: string | null;
};
```

## Usage

Inspect `reason` for an operation blocked by the observed state.

## Related reference

[`PlanStep`](plan-step.md)
