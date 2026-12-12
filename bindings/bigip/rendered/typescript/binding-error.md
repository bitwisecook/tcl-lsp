# BindingError

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

An operation rejected by the versioned protocol. Transport failures use ordinary errors.

```ts
export class BindingError extends Error {
  /** Machine-readable rejection code. Inspect the inherited message for context. */
  readonly code: string;
  constructor(code: string, message: string);
}
```

## code

```ts
readonly code: string;
```

Machine-readable rejection code. Inspect the inherited message for context.

## constructor

```ts
constructor(code: string, message: string);
```

## Usage

Use the code to distinguish a [protocol error](../protocol/README.md#errors) from a process failure. The inherited `message` contains the diagnostic.
