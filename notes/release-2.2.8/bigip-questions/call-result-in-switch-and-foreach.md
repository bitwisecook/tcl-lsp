# Does `[call p]` run once in a `switch` subject, a `foreach` list, an array index and a quoted word?

- **Status:** open
- **Asked by:** chunk 02, LAB (8); #3167
- **Waiting on it:** merged in PR #3342; this confirms it
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

#3342 keeps procs that are only reached this way. The rule was compared as text and never loaded.

## What is needed

A virtual server with the `tcp` and `http` profiles and a pool (`POOL` below) with one member that answers a GET. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
proc p {} { log local0. "LABCALL called"; return 1 }
when HTTP_REQUEST {
    switch [call p] { 1 { log local0. "LABCALL sw" } }
    foreach x [call p] { log local0. "LABCALL fe" }
    set a(1) z
    log local0. "LABCALL $a([call p])"
    log local0. "LABCALL {[call p]}"
}
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** `called` four times, and `sw`, `fe`, `z` and `{1}` once each.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. A form that the loader refuses needs no support.

## Still open

All of it.
