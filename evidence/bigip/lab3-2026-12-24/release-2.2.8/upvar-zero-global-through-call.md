# Does `upvar 0 ::n m` in a `call`ed proc write the global?

- **Status:** answered 2026-12-24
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
| 2026-12-24 | 21.1.0.4 build 0.0.3 | lab3, TMM, virtual server with `tcp` and `http`, SNAT automap | `LABGLOB 77` | Run by chunk 00; the lines are quoted here |

## What the answers mean

As expected. #3436 applies to iRules.

## Still open

Nothing.
