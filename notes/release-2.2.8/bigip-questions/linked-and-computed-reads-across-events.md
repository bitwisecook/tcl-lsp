# Do `upvar 0`, `set $n`, `info vars` and `array names` in `HTTP_REQUEST` see variables that `CLIENT_ACCEPTED` set?

- **Status:** open
- **Asked by:** chunk 02, LAB (9); #3397
- **Waiting on it:** issue #3397 (unmarked, not started); `connection_scope.rs`
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

`tcl opt` deletes `set v 5` in case A on v2.2.7, `rust` and #3402, and W211 is reported for the array.

## What is needed

A virtual server with the `tcp` and `http` profiles and a pool (`POOL` below) with one member that answers a GET. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
when CLIENT_ACCEPTED { set v 5 }
when HTTP_REQUEST { upvar 0 v z; log local0. "LABLINK a $z" }
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** `LABLINK a 5`.

### B

```tcl
when CLIENT_ACCEPTED { set v 5 }
when HTTP_REQUEST { set n v; log local0. "LABLINK b [set $n]" }
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** `LABLINK b 5`.

### C

```tcl
when CLIENT_ACCEPTED { set v 5; set w(k) 6 }
when HTTP_REQUEST { log local0. "LABLINK c [lsort [info vars]] / [array names w]" }
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** A list with `v` and `w`, then `/ k`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. A form that the loader refuses drops out of #3397.

## Still open

All of it.
