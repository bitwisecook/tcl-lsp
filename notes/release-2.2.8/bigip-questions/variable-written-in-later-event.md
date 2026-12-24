# Does a variable written in `HTTP_RESPONSE` or `LB_SELECTED` reach the next request, and one written in `HTTP_REQUEST` reach `CLIENT_CLOSED`?

- **Status:** open
- **Asked by:** chunk 02, LAB (1) and (2); #3390
- **Waiting on it:** PR #3402; `connection_scope.rs`
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

A variable set in `HTTP_REQUEST` is measured to last to the next request. The other writers are not. `tcl opt` in v2.2.7 deletes them (O126); #3402 keeps them.

## What is needed

A virtual server with the `tcp` and `http` profiles and a pool (`POOL` below) with one member that answers a GET. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A, `HTTP_RESPONSE`

```tcl
when HTTP_REQUEST { if {[info exists v]} { log local0. "LABLATE a $v" } }
when HTTP_RESPONSE { set v resp }
```

- **Traffic:** Two GETs on one client connection: `curl -s -o /dev/null -o /dev/null http://VS/ http://VS/`.
- **Expected:** One line, `LABLATE a resp`, from the second request.

### B, `LB_SELECTED`

```tcl
when HTTP_REQUEST { if {[info exists v]} { log local0. "LABLATE b $v" } }
when LB_SELECTED { set v lb }
```

- **Traffic:** Two GETs on one client connection: `curl -s -o /dev/null -o /dev/null http://VS/ http://VS/`.
- **Expected:** One line, `LABLATE b lb`, from the second request.

### C, `CLIENT_CLOSED`

```tcl
when HTTP_REQUEST { set v 5 }
when CLIENT_CLOSED { log local0. "LABLATE c $v" }
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** `LABLATE c 5`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. No line in A or B means that the store is dead there and #3402 keeps it for nothing. That is safe.

## Still open

All of it.
