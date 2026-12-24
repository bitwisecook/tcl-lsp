# Does `expr $s` in an iRule read a variable that is named in the text of `s`?

- **Status:** answered 2026-12-24
- **Asked by:** chunk 11, LAB (c); #3296
- **Waiting on it:** PR #3434
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

#3434 treats text that `expr` evaluates as code that may read variables. This was run on tclsh 8.4.20 only.

## What is needed

A virtual server with the `tcp` profile and a pool. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
when CLIENT_ACCEPTED { set x 4; set s {$x + 1}; log local0. "LABEXPR [expr $s]" }
```

- **Traffic:** One connection.
- **Expected:** `LABEXPR 5`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-24 | 21.1.0.4 build 0.0.3 | lab3, TMM, virtual server with `tcp` and `http`, SNAT automap | `LABEXPR 5`, with the loader warning `[use curly braces to avoid double substitution][$s]` | Run by chunk 00; the lines are quoted here |

## What the answers mean

As expected. #3296 applies to iRules.

## Still open

Nothing.
