# Does `trace variable` load in an iRule, and does the trace run?

- **Status:** open
- **Asked by:** chunk 08, LAB 4; #3294
- **Waiting on it:** PR #3418; the registry row for `trace`
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

#3418 keeps stores that a write trace can change. That was run on tclsh only.

## What is needed

A virtual server with the `tcp` and `http` profiles and a pool (`POOL` below) with one member that answers a GET. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
when HTTP_REQUEST {
    set x 5
    if {[catch {trace variable x w {set x 9 ;#}} err]} {
        log local0. "LABTRACE refused $err"
    } else {
        set x 6
        log local0. "LABTRACE $x"
    }
}
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** `LABTRACE 9`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. A refusal means that TMM has no `trace`: the registry should say so, and #3294 does not concern iRules. `LABTRACE 6` means that the trace is accepted and does not run.

## Still open

All of it.
