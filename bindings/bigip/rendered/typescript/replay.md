# Replay

[TypeScript manual](../../js/typescript.md#api-reference) · [Declarations](../../js/index.d.mts)

Frame order, observed opcodes, per-stack counts and capture diagnostics.

```ts
export interface Replay {
  frames: unknown[];
  instructions: Array<{ opcode: string; parent: number; line: number }>;
  command_stacks: Array<{ stack: string[]; count: string }>;
  opcode_stacks: Array<{ stack: string[]; count: string }>;
  incomplete_events: number;
  malformed_lines: number[];
  unattributed_records: number;
  capture_notices: number[];
}
```

## frames

```ts
frames: unknown[];
```

## instructions

```ts
instructions: Array<{ opcode: string; parent: number; line: number }>;
```

## command_stacks

```ts
command_stacks: Array<{ stack: string[]; count: string }>;
```

## opcode_stacks

```ts
opcode_stacks: Array<{ stack: string[]; count: string }>;
```

## incomplete_events

```ts
incomplete_events: number;
```

## malformed_lines

```ts
malformed_lines: number[];
```

## unattributed_records

```ts
unattributed_records: number;
```

## capture_notices

```ts
capture_notices: number[];
```

## Usage

The frame array is untyped in this binding. Use the [wire reference](../protocol/profile-replay.md) for its shape. Convert decimal string counts to `bigint` for arithmetic.
