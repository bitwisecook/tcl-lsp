# Does `upvar 1` in a `call`ed proc read a variable that an earlier event set, and do the computed forms load?

- **Status:** open
- **Asked by:** chunk 14, L14.1 and L14.2; chunk 08, LAB 2; #3393, #3293, #3452
- **Waiting on it:** PR #3432 and PR #3418; the `call` rows of `connection_scope.rs`
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

`tcl opt` in v2.2.7 and on `rust` deletes `set d 0`. [proc-upvar-frame](https://github.com/bitwisecook/tcl-lsp/blob/bigip-21-question-answers/evidence/bigip/questions/proc-upvar-frame.md) measured the frame from the same event. The read from a later event and the computed forms are not measured.

## What is needed

A virtual server with the `tcp` and `http` profiles and a pool (`POOL` below) with one member that answers a GET. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A, as written

```tcl
proc p {n} { upvar 1 $n x; log local0. "LABUPV $x" }
when HTTP_REQUEST { set d 0; call p d }
when HTTP_RESPONSE { call p d }
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** `LABUPV 0` twice.

### B, as v2.2.7 rewrites it

```tcl
proc p {n} { upvar 1 $n x; log local0. "LABUPV $x" }
when HTTP_REQUEST { call p d }
when HTTP_RESPONSE { call p d }
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** A Tcl error `can't read "x": no such variable`, and the client is reset.

### C, computed `uplevel`

```tcl
proc p {} { set c uplevel; $c 1 { log local0. "LABUPV c $d" } }
when HTTP_REQUEST { set d 0; call p }
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** Loads. `LABUPV c 0`.

### D, computed proc name

```tcl
proc p {n} { upvar 1 $n x; log local0. "LABUPV d $x" }
when HTTP_REQUEST { set d 0; set q p; call $q d }
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** Loads. `LABUPV d 0`.

### E, computed variable name

```tcl
proc get {n} { upvar 1 $n v; return $v }
when HTTP_REQUEST { set color red; set which color; log local0. "LABUPV e [call get $which]" }
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** `LABUPV e red`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. A and B confirm #3393. If C or D is refused, the store that #3432 keeps for it is only a lost optimisation.

## Still open

All of it.
