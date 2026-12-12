# ObjectId

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

Managed identity independent of the native REST or tmsh spelling.

```ts
export interface ObjectId {
  authority: string;
  partition: string;
  kind: string;
  name: string;
}
```

## authority

```ts
authority: string;
```

## partition

```ts
partition: string;
```

## kind

```ts
kind: string;
```

## name

```ts
name: string;
```

## Usage

Read these fields as a tuple. For example, a pool can have authority `east`, partition `Common`, kind `pool` and name `/Common/checkout-backend`.
