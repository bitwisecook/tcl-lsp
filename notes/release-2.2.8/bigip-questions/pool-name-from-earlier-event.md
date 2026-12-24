# Does `[catch {pool $mode}]` in `HTTP_REQUEST` read a variable that `CLIENT_ACCEPTED` set, and what does the client see when the `set` is missing?

- **Status:** open
- **Asked by:** chunk 02, LAB (7); #3358, #3166
- **Waiting on it:** PR #3402; `connection_scope.rs`
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

`tcl opt` in v2.2.7 and on `rust` `b1337f041` deletes the `set` (O126). #3402 keeps it. The harm in the issue, that every request is rejected, was reasoned and not run.

## What is needed

A virtual server with the `tcp` and `http` profiles and a pool (`POOL` below) with one member that answers a GET. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A, as written

```tcl
when CLIENT_ACCEPTED { set mode POOL }
when HTTP_REQUEST {
    if {[catch {pool $mode} e]} { log local0. "LABPOOL $e"; reject }
}
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** Status 200 and no `LABPOOL` line.

### B, as v2.2.7 rewrites it

```tcl
when CLIENT_ACCEPTED { }
when HTTP_REQUEST {
    if {[catch {pool $mode} e]} { log local0. "LABPOOL $e"; reject }
}
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** `LABPOOL can't read "mode": no such variable`, and the client is reset.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. A and B as expected confirm that #3358 is a real miscompile. If B also answers 200, the issue text is wrong, but keeping the store is still right.

## Still open

All of it.
