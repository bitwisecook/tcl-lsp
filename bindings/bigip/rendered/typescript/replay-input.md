# ReplayInput

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

Scope and captured profiler text for one offline replay.

```ts
export interface ReplayInput {
  virtual_path: string;
  rule: string;
  event: string;
  records: string;
  /** Records arrive newest first when true. The default is false. */
  newest_first?: boolean;
}
```

## virtual_path

```ts
virtual_path: string;
```

## rule

```ts
rule: string;
```

## event

```ts
event: string;
```

## records

```ts
records: string;
```

## newest_first

```ts
newest_first?: boolean;
```

Records arrive newest first when true. The default is false.

## Usage

Scope the capture with qualified virtual and rule paths, and use the recorded event name. Declare newest-first order when needed.
