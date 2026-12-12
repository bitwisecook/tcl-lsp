# Options

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

Settings for launching the local f5-query process.

```ts
export interface Options {
  /** Absolute executable path or program on PATH. Defaults to `f5-query`. */
  executable?: string;
  /** Milliseconds allowed for the subprocess. Defaults to 30,000. */
  timeout?: number;
}
```

## executable

```ts
executable?: string;
```

Absolute executable path or program on PATH. Defaults to `f5-query`.

## timeout

```ts
timeout?: number;
```

Milliseconds allowed for the subprocess. Defaults to 30,000.

## Usage

Select the f5-query executable and the subprocess deadline in milliseconds.
