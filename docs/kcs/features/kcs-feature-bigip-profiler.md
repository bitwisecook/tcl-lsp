# KCS: feature — BIG-IP Profiler

> **Audience:** User
> **Type:** Functionality

## Summary

Desktop VS Code panel for iRule event timing, connection counters, saved profiler traces and captured bytecode. It only reads from a BIG-IP.

## Applies to

VS Code desktop

## How to use

Install `f5-query` 2.2.8 or later from [f5-cli](https://github.com/bitwisecook/f5-cli/releases) and make sure it is on `PATH`. Then run `Tcl: Open BIG-IP Profiler` from the command palette.

- **Observe timing** and **Read connections** query a live BIG-IP and need a trusted workspace. Set up the host and credentials for `f5-query` first, because the panel never prompts for a password.
- **Open trace** replays a saved rule profiler log as call stacks and event steps. Add the bytecode captured for the same handler to see instruction counts and branch percentages.
- **Open bytecode** disassembles a captured handler without a trace.
- **Link source file** connects opcodes to a local file that contains one exact copy of the captured handler. Ranges are marked when you edit or delete them.

## Operational context

The panel runs `f5-query profile` and draws its JSON output. Flame graph widths are counts, not durations, because profiler timestamps record when a log entry was sent. Bytecode replay uses the opcode table for BIG-IP 21.1.0.1 build 0.0.26.

## File-path anchors

- [`editors/vscode/src/bigipProfiler.ts`](../../../editors/vscode/src/bigipProfiler.ts)
- [`editors/vscode/src/bigipProfilerHtml.ts`](../../../editors/vscode/src/bigipProfilerHtml.ts)
- [`editors/vscode/src/bigipFlame.mjs`](../../../editors/vscode/src/bigipFlame.mjs)

## Failure modes

- If `f5-query` is missing or older than 2.2.8, the panel shows the required version and a download link.
- **Link source file** refuses a file unless the captured handler matches exactly one range in it.

## Discoverability

- [KCS feature index](README.md)
- [Profiling guide](https://github.com/bitwisecook/bigip-control-rs/blob/main/docs/guides/profiling.md)
- [Compiler Explorer](kcs-feature-compiler-explorer.md)
