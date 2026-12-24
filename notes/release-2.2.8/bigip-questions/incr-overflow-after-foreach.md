# Does `incr` overflow differently when `foreach`, not `set`, stored the number?

- **Status:** open
- **Asked by:** chunk 03, LAB-03.1; #3240
- **Waiting on it:** PR #3428
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

#3428 stops packing integer `set` statements into a `foreach` for Tcl 8.4, because tclsh 8.4.20 then gives another result. iRules are treated as 8.4. `rust` today rewrites `one` into `two`.

## What is needed

A virtual server with the `tcp` and `http` profiles; no pool is needed. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
proc one {} { set a x; set b y; set n 9223372036854775807; eval {incr n 1}; return $n }
proc two {} { foreach {a b n} {x y 9223372036854775807} {break}; eval {incr n 1}; return $n }
proc three {} { set a x; set b y; set n 1; eval {incr n 2147483647}; return $n }
proc four {} { foreach {a b n} {x y 1} {break}; eval {incr n 2147483647}; return $n }
when HTTP_REQUEST {
    HTTP::respond 200 content "[call one] [call two] [call three] [call four]\n"
}
```

- **Traffic:** `curl -s http://VS/`, twice.
- **Expected:** The body is `0 -8 -2147483648 2147483648` both times.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. If `one` equals `two` and `three` equals `four`, packing is safe there and #3428 could allow it for iRules. Any difference means that #3428 is right. If the rule does not load, O119 must not write this `foreach` form for iRules.

## Still open

All of it.
