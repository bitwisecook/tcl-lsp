# `tcl test --json`

`tcl test` runs tcltest files in a real Tcl shell. With `--json` it writes one
JSON object per line to standard output, each as soon as it is known. The first
has `"version":1`; the number changes when a field changes meaning or goes away.
A field without a value is left out. Paths are absolute and lines start at 1.
`tcl-lsp-server --tcltest` takes the same arguments and writes the same lines.

```json
{"event":"start","version":1,"tclsh":"/usr/bin/tclsh9.0","shell":"tclsh","tcl":"9.0.5","tcltest":"2.6.1"}
{"event":"file","file":"/p/a.test"}
{"event":"output","file":"/p/a.test","test":"a-1","stream":"stdout","text":"hello"}
{"event":"test","file":"/p/a.test","line":4,"name":"a-1","description":"adds","status":"passed","durationMs":0.3}
{"event":"fileEnd","file":"/p/a.test","passed":1,"failed":0,"skipped":0}
{"event":"end","passed":1,"failed":0,"skipped":0}
```

The shell gets the file as in `tclsh FILE`, with nothing around it, so a test
gives the same result as it does by hand.

## Events

| `event` | Fields |
| --- | --- |
| `start` | `version`, `tclsh` (path), `shell` (`tclsh`, `tcltest`, `wish` or `tktest`), `tcl` and `tcltest` (versions) |
| `file` | `file`: this file starts |
| `output` | `file`, `test` (the test that was running), `stream` (`stdout` or `stderr`), `text` (one line) |
| `test` | see below |
| `fileEnd` | `file`, `passed`, `failed`, `skipped`, `tcltestCounts` (tcltest's own `passed` and `failed`, only when they differ from the tests reported), `error` (why the shell stopped before the end of the file) |
| `end` | `passed`, `failed`, `skipped`, over all files |

A `test` event has:

| Field | Meaning |
| --- | --- |
| `file`, `line` | The file that ran, and the line of the `test` command. No `line` when it is not known, such as for a computed name that more than one test could have, or a test in a helper file that `file` sources |
| `name`, `description` | As in the call. The description is known when it is written as a constant, or the test failed |
| `status` | `passed`, `failed` or `skipped` |
| `durationMs` | Time between tcltest's start and end lines, with setup and cleanup |
| `constraints` | The constraints that skipped the test |
| `needsShell` | The shell that has the commands those constraints look for: `tcltest` or `tktest` |
| `failures` | What went wrong, in tcltest's order |

An entry of `failures` has a `kind`, tcltest's own words as `message`, and what
applies of `expected`, `actual`, `match` (the `-match` mode) and `errorInfo`. The
kinds are `setup`, `result`, `errorCode`, `returnCode`, `output`, `errorOutput`,
`cleanup` and `other`.

## Arguments

`[--shell NAME | --tclsh PATH] [--cwd DIR] [--name NAME]... [--match PATTERN]...
[--skip PATTERN]... [--json] [--stop-on-eof] PATH... [-- TCLTEST-OPTION...]`

A program that starts the runner gives `--stop-on-eof` and keeps standard input
open. When that closes, also because the program itself died, the runner ends the
shell and exits.

## Exit code

| Code | Meaning |
| --- | --- |
| 0 | Every test passed or was skipped |
| 1 | A test failed, or a file stopped early |
| 2 | Nothing could be run. The reason is on standard error |
