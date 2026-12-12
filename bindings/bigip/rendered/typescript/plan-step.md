# PlanStep

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

One planned estate change and the identities that must be ready first.

```ts
export interface PlanStep {
  id: ObjectId;
  requires: ObjectId[];
  activation: boolean;
}
```

## id

```ts
id: ObjectId;
```

## requires

```ts
requires: ObjectId[];
```

## activation

```ts
activation: boolean;
```

## Usage

Check the other object identities in `requires` before an activation step.

## Related reference

[`ObjectId`](object-id.md)
