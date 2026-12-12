# WeightedTarget

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

Candidate target and its share of traffic in basis points.

```ts
export interface WeightedTarget {
  target: ObjectId;
  /** 10,000 basis points equals 100 percent. */
  basis_points: number;
}
```

## target

```ts
target: ObjectId;
```

## basis_points

```ts
basis_points: number;
```

10,000 basis points equals 100 percent.

## Usage

A target with 500 basis points receives 5 percent of traffic.

## Related reference

[`ObjectId`](object-id.md)
