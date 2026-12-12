# ApplicationPlan

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

Ordered canary or blue/green stages for a validated release manifest.

```ts
export interface ApplicationPlan {
  application: string;
  blue_revision: string;
  green_revision: string;
  stages: Array<{
    stage: number;
    promotion: boolean;
    estate_revision: string;
    allocations: Record<string, { ingress: ObjectId; before: WeightedTarget[]; after: WeightedTarget[] }>;
    steps: PlanStep[];
  }>;
}
```

## application

```ts
application: string;
```

## blue_revision

```ts
blue_revision: string;
```

## green_revision

```ts
green_revision: string;
```

## stages

```ts
stages: Array<{
    stage: number;
    promotion: boolean;
    estate_revision: string;
    allocations: Record<string, { ingress: ObjectId; before: WeightedTarget[]; after: WeightedTarget[] }>;
    steps: PlanStep[];
  }>;
```

## Usage

Each stage contains its ordinal, promotion flag, estate revision, site allocations and ordered changes. See the [application plan operation](../protocol/application-plan.md) for a release example.

## Related reference

[`ObjectId`](object-id.md) · [`PlanStep`](plan-step.md) · [`WeightedTarget`](weighted-target.md)
