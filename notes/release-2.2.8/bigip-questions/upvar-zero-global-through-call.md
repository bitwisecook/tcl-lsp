# Does `upvar 0 ::n m` in a `call`ed proc write the global?

- **Status:** open
- **Asked by:** chunk 11, LAB (b); #3436
- **Waiting on it:** `claude/2.2.8-11-3347`; the `upvar 0 ::name` row
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

The branch treats a store through such a link as a write to the global. [bigip-name-029](https://github.com/bitwisecook/tcl-lsp/blob/bigip-21-question-answers/evidence/bigip/questions/bigip-name-029.md) measured the link in `RULE_INIT`, not in a proc reached by `call`.

## What is needed

A virtual server with the `tcp` profile and a pool. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
proc bump {} { upvar 0 ::n m; set m 77 }
when CLIENT_ACCEPTED { set ::n 41; call bump; log local0. "LABGLOB $::n" }
```

- **Traffic:** One connection.
- **Expected:** `LABGLOB 77`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. `LABGLOB 41` would mean that the link reaches another cell, and the row must not apply to iRules.

## Still open

All of it.
