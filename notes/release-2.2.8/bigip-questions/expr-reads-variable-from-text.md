# Does `expr $s` in an iRule read a variable that is named in the text of `s`?

- **Status:** open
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

## What the answers mean

Not answered yet. An error or other text would make the rule needlessly careful for iRules. No rewrite would be wrong.

## Still open

All of it.
