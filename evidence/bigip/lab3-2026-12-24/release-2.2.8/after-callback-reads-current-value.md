# Does an `after` script read the value a variable has when the script runs, and may `after` be used in `CLIENT_ACCEPTED`?

- **Status:** answered 2026-12-24
- **Asked by:** chunk 02, LAB (5); #3358
- **Waiting on it:** PR #3402; the `after` rows of `script_mentions.rs`
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

The appliance record (S5) shows that the variable exists in the callback. It does not show which value is read when the handler changes it after `after`.

## What is needed

A virtual server with the `tcp` profile and a pool. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
when CLIENT_ACCEPTED { set v a; after 9 { log local0. "LABAFT $v" }; set v b }
```

- **Traffic:** One connection held open for a second: `(sleep 1) | nc VS PORT`.
- **Expected:** `LABAFT b`.

### B

```tcl
when CLIENT_ACCEPTED { if {[catch {after 9 { log local0. "LABAFT ran" }} e]} { log local0. "LABAFT $e" } }
```

- **Traffic:** The same.
- **Expected:** `LABAFT ran`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-24 | 21.1.0.4 build 0.0.3 | lab3, TMM, virtual server with `tcp` and `http`, SNAT automap | A: `LABAFT b`. B: `LABAFT ran` | Run by chunk 00; the lines are quoted here |

## What the answers mean

As expected. An `after` script reads the value at the time it runs, and `after` works in `CLIENT_ACCEPTED`.

## Still open

Nothing.
